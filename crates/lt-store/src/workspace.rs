use crate::cas::{ObjectStore, StoreError};
use crate::codec::{
    read_header, read_i128, read_len, read_str, read_u64, write_i128, write_len, write_str,
    write_u32, write_u64,
};
use crate::index::{
    CallEdge, IndexStats, IndexUpdateStats, IndexedSymbol, SymbolIndex, SymbolSearchHit,
};
use lt_ast::{detect_language, AstEngine, ExtractedSymbolInfo};
use lt_core::{
    AgentWorkspace, Language, ObjectHash, Operation, OperationKind, PromotionGate, TokenNode,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tempfile::NamedTempFile;

const IGNORED_DIRS: &[&str] = &[".git", ".lt", "target", "node_modules"];
const MAX_CAS_RETRIES: usize = 32;
const STAT_CACHE_BIN_FILE: &str = "stat_cache.bin";
const STAT_CACHE_JSON_FILE: &str = "stat_cache.json";
const STAT_CACHE_MAGIC: &[u8; 4] = b"LTSC";
const STAT_CACHE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct StatEntry {
    size: u64,
    mtime_ns: i128,
    inode: u64,
    hash: ObjectHash,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StatCache {
    entries: BTreeMap<String, StatEntry>,
}

struct DirNode {
    files: Vec<(String, String)>,
    subdirs: BTreeMap<String, DirNode>,
}

struct ColdFileTask {
    abs_path: PathBuf,
    rel_path: String,
    size: u64,
    mtime_ns: i128,
    inode: u64,
    lang: Option<Language>,
}

struct FreshFileData {
    source: String,
    lang: Language,
    extracted: Option<Vec<ExtractedSymbolInfo>>,
}

struct ProcessedFile {
    rel_path: String,
    stat_entry: StatEntry,
    fresh: Option<FreshFileData>,
}

/// Structural diff between two `TokenNode::Tree` roots, skipping identical subtrees in $O(1)$.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TreeFileDiff {
    pub upserts: Vec<(String, ObjectHash)>,
    pub deletes: Vec<String>,
}

/// Manages isolated `AgentWorkspace` pointer files under `.lt/workspaces/`,
/// hierarchical directory `TokenNode::Tree` snapshots, stat-cache acceleration,
/// and CAS-chained `Operation` objects inside `ObjectStore`.
#[derive(Debug, Clone)]
pub struct WorkspaceStore {
    pub(crate) cas: ObjectStore,
    lt_root: PathBuf,
    workspaces_dir: PathBuf,
    last_index_update: Arc<Mutex<Option<IndexUpdateStats>>>,
    cached_index: Arc<Mutex<Option<SymbolIndex>>>,
    cached_stat_cache: Arc<Mutex<Option<StatCache>>>,
}

impl WorkspaceStore {
    /// Opens or initializes workspace storage inside `<lt_dir>/workspaces`.
    pub fn open(lt_dir: impl AsRef<Path>) -> Result<Self, StoreError> {
        let lt_root = lt_dir.as_ref().to_path_buf();
        let cas = ObjectStore::open(&lt_root)?;
        let workspaces_dir = lt_root.join("workspaces");
        fs::create_dir_all(&workspaces_dir)?;
        Ok(Self {
            cas,
            lt_root,
            workspaces_dir,
            last_index_update: Arc::new(Mutex::new(None)),
            cached_index: Arc::new(Mutex::new(None)),
            cached_stat_cache: Arc::new(Mutex::new(None)),
        })
    }

    pub fn cas(&self) -> &ObjectStore {
        &self.cas
    }

    pub fn lt_root(&self) -> &Path {
        &self.lt_root
    }

    fn validate_id(id: &str) -> Result<(), StoreError> {
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_'))
        {
            return Err(StoreError::InvalidWorkspaceId(id.to_string()));
        }
        Ok(())
    }

    fn workspace_path(&self, workspace_id: &str) -> Result<PathBuf, StoreError> {
        Self::validate_id(workspace_id)?;
        Ok(self.workspaces_dir.join(format!("{workspace_id}.json")))
    }

    fn workspace_lock_path(&self, workspace_id: &str) -> Result<PathBuf, StoreError> {
        Self::validate_id(workspace_id)?;
        Ok(self.workspaces_dir.join(format!("{workspace_id}.lock")))
    }

    pub(crate) fn lock_workspace(&self, workspace_id: &str) -> Result<fs::File, StoreError> {
        let lock_path = self.workspace_lock_path(workspace_id)?;
        let file = fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(lock_path)?;
        file.lock()?;
        Ok(file)
    }

    fn stat_cache_path(&self) -> PathBuf {
        self.lt_root.join(STAT_CACHE_BIN_FILE)
    }

    fn legacy_stat_cache_path(&self) -> PathBuf {
        self.lt_root.join(STAT_CACHE_JSON_FILE)
    }

    fn read_stat_cache_bin(path: &Path) -> Option<StatCache> {
        let file = fs::File::open(path).ok()?;
        let mut reader = BufReader::new(file);
        read_header(&mut reader, STAT_CACHE_MAGIC, STAT_CACHE_VERSION).ok()?;
        let count = read_len(&mut reader).ok()?;
        let mut entries = BTreeMap::new();
        for _ in 0..count {
            let rel = read_str(&mut reader).ok()?;
            let size = read_u64(&mut reader).ok()?;
            let mtime_ns = read_i128(&mut reader).ok()?;
            let inode = read_u64(&mut reader).ok()?;
            let hash = ObjectHash(read_str(&mut reader).ok()?);
            entries.insert(
                rel,
                StatEntry {
                    size,
                    mtime_ns,
                    inode,
                    hash,
                },
            );
        }
        Some(StatCache { entries })
    }

    fn write_stat_cache_bin(path: &Path, lt_root: &Path, cache: &StatCache) -> Result<(), StoreError> {
        let mut temp = NamedTempFile::new_in(lt_root)?;
        {
            let mut writer = BufWriter::new(temp.as_file_mut());
            writer.write_all(STAT_CACHE_MAGIC)?;
            write_u32(&mut writer, STAT_CACHE_VERSION)?;
            write_len(&mut writer, cache.entries.len())?;
            for (rel, entry) in &cache.entries {
                write_str(&mut writer, rel)?;
                write_u64(&mut writer, entry.size)?;
                write_i128(&mut writer, entry.mtime_ns)?;
                write_u64(&mut writer, entry.inode)?;
                write_str(&mut writer, entry.hash.as_str())?;
            }
            writer.flush()?;
        }
        temp.persist(path).map_err(|e| StoreError::Io(e.error))?;
        Ok(())
    }

    fn load_stat_cache(&self) -> StatCache {
        let bin_path = self.stat_cache_path();
        let json_path = self.legacy_stat_cache_path();
        if !bin_path.exists() && !json_path.exists() {
            return StatCache::default();
        }
        if let Ok(guard) = self.cached_stat_cache.lock() {
            if let Some(ref cached) = *guard {
                return cached.clone();
            }
        }
        let loaded = Self::read_stat_cache_bin(&bin_path)
            .or_else(|| {
                fs::read(&json_path)
                    .ok()
                    .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            })
            .unwrap_or_default();
        if let Ok(mut guard) = self.cached_stat_cache.lock() {
            *guard = Some(loaded.clone());
        }
        loaded
    }

    fn save_stat_cache(&self, cache: &StatCache) -> Result<(), StoreError> {
        Self::write_stat_cache_bin(&self.stat_cache_path(), &self.lt_root, cache)?;
        if let Ok(mut guard) = self.cached_stat_cache.lock() {
            *guard = Some(cache.clone());
        }
        Ok(())
    }

    pub(crate) fn write_workspace_atomic(&self, ws: &AgentWorkspace) -> Result<(), StoreError> {
        let dest = self.workspace_path(&ws.workspace_id)?;
        let bytes = serde_json::to_vec_pretty(ws)?;
        let mut temp = NamedTempFile::new_in(&self.workspaces_dir)?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(&dest).map_err(|e| StoreError::Io(e.error))?;
        Ok(())
    }

    pub(crate) fn now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn file_stat_key(meta: &fs::Metadata) -> (u64, i128, u64) {
        let size = meta.len();
        let mtime_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as i128)
            .unwrap_or(0);

        #[cfg(unix)]
        let inode = {
            use std::os::unix::fs::MetadataExt;
            meta.ino()
        };
        #[cfg(not(unix))]
        let inode = 0;

        (size, mtime_ns, inode)
    }

    fn default_parallelism() -> usize {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
    }

    /// Recursively snapshots `repo_root` into a **hierarchical** Merkle tree
    /// (one `TokenNode::Tree` per directory), using the local Stat Cache to
    /// skip reading and re-hashing unchanged files, and incrementally updating
    /// the persistent symbol, call-edge, and BM25 lexical index under `.lt/`.
    pub fn snapshot_directory(&self, repo_root: &Path) -> Result<ObjectHash, StoreError> {
        self.snapshot_directory_with_threads(repo_root, Self::default_parallelism())
    }

    /// Same as `snapshot_directory`, bounding cold-file hashing and AST extraction
    /// to at most `max_threads` worker threads.
    pub fn snapshot_directory_with_threads(
        &self,
        repo_root: &Path,
        max_threads: usize,
    ) -> Result<ObjectHash, StoreError> {
        let prev_cache = self.load_stat_cache();
        let mut next_cache = StatCache::default();
        let mut cold_tasks = Vec::new();
        let dir_tree = Self::scan_dir_tree(
            repo_root,
            repo_root,
            &prev_cache,
            &mut next_cache,
            &mut cold_tasks,
        )?;
        let processed = self.process_cold_tasks(&cold_tasks, max_threads)?;
        let mut fresh_data: BTreeMap<String, FreshFileData> = BTreeMap::new();
        for pf in processed {
            next_cache.entries.insert(pf.rel_path.clone(), pf.stat_entry);
            if let Some(fresh) = pf.fresh {
                fresh_data.insert(pf.rel_path, fresh);
            }
        }

        let root_hash = self.assemble_dir_tree(&dir_tree, &next_cache)?;
        if next_cache.entries != prev_cache.entries || !self.stat_cache_path().exists() {
            self.save_stat_cache(&next_cache)?;
        }
        self.update_symbol_index(&prev_cache, &next_cache, fresh_data)?;
        Ok(root_hash)
    }

    fn process_cold_task(
        cas: &ObjectStore,
        engine: &AstEngine,
        task: &ColdFileTask,
    ) -> Result<ProcessedFile, StoreError> {
        let bytes = fs::read(&task.abs_path)?;
        let hash = cas.put(&bytes)?;
        let fresh = task.lang.map(|lang| {
            let source = String::from_utf8_lossy(&bytes).into_owned();
            let extracted = engine.extract_index_data(&task.rel_path, &source, lang).ok();
            FreshFileData {
                source,
                lang,
                extracted,
            }
        });
        Ok(ProcessedFile {
            rel_path: task.rel_path.clone(),
            stat_entry: StatEntry {
                size: task.size,
                mtime_ns: task.mtime_ns,
                inode: task.inode,
                hash,
            },
            fresh,
        })
    }

    fn process_cold_tasks(
        &self,
        tasks: &[ColdFileTask],
        max_threads: usize,
    ) -> Result<Vec<ProcessedFile>, StoreError> {
        if tasks.is_empty() {
            return Ok(Vec::new());
        }

        let workers = max_threads.max(1).min(tasks.len());
        if workers == 1 {
            let engine = AstEngine::new();
            let mut out = Vec::with_capacity(tasks.len());
            for task in tasks {
                out.push(Self::process_cold_task(&self.cas, &engine, task)?);
            }
            return Ok(out);
        }

        let next_idx = AtomicUsize::new(0);
        let cas = &self.cas;
        std::thread::scope(|s| {
            let mut handles = Vec::with_capacity(workers);
            for _ in 0..workers {
                handles.push(s.spawn(|| -> Result<Vec<ProcessedFile>, StoreError> {
                    let engine = AstEngine::new();
                    let mut local = Vec::new();
                    loop {
                        let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                        if idx >= tasks.len() {
                            break;
                        }
                        local.push(Self::process_cold_task(cas, &engine, &tasks[idx])?);
                    }
                    Ok(local)
                }));
            }

            let mut all = Vec::with_capacity(tasks.len());
            for handle in handles {
                let part = handle
                    .join()
                    .map_err(|_| StoreError::Io(std::io::Error::other("worker thread panicked")))??;
                all.extend(part);
            }
            Ok(all)
        })
    }

    fn update_symbol_index(
        &self,
        prev_cache: &StatCache,
        next_cache: &StatCache,
        mut fresh_data: BTreeMap<String, FreshFileData>,
    ) -> Result<(), StoreError> {
        let index_exists = SymbolIndex::exists_on_disk(&self.lt_root);
        let bin_exists = SymbolIndex::bin_exists_on_disk(&self.lt_root);
        let no_deletions = prev_cache.entries.len() == next_cache.entries.len()
            && prev_cache
                .entries
                .keys()
                .all(|k| next_cache.entries.contains_key(k));

        // Fast path: binary index exists, no files were re-read, and no files were removed/added.
        if bin_exists && fresh_data.is_empty() && no_deletions {
            let skipped_files = next_cache
                .entries
                .keys()
                .filter(|path| detect_language(path).is_some())
                .count();
            let stats = IndexUpdateStats {
                reindexed_files: 0,
                skipped_files,
                removed_files: 0,
            };
            if let Ok(mut guard) = self.last_index_update.lock() {
                *guard = Some(stats);
            }
            return Ok(());
        }

        let mut index = self
            .cached_index
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .unwrap_or_else(|| {
                if index_exists {
                    SymbolIndex::load(&self.lt_root)
                } else {
                    SymbolIndex::default()
                }
            });
        let mut removed_files = 0usize;
        for path in index.indexed_file_paths() {
            if !next_cache.entries.contains_key(&path) && index.remove_file(&path) {
                removed_files += 1;
            }
        }

        let engine = AstEngine::new();
        let mut reindexed_files = 0usize;
        let mut skipped_files = 0usize;

        for (rel, entry) in &next_cache.entries {
            if detect_language(rel).is_none() {
                continue;
            }
            if index.is_file_current(rel, &entry.hash) {
                skipped_files += 1;
                continue;
            }
            if let Some(fresh) = fresh_data.remove(rel) {
                if index.upsert_extracted_file(
                    rel,
                    entry.hash.clone(),
                    fresh.lang,
                    fresh.extracted,
                    &fresh.source,
                ) {
                    reindexed_files += 1;
                }
            } else {
                let bytes = self.cas.get(&entry.hash)?;
                let source = String::from_utf8_lossy(&bytes);
                if index.upsert_file(&engine, rel, entry.hash.clone(), &source)? {
                    reindexed_files += 1;
                }
            }
        }

        let stats = IndexUpdateStats {
            reindexed_files,
            skipped_files,
            removed_files,
        };
        index.set_last_update(stats.clone());
        if let Ok(mut guard) = self.last_index_update.lock() {
            *guard = Some(stats);
        }

        if reindexed_files > 0 || removed_files > 0 || !bin_exists {
            index.save(&self.lt_root)?;
        }
        if let Ok(mut guard) = self.cached_index.lock() {
            *guard = Some(index);
        }
        Ok(())
    }

    fn with_cached_index<T>(&self, f: impl FnOnce(&SymbolIndex) -> T) -> Result<T, StoreError> {
        let mut guard = self
            .cached_index
            .lock()
            .map_err(|_| StoreError::Io(std::io::Error::other("cached_index lock poisoned")))?;
        if guard.is_none() {
            *guard = Some(SymbolIndex::load(&self.lt_root));
        }
        let index = guard.as_ref().expect("cached_index populated above");
        Ok(f(index))
    }

    /// Returns statistics for the persisted symbol, edge, and BM25 lexical index.
    pub fn index_stats(&self) -> Result<IndexStats, StoreError> {
        let mut stats = self.with_cached_index(SymbolIndex::stats)?;
        if let Ok(guard) = self.last_index_update.lock() {
            if let Some(last) = guard.as_ref() {
                stats.last_update = last.clone();
            }
        }
        Ok(stats)
    }

    /// Returns all indexed symbols for `file_path` without re-parsing the repo.
    pub fn get_file_symbols(&self, file_path: &str) -> Result<Vec<IndexedSymbol>, StoreError> {
        self.with_cached_index(|idx| idx.get_file_symbols(file_path))
    }

    /// Returns all indexed symbols whose exact name matches `name`.
    pub fn find_symbols_by_name(&self, name: &str) -> Result<Vec<IndexedSymbol>, StoreError> {
        self.with_cached_index(|idx| idx.find_symbols_by_name(name))
    }

    /// Runs a BM25 lexical query over the persisted symbol index without re-parsing the repo.
    pub fn search_symbols(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<SymbolSearchHit>, StoreError> {
        self.with_cached_index(|idx| idx.search_symbols(query, limit))
    }

    /// Returns all persisted call/reference edges targeting `symbol_name`.
    pub fn find_callers(&self, symbol_name: &str) -> Result<Vec<CallEdge>, StoreError> {
        self.with_cached_index(|idx| idx.find_callers(symbol_name))
    }

    /// Returns all persisted call/reference edges originating from `symbol_id`.
    pub fn find_callees(&self, symbol_id: &str) -> Result<Vec<CallEdge>, StoreError> {
        self.with_cached_index(|idx| idx.find_callees(symbol_id))
    }

    /// Returns all indexed symbols across the repository from the cached `SymbolIndex`.
    pub fn all_symbols(&self) -> Result<Vec<lt_core::Symbol>, StoreError> {
        self.with_cached_index(|idx| idx.all_symbols())
    }

    /// Returns all indexed call edges across the repository from the cached `SymbolIndex`.
    pub fn all_edges(&self) -> Result<Vec<CallEdge>, StoreError> {
        self.with_cached_index(|idx| idx.all_edges())
    }

    /// Combines exact-name matches first, then BM25 lexical hits (deduped by symbol ID),
    /// using the in-memory cached `SymbolIndex`.
    pub fn search_symbols_combined(
        &self,
        query: &str,
        bm25_limit: usize,
    ) -> Result<Vec<IndexedSymbol>, StoreError> {
        self.with_cached_index(|idx| {
            let mut seen = BTreeSet::new();
            let mut matches = Vec::new();
            for entry in idx.find_symbols_by_name(query) {
                if seen.insert(entry.symbol.id.clone()) {
                    matches.push(entry);
                }
            }
            for hit in idx.search_symbols(query, bm25_limit) {
                if seen.insert(hit.entry.symbol.id.clone()) {
                    matches.push(hit.entry);
                }
            }
            matches
        })
    }

    fn scan_dir_tree(
        root: &Path,
        current: &Path,
        prev_cache: &StatCache,
        next_cache: &mut StatCache,
        cold_tasks: &mut Vec<ColdFileTask>,
    ) -> Result<DirNode, StoreError> {
        let mut files = Vec::new();
        let mut subdirs = BTreeMap::new();

        for entry in fs::read_dir(current)? {
            let entry = entry?;
            let path = entry.path();
            let file_name = entry.file_name();
            let name_str = file_name.to_string_lossy().to_string();
            let file_type = entry.file_type()?;

            if file_type.is_dir() {
                if IGNORED_DIRS.contains(&name_str.as_str()) {
                    continue;
                }
                let child = Self::scan_dir_tree(root, &path, prev_cache, next_cache, cold_tasks)?;
                subdirs.insert(name_str, child);
            } else if file_type.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");

                let meta = entry.metadata()?;
                let (size, mtime_ns, inode) = Self::file_stat_key(&meta);

                match prev_cache.entries.get(&rel) {
                    Some(cached)
                        if cached.size == size
                            && cached.mtime_ns == mtime_ns
                            && cached.inode == inode =>
                    {
                        next_cache.entries.insert(
                            rel.clone(),
                            StatEntry {
                                size,
                                mtime_ns,
                                inode,
                                hash: cached.hash.clone(),
                            },
                        );
                    }
                    _ => {
                        cold_tasks.push(ColdFileTask {
                            abs_path: path,
                            rel_path: rel.clone(),
                            size,
                            mtime_ns,
                            inode,
                            lang: detect_language(&rel),
                        });
                    }
                }

                files.push((name_str, rel));
            }
        }

        Ok(DirNode { files, subdirs })
    }

    fn assemble_dir_tree(
        &self,
        dir: &DirNode,
        cache: &StatCache,
    ) -> Result<ObjectHash, StoreError> {
        let mut entries = BTreeMap::new();

        for (name, rel) in &dir.files {
            let stat = cache.entries.get(rel).ok_or_else(|| {
                StoreError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("missing stat entry for {rel}"),
                ))
            })?;
            entries.insert(name.clone(), stat.hash.clone());
        }

        for (name, subdir) in &dir.subdirs {
            let child_hash = self.assemble_dir_tree(subdir, cache)?;
            entries.insert(name.clone(), child_hash);
        }

        let tree = TokenNode::Tree { entries };
        self.cas.put_json(&tree)
    }

    /// Creates a new isolated `AgentWorkspace` pinned to a snapshot of `repo_root`.
    /// If `custom_name` is `None`, defaults to `agent_id` or auto-suffixes (`<agent_id>-2`, ...).
    pub fn create_workspace(
        &self,
        repo_root: &Path,
        agent_id: &str,
        custom_name: Option<&str>,
    ) -> Result<AgentWorkspace, StoreError> {
        Self::validate_id(agent_id)?;

        let workspace_id = match custom_name {
            Some(name) => {
                let path = self.workspace_path(name)?;
                if path.exists() {
                    return Err(StoreError::WorkspaceAlreadyExists(name.to_string()));
                }
                name.to_string()
            }
            None => {
                let base_path = self.workspace_path(agent_id)?;
                if !base_path.exists() {
                    agent_id.to_string()
                } else {
                    let mut n = 2usize;
                    loop {
                        let candidate = format!("{agent_id}-{n}");
                        if !self.workspace_path(&candidate)?.exists() {
                            break candidate;
                        }
                        n += 1;
                    }
                }
            }
        };

        let base_tree = self.snapshot_directory(repo_root)?;
        let op = Operation {
            prev_op: None,
            timestamp_secs: Self::now_secs(),
            actor: agent_id.to_string(),
            kind: OperationKind::WorkspaceCreated {
                workspace_id: workspace_id.clone(),
                agent_id: agent_id.to_string(),
                base_tree: base_tree.clone(),
            },
        };
        let head_op = self.cas.put_json(&op)?;

        let git_branch = fs::read_to_string(repo_root.join(".git").join("HEAD"))
            .ok()
            .and_then(|s| s.trim().strip_prefix("ref: refs/heads/").map(str::to_string));

        let ws = AgentWorkspace {
            workspace_id,
            agent_id: agent_id.to_string(),
            git_branch,
            base_tree: base_tree.clone(),
            head_tree: base_tree,
            head_op,
            verified: false,
            last_gate: None,
            conflicts: Vec::new(),
        };
        self.write_workspace_atomic(&ws)?;
        Ok(ws)
    }

    /// Optimistic CAS snapshot: only commits if `workspace.head_op == expected_head_op`,
    /// preventing silent lost updates under concurrent writers.
    pub fn record_snapshot_if_match(
        &self,
        repo_root: &Path,
        workspace_id: &str,
        expected_head_op: &ObjectHash,
        message: &str,
    ) -> Result<AgentWorkspace, StoreError> {
        let mut ws = self.get_workspace(workspace_id)?;
        if &ws.head_op != expected_head_op {
            return Err(StoreError::ConcurrentModification {
                workspace_id: workspace_id.to_string(),
                expected: expected_head_op.clone(),
                actual: ws.head_op,
            });
        }

        let tree_hash = self.snapshot_directory(repo_root)?;
        let op = Operation {
            prev_op: Some(ws.head_op.clone()),
            timestamp_secs: Self::now_secs(),
            actor: ws.agent_id.clone(),
            kind: OperationKind::SnapshotRecorded {
                workspace_id: ws.workspace_id.clone(),
                tree_hash: tree_hash.clone(),
                message: message.to_string(),
            },
        };
        let new_op = self.cas.put_json(&op)?;

        // Acquire the per-workspace advisory lock for the atomic check-and-swap so
        // concurrent threads/processes cannot suffer a TOCTOU lost update.
        let _guard = self.lock_workspace(workspace_id)?;
        let latest = self.get_workspace(workspace_id)?;
        if &latest.head_op != expected_head_op {
            return Err(StoreError::ConcurrentModification {
                workspace_id: workspace_id.to_string(),
                expected: expected_head_op.clone(),
                actual: latest.head_op,
            });
        }

        ws.head_tree = tree_hash;
        ws.head_op = new_op;
        ws.verified = false;
        self.write_workspace_atomic(&ws)?;
        Ok(ws)
    }

    /// Snapshots `repo_root` and appends a `SnapshotRecorded` operation to `workspace_id`,
    /// retrying cleanly if another writer raced on `head_op`.
    pub fn record_snapshot(
        &self,
        repo_root: &Path,
        workspace_id: &str,
        message: &str,
    ) -> Result<AgentWorkspace, StoreError> {
        for attempt in 0..MAX_CAS_RETRIES {
            let current = self.get_workspace(workspace_id)?;
            match self.record_snapshot_if_match(
                repo_root,
                workspace_id,
                &current.head_op,
                message,
            ) {
                Ok(ws) => return Ok(ws),
                Err(StoreError::ConcurrentModification { .. })
                    if attempt + 1 < MAX_CAS_RETRIES =>
                {
                    continue;
                }
                Err(e) => return Err(e),
            }
        }
        unreachable!("retry loop always returns or errors")
    }

    /// Loads a single `AgentWorkspace` by ID.
    pub fn get_workspace(&self, workspace_id: &str) -> Result<AgentWorkspace, StoreError> {
        let path = self.workspace_path(workspace_id)?;
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(StoreError::WorkspaceNotFound(workspace_id.to_string()));
            }
            Err(e) => return Err(StoreError::Io(e)),
        };
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// Lists all active workspaces sorted by `workspace_id`.
    pub fn list_workspaces(&self) -> Result<Vec<AgentWorkspace>, StoreError> {
        let mut result = Vec::new();
        for entry in fs::read_dir(&self.workspaces_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                let bytes = fs::read(&path)?;
                let ws: AgentWorkspace = serde_json::from_slice(&bytes)?;
                result.push(ws);
            }
        }
        result.sort_by(|a, b| a.workspace_id.cmp(&b.workspace_id));
        Ok(result)
    }

    /// Flattens a hierarchical `TokenNode::Tree` into `(relative_path -> blob_hash)`
    /// for comparing two workspace snapshots (`base_tree` vs `head_tree`).
    pub fn flatten_tree_files(
        &self,
        tree_hash: &ObjectHash,
    ) -> Result<BTreeMap<String, ObjectHash>, StoreError> {
        let mut out = BTreeMap::new();
        self.collect_tree_blobs(tree_hash, "", &mut out)?;
        Ok(out)
    }

    fn is_cas_tree_node(&self, hash: &ObjectHash) -> bool {
        let maybe_tree = match self.cas.object_file_path(hash) {
            Ok(path) if path.exists() => {
                let mut is_tree = false;
                if let Ok(mut f) = fs::File::open(&path) {
                    use std::io::Read;
                    let mut prefix = [0u8; 8];
                    if let Ok(n) = f.read(&mut prefix) {
                        is_tree = n == 8 && &prefix == b"{\"Tree\":";
                    }
                }
                is_tree
            }
            _ => true,
        };
        maybe_tree && matches!(self.cas.get_json::<TokenNode>(hash), Ok(TokenNode::Tree { .. }))
    }

    fn collect_tree_blobs(
        &self,
        hash: &ObjectHash,
        prefix: &str,
        out: &mut BTreeMap<String, ObjectHash>,
    ) -> Result<(), StoreError> {
        let mut entries = Vec::new();
        self.collect_subtree_entries(hash, prefix, &mut entries)?;
        for (rel, child_hash) in entries {
            out.insert(rel, child_hash);
        }
        Ok(())
    }

    /// Computes a structural diff (`upserts` and `deletes`) between two `TokenNode::Tree` roots,
    /// skipping identical subtrees in $O(1)$ without unpacking unchanged directories.
    pub fn diff_trees(
        &self,
        base_tree: &ObjectHash,
        head_tree: &ObjectHash,
    ) -> Result<TreeFileDiff, StoreError> {
        let mut diff = TreeFileDiff::default();
        self.diff_tree_nodes(base_tree, head_tree, "", &mut diff)?;
        Ok(diff)
    }

    fn collect_subtree_entries(
        &self,
        hash: &ObjectHash,
        prefix: &str,
        out: &mut Vec<(String, ObjectHash)>,
    ) -> Result<(), StoreError> {
        if self.is_cas_tree_node(hash) {
            if let TokenNode::Tree { entries } = self.cas.get_json::<TokenNode>(hash)? {
                for (name, child_hash) in entries {
                    let rel = if prefix.is_empty() {
                        name
                    } else {
                        format!("{prefix}/{name}")
                    };
                    self.collect_subtree_entries(&child_hash, &rel, out)?;
                }
                return Ok(());
            }
        }
        if !prefix.is_empty() {
            out.push((prefix.to_string(), hash.clone()));
        }
        Ok(())
    }

    fn diff_tree_nodes(
        &self,
        base_hash: &ObjectHash,
        head_hash: &ObjectHash,
        prefix: &str,
        diff: &mut TreeFileDiff,
    ) -> Result<(), StoreError> {
        if base_hash == head_hash {
            return Ok(());
        }

        let base_is_tree = self.is_cas_tree_node(base_hash);
        let head_is_tree = self.is_cas_tree_node(head_hash);

        match (base_is_tree, head_is_tree) {
            (true, true) => {
                let TokenNode::Tree {
                    entries: base_entries,
                } = self.cas.get_json::<TokenNode>(base_hash)?
                else {
                    return Ok(());
                };
                let TokenNode::Tree {
                    entries: head_entries,
                } = self.cas.get_json::<TokenNode>(head_hash)?
                else {
                    return Ok(());
                };

                let mut all_names: BTreeMap<&str, (Option<&ObjectHash>, Option<&ObjectHash>)> =
                    BTreeMap::new();
                for (name, hash) in &base_entries {
                    all_names.entry(name.as_str()).or_default().0 = Some(hash);
                }
                for (name, hash) in &head_entries {
                    all_names.entry(name.as_str()).or_default().1 = Some(hash);
                }

                for (name, (b_opt, h_opt)) in all_names {
                    let rel = if prefix.is_empty() {
                        name.to_string()
                    } else {
                        format!("{prefix}/{name}")
                    };
                    match (b_opt, h_opt) {
                        (Some(b), Some(h)) => {
                            if b != h {
                                self.diff_tree_nodes(b, h, &rel, diff)?;
                            }
                        }
                        (Some(b), None) => {
                            let mut removed = Vec::new();
                            self.collect_subtree_entries(b, &rel, &mut removed)?;
                            diff.deletes.extend(removed.into_iter().map(|(p, _)| p));
                        }
                        (None, Some(h)) => {
                            self.collect_subtree_entries(h, &rel, &mut diff.upserts)?;
                        }
                        (None, None) => {}
                    }
                }
            }
            (true, false) => {
                let mut removed = Vec::new();
                self.collect_subtree_entries(base_hash, prefix, &mut removed)?;
                diff.deletes.extend(removed.into_iter().map(|(p, _)| p));
                if !prefix.is_empty() {
                    diff.upserts.push((prefix.to_string(), head_hash.clone()));
                }
            }
            (false, true) => {
                if !prefix.is_empty() {
                    diff.deletes.push(prefix.to_string());
                }
                self.collect_subtree_entries(head_hash, prefix, &mut diff.upserts)?;
            }
            (false, false) => {
                if !prefix.is_empty() {
                    diff.upserts.push((prefix.to_string(), head_hash.clone()));
                }
            }
        }

        Ok(())
    }

    /// Records a `PromotionGate` verification result in the Operation Log and
    /// updates `workspace.verified` + `workspace.last_gate` if the gate matches `head_tree`.
    pub fn record_verification(
        &self,
        workspace_id: &str,
        gate: PromotionGate,
    ) -> Result<AgentWorkspace, StoreError> {
        let _guard = self.lock_workspace(workspace_id)?;
        let mut ws = self.get_workspace(workspace_id)?;
        let op = Operation {
            prev_op: Some(ws.head_op.clone()),
            timestamp_secs: Self::now_secs(),
            actor: ws.agent_id.clone(),
            kind: OperationKind::VerificationRecorded {
                workspace_id: ws.workspace_id.clone(),
                gate: gate.clone(),
            },
        };
        let new_op = self.cas.put_json(&op)?;
        ws.head_op = new_op;
        ws.verified = gate.passed && gate.tree_hash == ws.head_tree;
        ws.last_gate = Some(gate);
        self.write_workspace_atomic(&ws)?;
        Ok(ws)
    }

    /// Promotes `source_ws_id` into `target_ws_id`.
    /// If `target_ws_id` is a protected workspace or pinned to a protected branch
    /// (`main`, `master`, `production`, or listed in `protected_branches`),
    /// promotion is blocked unless `source_ws` has a passing `PromotionGate` for its `head_tree`.
    pub fn promote_workspace(
        &self,
        source_ws_id: &str,
        target_ws_id: &str,
        protected_branches: &[&str],
    ) -> Result<AgentWorkspace, StoreError> {
        let source = self.get_workspace(source_ws_id)?;
        let target = self.get_workspace(target_ws_id)?;

        let is_protected = protected_branches.iter().any(|b| {
            *b == target.workspace_id || target.git_branch.as_deref() == Some(*b)
        }) || matches!(
            target.workspace_id.as_str(),
            "main" | "master" | "production"
        ) || matches!(
            target.git_branch.as_deref(),
            Some("main" | "master" | "production")
        );

        if is_protected {
            let gate_valid = source.verified
                && source
                    .last_gate
                    .as_ref()
                    .is_some_and(|g| g.passed && g.tree_hash == source.head_tree);
            if !gate_valid {
                return Err(StoreError::UnverifiedWorkspace(source_ws_id.to_string()));
            }
        }

        self.merge_workspaces(target_ws_id, source_ws_id, None)
    }

    /// Walks the CAS-chained `Operation` log from newest to oldest for `workspace_id`.
    pub fn workspace_history(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<(ObjectHash, Operation)>, StoreError> {
        let ws = self.get_workspace(workspace_id)?;
        let mut history = Vec::new();
        let mut cursor = Some(ws.head_op);

        while let Some(op_hash) = cursor {
            let op: Operation = self.cas.get_json(&op_hash)?;
            cursor = op.prev_op.clone();
            history.push((op_hash, op));
        }
        Ok(history)
    }
}
