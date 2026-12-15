use crate::cas::StoreError;
use crate::workspace::WorkspaceStore;
use lt_ast::{detect_language, semantic_diff_file, semantic_merge_file, AstEngine};
use lt_core::{
    AgentWorkspace, ObjectHash, Operation, OperationKind, SemVerImpact, SemanticConflict,
    SemanticDiffReport, TokenNode,
};
use std::collections::{BTreeMap, BTreeSet};

impl WorkspaceStore {
    /// Converts a flat map of `rel_path -> blob_hash` into a hierarchical
    /// `TokenNode::Tree` stored in `ObjectStore`.
    pub fn build_tree_from_flat_files(
        &self,
        files: &BTreeMap<String, ObjectHash>,
    ) -> Result<ObjectHash, StoreError> {
        let mut root_entries = BTreeMap::new();
        let mut subdirs: BTreeMap<String, BTreeMap<String, ObjectHash>> = BTreeMap::new();

        for (path, hash) in files {
            if let Some((dir, rest)) = path.split_once('/') {
                subdirs
                    .entry(dir.to_string())
                    .or_default()
                    .insert(rest.to_string(), hash.clone());
            } else {
                root_entries.insert(path.clone(), hash.clone());
            }
        }

        for (dir, sub_files) in subdirs {
            let sub_hash = self.build_tree_from_flat_files(&sub_files)?;
            root_entries.insert(dir, sub_hash);
        }

        self.cas.put_json(&TokenNode::Tree {
            entries: root_entries,
        })
    }

    /// Semantically rebases `workspace_id` onto `onto_workspace_id`'s `head_tree`
    /// using symbol-level 3-way `SemanticMerge`. Never aborts mid-rebase:
    /// same-symbol logic collisions are recorded as first-class `SemanticConflict`s.
    pub fn rebase_workspace(
        &self,
        workspace_id: &str,
        onto_workspace_id: &str,
        force: bool,
    ) -> Result<AgentWorkspace, StoreError> {
        // Acquire locks in strict lexicographical order to prevent deadlocks (ADR-0012).
        let (first_id, second_id) = if workspace_id <= onto_workspace_id {
            (workspace_id, onto_workspace_id)
        } else {
            (onto_workspace_id, workspace_id)
        };
        let _lock1 = self.lock_workspace(first_id)?;
        let _lock2 = if first_id != second_id {
            Some(self.lock_workspace(second_id)?)
        } else {
            None
        };

        let mut ws = self.get_workspace(workspace_id)?;
        let target = self.get_workspace(onto_workspace_id)?;

        if !target.conflicts.is_empty() && !force {
            return Err(StoreError::TargetHasConflicts(onto_workspace_id.to_string()));
        }

        let (new_head_tree, all_conflicts) =
            self.three_way_merge_trees(&ws.base_tree, &ws.head_tree, &target.head_tree)?;

        let op = Operation {
            prev_op: Some(ws.head_op.clone()),
            timestamp_secs: Self::now_secs(),
            actor: ws.agent_id.clone(),
            kind: OperationKind::WorkspaceRebased {
                workspace_id: ws.workspace_id.clone(),
                onto_workspace: onto_workspace_id.to_string(),
                new_base_tree: target.head_tree.clone(),
                new_head_tree: new_head_tree.clone(),
                conflicts_count: all_conflicts.len(),
            },
        };
        let new_op = self.cas.put_json(&op)?;

        ws.base_tree = target.head_tree;
        ws.head_tree = new_head_tree;
        ws.head_op = new_op;
        ws.verified = false;
        ws.conflicts = all_conflicts;
        self.write_workspace_atomic(&ws)?;
        Ok(ws)
    }

