use crate::{AstEngine, AstError};
use lt_core::{DiffKind, Language, SemVerImpact, SemanticDiffReport, Symbol, SymbolDiff, SymbolKind};
use std::collections::{BTreeMap, BTreeSet};

type SymKey = (SymbolKind, String);

fn sym_key(sym: &Symbol) -> SymKey {
    (sym.kind, sym.name.clone())
}

/// Computes a symbol-level semantic diff between `old_src` and `new_src`,
/// classifying logic vs. signature vs. formatting changes, computing `SemVerImpact`,
/// and finding impacted callers (`BlastRadius`) across `caller_corpus`.
pub fn semantic_diff_file(
    engine: &AstEngine,
    file_path: &str,
    old_src: &str,
    new_src: &str,
    lang: Language,
    caller_corpus: &[(&str, &str)],
) -> Result<SemanticDiffReport, AstError> {
    let old_syms = engine.extract_symbols(file_path, old_src, lang)?;
    let new_syms = engine.extract_symbols(file_path, new_src, lang)?;

    let old_map: BTreeMap<SymKey, Symbol> =
        old_syms.iter().map(|s| (sym_key(s), s.clone())).collect();
    let new_map: BTreeMap<SymKey, Symbol> =
        new_syms.iter().map(|s| (sym_key(s), s.clone())).collect();

    let mut changes = Vec::new();
    let mut overall_semver = SemVerImpact::None;

    for (key, old_sym) in &old_map {
        match new_map.get(key) {
            None => {
                let impact = if old_sym.is_exported {
                    SemVerImpact::Major
                } else {
                    SemVerImpact::Patch
                };
                overall_semver = overall_semver.max(impact);
                let callers = find_callers(engine, &old_sym.name, file_path, caller_corpus);
                changes.push(SymbolDiff {
                    name: old_sym.name.clone(),
                    kind: old_sym.kind,
                    file_path: file_path.to_string(),
                    change: DiffKind::Removed,
                    semver_impact: impact,
                    impacted_callers: callers,
                });
            }
            Some(new_sym) => {
                let (change, impact) = if old_sym.sig_hash != new_sym.sig_hash {
                    let impact = if old_sym.is_exported || new_sym.is_exported {
                        SemVerImpact::Major
                    } else {
                        SemVerImpact::Patch
                    };
                    (DiffKind::ModifiedSignature, impact)
                } else if old_sym.body_hash != new_sym.body_hash {
                    (DiffKind::ModifiedLogic, SemVerImpact::Patch)
                } else if old_src[old_sym.start_byte..old_sym.end_byte]
                    != new_src[new_sym.start_byte..new_sym.end_byte]
                {
                    (DiffKind::Reformatted, SemVerImpact::None)
                } else {
                    continue;
                };

                overall_semver = overall_semver.max(impact);
                let callers = if impact != SemVerImpact::None {
                    find_callers(engine, &new_sym.name, file_path, caller_corpus)
                } else {
                    Vec::new()
                };
                changes.push(SymbolDiff {
                    name: new_sym.name.clone(),
                    kind: new_sym.kind,
                    file_path: file_path.to_string(),
                    change,
                    semver_impact: impact,
                    impacted_callers: callers,
                });
            }
        }
    }

    for (key, new_sym) in &new_map {
        if !old_map.contains_key(key) {
            let impact = if new_sym.is_exported {
                SemVerImpact::Minor
            } else {
                SemVerImpact::Patch
            };
            overall_semver = overall_semver.max(impact);
            changes.push(SymbolDiff {
                name: new_sym.name.clone(),
                kind: new_sym.kind,
                file_path: file_path.to_string(),
                change: DiffKind::Added,
                semver_impact: impact,
                impacted_callers: Vec::new(),
            });
        }
    }

    Ok(SemanticDiffReport {
        changes,
        overall_semver,
    })
}

/// Finds symbol/file callers referencing `target_name` across `caller_corpus`,
/// excluding the target symbol's own definition.
pub fn find_callers(
    engine: &AstEngine,
    target_name: &str,
    _target_file: &str,
    caller_corpus: &[(&str, &str)],
) -> Vec<String> {
    let mut callers = BTreeSet::new();

    for &(path, src) in caller_corpus {
        let Some(lang) = crate::detect_language(path) else {
            continue;
        };
        let Ok(syms) = engine.extract_symbols(path, src, lang) else {
            continue;
        };
        for sym in syms {
            if sym.name == target_name {
                continue;
            }
            let body_slice = &src[sym.start_byte..sym.end_byte];
            if contains_identifier(body_slice, target_name) {
                callers.insert(format!("{path}::{}", sym.name));
            }
        }
    }

    callers.into_iter().collect()
}

fn contains_identifier(haystack: &str, ident: &str) -> bool {
    let mut start = 0usize;
    while let Some(pos) = haystack[start..].find(ident) {
        let abs = start + pos;
        let before_ok = abs == 0
            || !haystack[..abs]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
        let after_idx = abs + ident.len();
        let after_ok = after_idx == haystack.len()
            || !haystack[after_idx..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
        if before_ok && after_ok {
            return true;
        }
        start = abs + ident.len();
    }
    false
}
