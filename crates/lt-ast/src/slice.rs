use crate::{find_callers, AstEngine, AstError};
use lt_core::{Language, SemanticSlice, Symbol};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use tiktoken_rs::{o200k_base, CoreBPE};

static O200K_BPE: OnceLock<CoreBPE> = OnceLock::new();

/// Counts exact BPE tokens using `o200k_base`.
pub fn count_o200k_tokens(text: &str) -> usize {
    let bpe = O200K_BPE.get_or_init(|| o200k_base().expect("load o200k_base BPE"));
    bpe.encode_ordinary(text).len()
}

/// Directed call/reference edge in the symbol graph used for PageRank slicing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SliceGraphEdge {
    pub caller_id: String,
    pub callee_name: String,
}

/// Configuration for workspace-biased Personalized PageRank semantic slicing.
#[derive(Debug, Clone)]
pub struct RankedSliceOptions {
    /// Files modified or active in the current `AgentWorkspace`.
    pub workspace_files: BTreeSet<String>,
    /// Optional `o200k_base` token budget across target body and selected signatures.
    pub token_budget: Option<usize>,
    /// PageRank damping factor in `(0.0, 1.0)`.
    pub damping: f64,
    /// Number of power-iteration steps.
    pub iterations: usize,
    /// Personalization weight assigned to symbols in `workspace_files`.
    pub workspace_bias: f64,
}

impl Default for RankedSliceOptions {
    fn default() -> Self {
        Self {
            workspace_files: BTreeSet::new(),
            token_budget: None,
            damping: 0.85,
            iterations: 30,
            workspace_bias: 1.0,
        }
    }
}

/// Extracts a high-density `SemanticSlice` for `symbol_name` in `source`:
/// includes the target symbol's full body, immediate caller signatures across
/// `caller_corpus`, and exported signatures from the same file (via skeleton).
pub fn extract_token_slice(
    engine: &AstEngine,
    file_path: &str,
    source: &str,
    symbol_name: &str,
    lang: Language,
    caller_corpus: &[(&str, &str)],
) -> Result<Option<SemanticSlice>, AstError> {
    let symbols = engine.extract_symbols(file_path, source, lang)?;
    let Some(target) = symbols.into_iter().find(|s| s.name == symbol_name) else {
        return Ok(None);
    };

    let body = source[target.start_byte..target.end_byte].to_string();
    let caller_signatures = find_callers(engine, symbol_name, file_path, caller_corpus);

    let skeleton = engine.extract_skeleton_with_options(file_path, source, lang, false)?;
    let dependency_signatures = skeleton
        .symbols
        .into_iter()
        .filter(|s| s.name != symbol_name && s.is_exported)
        .map(|s| s.signature)
        .collect();

    Ok(Some(SemanticSlice {
        target_symbol: target,
        body,
        caller_signatures,
        dependency_signatures,
    }))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CandidateKind {
    Caller,
    Dependency,
}

struct RankedCandidate<'a> {
    sym: &'a Symbol,
    kind: CandidateKind,
    score: f64,
    formatted: String,
}

fn compare_symbols_deterministic(a: &Symbol, b: &Symbol) -> std::cmp::Ordering {
    a.file_path
        .cmp(&b.file_path)
        .then_with(|| a.name.cmp(&b.name))
        .then_with(|| a.start_byte.cmp(&b.start_byte))
        .then_with(|| a.end_byte.cmp(&b.end_byte))
        .then_with(|| a.id.cmp(&b.id))
}

fn format_candidate_signature(sym: &Symbol) -> String {
    format!("{}::{}: {}", sym.file_path, sym.name, sym.signature)
}

fn compute_personalized_pagerank(
    adj: &[Vec<usize>],
    personalization: &[f64],
    damping: f64,
    iterations: usize,
) -> Vec<f64> {
    let n = adj.len();
    if n == 0 {
        return Vec::new();
    }
    let mut rank = personalization.to_vec();
    let teleport = 1.0 - damping;

    for _ in 0..iterations {
        let mut next: Vec<f64> = personalization.iter().map(|&p| teleport * p).collect();
        let mut dangling_mass = 0.0;

        for (u, neighbors) in adj.iter().enumerate() {
            if neighbors.is_empty() {
                dangling_mass += damping * rank[u];
            } else {
                let share = damping * rank[u] / (neighbors.len() as f64);
                for &v in neighbors {
                    next[v] += share;
                }
            }
        }

        if dangling_mass > 0.0 {
            for (i, &p) in personalization.iter().enumerate() {
                next[i] += dangling_mass * p;
            }
        }
        rank = next;
    }

    rank
}