    /// Semantically merges `source_ws_id` into `target_ws_id` across different
    /// branches or divergent `TokenNode::Tree` roots, using `custom_base` or
    /// automatically locating a common ancestor `TokenNode::Tree` in their logs.
    pub fn merge_workspaces(
        &self,
        target_ws_id: &str,
        source_ws_id: &str,
        custom_base: Option<ObjectHash>,
    ) -> Result<AgentWorkspace, StoreError> {
        let (first_id, second_id) = if target_ws_id <= source_ws_id {
            (target_ws_id, source_ws_id)
        } else {
            (source_ws_id, target_ws_id)
        };
        let _lock1 = self.lock_workspace(first_id)?;
        let _lock2 = if first_id != second_id {
            Some(self.lock_workspace(second_id)?)
        } else {
            None
        };

        let mut target = self.get_workspace(target_ws_id)?;
        let source = self.get_workspace(source_ws_id)?;

        if !source.conflicts.is_empty() {
            return Err(StoreError::TargetHasConflicts(source_ws_id.to_string()));
        }

        let common_base = match custom_base {
            Some(b) => b,
            None => self.find_common_base_tree(&target, &source)?,
        };

        let (new_head_tree, all_conflicts) =
            self.three_way_merge_trees(&common_base, &target.head_tree, &source.head_tree)?;

        let op = Operation {
            prev_op: Some(target.head_op.clone()),
            timestamp_secs: Self::now_secs(),
            actor: target.agent_id.clone(),
            kind: OperationKind::WorkspacesMerged {
                workspace_id: target.workspace_id.clone(),
                source_workspace: source_ws_id.to_string(),
                common_base_tree: common_base,
                new_head_tree: new_head_tree.clone(),
                conflicts_count: all_conflicts.len(),
            },
        };
        let new_op = self.cas.put_json(&op)?;

        target.head_tree = new_head_tree;
        target.head_op = new_op;
        target.verified = false;
        target.conflicts = all_conflicts;
        self.write_workspace_atomic(&target)?;
        Ok(target)
    }

    fn find_common_base_tree(
        &self,
        a: &AgentWorkspace,
        b: &AgentWorkspace,
    ) -> Result<ObjectHash, StoreError> {
        let mut a_trees = BTreeSet::new();
        a_trees.insert(a.base_tree.clone());
        for (_h, op) in self.workspace_history(&a.workspace_id)? {
            match op.kind {
                OperationKind::WorkspaceCreated { base_tree, .. } => {
                    a_trees.insert(base_tree);
                }
                OperationKind::SnapshotRecorded { tree_hash, .. } => {
                    a_trees.insert(tree_hash);
                }
                OperationKind::WorkspaceRebased {
                    new_base_tree,
                    new_head_tree,
                    ..
                } => {
                    a_trees.insert(new_base_tree);
                    a_trees.insert(new_head_tree);
                }
                OperationKind::OperationRestored {
                    restored_base_tree,
                    restored_head_tree,
                    ..
                } => {
                    a_trees.insert(restored_base_tree);
                    a_trees.insert(restored_head_tree);
                }
                OperationKind::WorkspacesMerged {
                    common_base_tree,
                    new_head_tree,
                    ..
                } => {
                    a_trees.insert(common_base_tree);
                    a_trees.insert(new_head_tree);
                }
                OperationKind::VerificationRecorded { gate, .. } => {
                    a_trees.insert(gate.tree_hash);
                }
            }
        }

        if a_trees.contains(&b.base_tree) {
            return Ok(b.base_tree.clone());
        }
        for (_h, op) in self.workspace_history(&b.workspace_id)? {
            let candidate = match op.kind {
                OperationKind::WorkspaceCreated { base_tree, .. } => Some(base_tree),
                OperationKind::SnapshotRecorded { tree_hash, .. } => Some(tree_hash),
                OperationKind::WorkspaceRebased { new_base_tree, .. } => Some(new_base_tree),
                OperationKind::OperationRestored {
                    restored_base_tree, ..
                } => Some(restored_base_tree),
                OperationKind::WorkspacesMerged {
                    common_base_tree, ..
                } => Some(common_base_tree),
                OperationKind::VerificationRecorded { gate, .. } => Some(gate.tree_hash),
            };
            if let Some(t) = candidate {
                if a_trees.contains(&t) {
                    return Ok(t);
                }
            }
        }

        Ok(a.base_tree.clone())
    }