fn reachable_component(adj: &[Vec<usize>], start: usize) -> Vec<bool> {
    let mut visited = vec![false; adj.len()];
    let mut stack = vec![start];
    visited[start] = true;
    while let Some(u) = stack.pop() {
        for &v in &adj[u] {
            if !visited[v] {
                visited[v] = true;
                stack.push(v);
            }
        }
    }
    visited
}

/// Extracts a `SemanticSlice` whose callers and related signatures are ranked via
/// Personalized PageRank biased toward `options.workspace_files`, ordered
/// deterministically for KV prefix-cache stability, and bounded by `options.token_budget`
/// (`o200k_base`) without truncating mid-signature.
pub fn extract_ranked_token_slice(
    target_source: &str,
    file_path: &str,
    symbol_name: &str,
    symbols: &[Symbol],
    edges: &[SliceGraphEdge],
    options: &RankedSliceOptions,
) -> Option<SemanticSlice> {
    let mut sorted_symbols: Vec<&Symbol> = symbols.iter().collect();
    sorted_symbols.sort_by(|a, b| compare_symbols_deterministic(a, b));

    let target_idx = sorted_symbols
        .iter()
        .position(|s| s.file_path == file_path && s.name == symbol_name)?;
    let target = sorted_symbols[target_idx].clone();
    let body = target_source
        .get(target.start_byte..target.end_byte)
        .unwrap_or("")
        .to_string();

    let n = sorted_symbols.len();
    let mut id_to_idx: BTreeMap<&str, usize> = BTreeMap::new();
    let mut name_to_indices: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (idx, sym) in sorted_symbols.iter().enumerate() {
        id_to_idx.insert(sym.id.as_str(), idx);
        name_to_indices
            .entry(sym.name.as_str())
            .or_default()
            .push(idx);
    }

    let mut adj_sets: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
    let mut direct_callers = vec![false; n];

    for edge in edges {
        let Some(&caller_idx) = id_to_idx.get(edge.caller_id.as_str()) else {
            continue;
        };
        let callee_indices: Vec<usize> = if let Some(&exact) = id_to_idx.get(edge.callee_name.as_str())
        {
            vec![exact]
        } else {
            name_to_indices
                .get(edge.callee_name.as_str())
                .cloned()
                .unwrap_or_default()
        };

        for callee_idx in callee_indices {
            if caller_idx == callee_idx {
                continue;
            }
            adj_sets[caller_idx].insert(callee_idx);
            adj_sets[callee_idx].insert(caller_idx);
            if callee_idx == target_idx {
                direct_callers[caller_idx] = true;
            }
        }
    }

    let adj: Vec<Vec<usize>> = adj_sets
        .into_iter()
        .map(|s| s.into_iter().collect())
        .collect();

    let mut personalization = vec![0.0; n];
    personalization[target_idx] = 1.0;
    if !options.workspace_files.is_empty() && options.workspace_bias > 0.0 {
        for (idx, sym) in sorted_symbols.iter().enumerate() {
            if options.workspace_files.contains(&sym.file_path) {
                personalization[idx] += options.workspace_bias;
            }
        }
    }
    let p_sum: f64 = personalization.iter().sum();
    if p_sum > 0.0 {
        for p in &mut personalization {
            *p /= p_sum;
        }
    }

    let damping = options.damping.clamp(0.01, 0.99);
    let ranks = compute_personalized_pagerank(&adj, &personalization, damping, options.iterations);
    let component = reachable_component(&adj, target_idx);

    let mut candidates: Vec<RankedCandidate<'_>> = Vec::new();
    for (idx, &sym) in sorted_symbols.iter().enumerate() {
        if idx == target_idx {
            continue;
        }
        let kind = if direct_callers[idx] {
            CandidateKind::Caller
        } else if component[idx] || (sym.file_path == target.file_path && sym.is_exported) {
            CandidateKind::Dependency
        } else {
            continue;
        };

        candidates.push(RankedCandidate {
            sym,
            kind,
            score: ranks[idx],
            formatted: format_candidate_signature(sym),
        });
    }

    candidates.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| compare_symbols_deterministic(a.sym, b.sym))
    });

    let mut remaining_budget = options
        .token_budget
        .map(|budget| budget.saturating_sub(count_o200k_tokens(&body)));

    let mut caller_signatures = Vec::new();
    let mut dependency_signatures = Vec::new();

    for cand in candidates {
        if let Some(rem) = remaining_budget.as_mut() {
            let sig_tokens = count_o200k_tokens(&cand.formatted);
            if sig_tokens > *rem {
                continue;
            }
            *rem -= sig_tokens;
        }
        match cand.kind {
            CandidateKind::Caller => caller_signatures.push(cand.formatted),
            CandidateKind::Dependency => dependency_signatures.push(cand.formatted),
        }
    }

    Some(SemanticSlice {
        target_symbol: target,
        body,
        caller_signatures,
        dependency_signatures,
    })
}