    /// Core 3-way AST merge over three `TokenNode::Tree` root hashes.
    pub fn three_way_merge_trees(
        &self,
        base_tree: &ObjectHash,
        ours_tree: &ObjectHash,
        theirs_tree: &ObjectHash,
    ) -> Result<(ObjectHash, Vec<SemanticConflict>), StoreError> {
        let base_files = self.flatten_tree_files(base_tree)?;
        let ours_files = self.flatten_tree_files(ours_tree)?;
        let theirs_files = self.flatten_tree_files(theirs_tree)?;

        let mut all_paths = BTreeSet::new();
        all_paths.extend(base_files.keys().cloned());
        all_paths.extend(ours_files.keys().cloned());
        all_paths.extend(theirs_files.keys().cloned());

        let engine = AstEngine::new();
        let mut merged_files = BTreeMap::new();
        let mut all_conflicts = Vec::new();

        for path in all_paths {
            let b = base_files.get(&path);
            let o = ours_files.get(&path);
            let t = theirs_files.get(&path);

            if o == t {
                if let Some(h) = o {
                    merged_files.insert(path, h.clone());
                }
                continue;
            }
            if o == b {
                if let Some(h) = t {
                    merged_files.insert(path, h.clone());
                }
                continue;
            }
            if t == b {
                if let Some(h) = o {
                    merged_files.insert(path, h.clone());
                }
                continue;
            }

            let base_str = match b {
                Some(h) => String::from_utf8_lossy(&self.cas.get(h)?).to_string(),
                None => String::new(),
            };
            let ours_str = match o {
                Some(h) => String::from_utf8_lossy(&self.cas.get(h)?).to_string(),
                None => String::new(),
            };
            let theirs_str = match t {
                Some(h) => String::from_utf8_lossy(&self.cas.get(h)?).to_string(),
                None => String::new(),
            };

            if let Some(lang) = detect_language(&path) {
                let res = semantic_merge_file(
                    &engine,
                    &path,
                    &base_str,
                    &ours_str,
                    &theirs_str,
                    lang,
                )?;
                let merged_hash = self.cas.put(res.merged_source.as_bytes())?;
                merged_files.insert(path, merged_hash);
                all_conflicts.extend(res.conflicts);
            } else {
                if let Some(h) = o {
                    merged_files.insert(path.clone(), h.clone());
                }
                all_conflicts.push(SemanticConflict {
                    symbol_name: "<file>".to_string(),
                    file_path: path,
                    base_hash: None,
                    ours_hash: None,
                    theirs_hash: None,
                });
            }
        }

        let new_head_tree = self.build_tree_from_flat_files(&merged_files)?;
        Ok((new_head_tree, all_conflicts))
    }

    /// Computes a workspace-level `SemanticDiffReport` between `base_tree` and `head_tree`,
    /// building the full `head_files` corpus for cross-file **Blast Radius** analysis.
    pub fn diff_workspace(&self, workspace_id: &str) -> Result<SemanticDiffReport, StoreError> {
        let engine = AstEngine::new();
        self.diff_workspace_with_engine(workspace_id, &engine)
    }

    /// Computes a workspace-level `SemanticDiffReport` reusing a caller-provided `AstEngine`.
    pub fn diff_workspace_with_engine(
        &self,
        workspace_id: &str,
        engine: &AstEngine,
    ) -> Result<SemanticDiffReport, StoreError> {
        let ws = self.get_workspace(workspace_id)?;
        let base_files = self.flatten_tree_files(&ws.base_tree)?;
        let head_files = self.flatten_tree_files(&ws.head_tree)?;

        let mut all_paths = BTreeSet::new();
        all_paths.extend(base_files.keys().cloned());
        all_paths.extend(head_files.keys().cloned());

        let mut corpus_owned: Vec<(String, String)> = Vec::new();
        for (path, hash) in &head_files {
            if detect_language(path).is_some() {
                if let Ok(bytes) = self.cas.get(hash) {
                    if let Ok(text) = String::from_utf8(bytes) {
                        corpus_owned.push((path.clone(), text));
                    }
                }
            }
        }
        let corpus: Vec<(&str, &str)> = corpus_owned
            .iter()
            .map(|(p, s)| (p.as_str(), s.as_str()))
            .collect();

        let mut all_changes = Vec::new();
        let mut overall_semver = SemVerImpact::None;
        for path in all_paths {
            let Some(lang) = detect_language(&path) else {
                continue;
            };
            let b_hash = base_files.get(&path);
            let h_hash = head_files.get(&path);
            if b_hash == h_hash {
                continue;
            }
            let old_src = match b_hash {
                Some(h) => String::from_utf8_lossy(&self.cas.get(h)?).to_string(),
                None => String::new(),
            };
            let new_src = match h_hash {
                Some(h) => String::from_utf8_lossy(&self.cas.get(h)?).to_string(),
                None => String::new(),
            };
            let report = semantic_diff_file(engine, &path, &old_src, &new_src, lang, &corpus)?;
            overall_semver = overall_semver.max(report.overall_semver);
            all_changes.extend(report.changes);
        }

        Ok(SemanticDiffReport {
            changes: all_changes,
            overall_semver,
        })
    }

    /// Appends an `OperationRestored` operation reverting `workspace_id` back
    /// to its previous `Operation` (`prev_op`) in $O(1)$ without deleting history.
    pub fn undo_workspace(&self, workspace_id: &str) -> Result<AgentWorkspace, StoreError> {
        let _guard = self.lock_workspace(workspace_id)?;
        let mut ws = self.get_workspace(workspace_id)?;
        let current_op: Operation = self.cas.get_json(&ws.head_op)?;

        let prev_op_hash = current_op
            .prev_op
            .ok_or_else(|| StoreError::NothingToUndo(workspace_id.to_string()))?;

        let (restored_base_tree, restored_head_tree) = self.state_at_op(&prev_op_hash)?;

        let restore_op = Operation {
            prev_op: Some(ws.head_op.clone()),
            timestamp_secs: Self::now_secs(),
            actor: ws.agent_id.clone(),
            kind: OperationKind::OperationRestored {
                workspace_id: ws.workspace_id.clone(),
                restored_op: prev_op_hash.clone(),
                restored_base_tree: restored_base_tree.clone(),
                restored_head_tree: restored_head_tree.clone(),
            },
        };
        let new_op = self.cas.put_json(&restore_op)?;

        ws.base_tree = restored_base_tree;
        ws.head_tree = restored_head_tree;
        ws.head_op = new_op;
        ws.verified = false;
        ws.conflicts.clear();
        self.write_workspace_atomic(&ws)?;
        Ok(ws)
    }

    fn state_at_op(&self, op_hash: &ObjectHash) -> Result<(ObjectHash, ObjectHash), StoreError> {
        let mut cursor = Some(op_hash.clone());
        let mut head_tree: Option<ObjectHash> = None;

        while let Some(h) = cursor {
            let op: Operation = self.cas.get_json(&h)?;
            match op.kind {
                OperationKind::WorkspaceCreated { base_tree, .. } => {
                    let head = head_tree.unwrap_or_else(|| base_tree.clone());
                    return Ok((base_tree, head));
                }
                OperationKind::WorkspaceRebased {
                    new_base_tree,
                    new_head_tree,
                    ..
                } => {
                    let head = head_tree.unwrap_or(new_head_tree);
                    return Ok((new_base_tree, head));
                }
                OperationKind::OperationRestored {
                    restored_base_tree,
                    restored_head_tree,
                    ..
                } => {
                    let head = head_tree.unwrap_or(restored_head_tree);
                    return Ok((restored_base_tree, head));
                }
                OperationKind::WorkspacesMerged {
                    new_head_tree, ..
                } => {
                    let head = head_tree.unwrap_or(new_head_tree);
                    return Ok((head.clone(), head));
                }
                OperationKind::SnapshotRecorded { tree_hash, .. } => {
                    if head_tree.is_none() {
                        head_tree = Some(tree_hash);
                    }
                    cursor = op.prev_op;
                }
                OperationKind::VerificationRecorded { .. } => {
                    cursor = op.prev_op;
                }
            }
        }

        unreachable!("operation chain always starts with WorkspaceCreated")
    }
}
