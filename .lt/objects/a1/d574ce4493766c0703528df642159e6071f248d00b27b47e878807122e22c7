use crate::{AstEngine, AstError};
use lt_core::{Language, MergeResult, SemanticConflict, Symbol, SymbolKind};
use std::collections::{BTreeMap, BTreeSet};

type SymKey = (SymbolKind, String);

fn sym_key(sym: &Symbol) -> SymKey {
    (sym.kind, sym.name.clone())
}

/// Performs a symbol-level 3-way semantic merge across `base_src`, `ours_src`,
/// and `theirs_src`. Disjoint symbol edits in the same file auto-merge cleanly;
/// formatting-only edits never conflict; same-symbol logic collisions emit
/// first-class `SemanticConflict`s without aborting.
pub fn semantic_merge_file(
    engine: &AstEngine,
    file_path: &str,
    base_src: &str,
    ours_src: &str,
    theirs_src: &str,
    lang: Language,
) -> Result<MergeResult, AstError> {
    let base_syms = engine.extract_symbols(file_path, base_src, lang)?;
    let ours_syms = engine.extract_symbols(file_path, ours_src, lang)?;
    let theirs_syms = engine.extract_symbols(file_path, theirs_src, lang)?;

    let ours_map: BTreeMap<SymKey, Symbol> =
        ours_syms.iter().map(|s| (sym_key(s), s.clone())).collect();
    let theirs_map: BTreeMap<SymKey, Symbol> = theirs_syms
        .iter()
        .map(|s| (sym_key(s), s.clone()))
        .collect();
    let base_keys: BTreeSet<SymKey> = base_syms.iter().map(sym_key).collect();

    let mut out = String::new();
    let mut pos = 0usize;
    let mut conflicts = Vec::new();
    let mut auto_merged_symbols = Vec::new();

    for base_sym in &base_syms {
        // Skip nested symbols (e.g. methods inside an impl/class) if already covered by outer span
        if base_sym.start_byte < pos {
            continue;
        }
        out.push_str(&base_src[pos..base_sym.start_byte]);
        pos = base_sym.end_byte;

        let key = sym_key(base_sym);
        let ours_sym = ours_map.get(&key);
        let theirs_sym = theirs_map.get(&key);

        match (ours_sym, theirs_sym) {
            (Some(o), Some(t)) => {
                let o_changed = o.logic_hash != base_sym.logic_hash;
                let t_changed = t.logic_hash != base_sym.logic_hash;

                if !o_changed && !t_changed {
                    out.push_str(&base_src[base_sym.start_byte..base_sym.end_byte]);
                } else if o_changed && !t_changed {
                    out.push_str(&ours_src[o.start_byte..o.end_byte]);
                    auto_merged_symbols.push(base_sym.name.clone());
                } else if !o_changed && t_changed {
                    out.push_str(&theirs_src[t.start_byte..t.end_byte]);
                    auto_merged_symbols.push(base_sym.name.clone());
                } else if o.logic_hash == t.logic_hash {
                    // Convergent edit: both branches made the exact same semantic change
                    out.push_str(&ours_src[o.start_byte..o.end_byte]);
                    auto_merged_symbols.push(base_sym.name.clone());
                } else {
                    // True semantic collision on the same symbol
                    conflicts.push(SemanticConflict {
                        symbol_name: base_sym.name.clone(),
                        file_path: file_path.to_string(),
                        base_hash: Some(base_sym.logic_hash.clone()),
                        ours_hash: Some(o.logic_hash.clone()),
                        theirs_hash: Some(t.logic_hash.clone()),
                    });
                    out.push_str(&format!(
                        "<<<<<<< ours (symbol: {})\n{}\n=======\n{}\n>>>>>>> theirs (symbol: {})",
                        base_sym.name,
                        &ours_src[o.start_byte..o.end_byte],
                        &theirs_src[t.start_byte..t.end_byte],
                        base_sym.name
                    ));
                }
            }
            (Some(o), None) => {
                if o.logic_hash == base_sym.logic_hash {
                    // `theirs` deleted an unmodified symbol
                    auto_merged_symbols.push(base_sym.name.clone());
                } else {
                    // `ours` modified while `theirs` deleted -> conflict
                    conflicts.push(SemanticConflict {
                        symbol_name: base_sym.name.clone(),
                        file_path: file_path.to_string(),
                        base_hash: Some(base_sym.logic_hash.clone()),
                        ours_hash: Some(o.logic_hash.clone()),
                        theirs_hash: None,
                    });
                    out.push_str(&format!(
                        "<<<<<<< ours (symbol: {})\n{}\n=======\n/* deleted in theirs */\n>>>>>>> theirs (symbol: {})",
                        base_sym.name,
                        &ours_src[o.start_byte..o.end_byte],
                        base_sym.name
                    ));
                }
            }
            (None, Some(t)) => {
                if t.logic_hash == base_sym.logic_hash {
                    // `ours` deleted an unmodified symbol
                    auto_merged_symbols.push(base_sym.name.clone());
                } else {
                    conflicts.push(SemanticConflict {
                        symbol_name: base_sym.name.clone(),
                        file_path: file_path.to_string(),
                        base_hash: Some(base_sym.logic_hash.clone()),
                        ours_hash: None,
                        theirs_hash: Some(t.logic_hash.clone()),
                    });
                    out.push_str(&format!(
                        "<<<<<<< ours (symbol: {})\n/* deleted in ours */\n=======\n{}\n>>>>>>> theirs (symbol: {})",
                        base_sym.name,
                        &theirs_src[t.start_byte..t.end_byte],
                        base_sym.name
                    ));
                }
            }
            (None, None) => {
                // Both deleted the symbol cleanly
                auto_merged_symbols.push(base_sym.name.clone());
            }
        }
    }

    out.push_str(&base_src[pos..]);

    // Append newly added symbols from `ours` and `theirs`
    let mut handled_added = BTreeSet::new();
    for o in &ours_syms {
        let key = sym_key(o);
        if base_keys.contains(&key) || !handled_added.insert(key.clone()) {
            continue;
        }
        if let Some(t) = theirs_map.get(&key) {
            if o.logic_hash == t.logic_hash {
                out.push_str("\n\n");
                out.push_str(&ours_src[o.start_byte..o.end_byte]);
                auto_merged_symbols.push(o.name.clone());
            } else {
                conflicts.push(SemanticConflict {
                    symbol_name: o.name.clone(),
                    file_path: file_path.to_string(),
                    base_hash: None,
                    ours_hash: Some(o.logic_hash.clone()),
                    theirs_hash: Some(t.logic_hash.clone()),
                });
                out.push_str(&format!(
                    "\n\n<<<<<<< ours (symbol: {})\n{}\n=======\n{}\n>>>>>>> theirs (symbol: {})",
                    o.name,
                    &ours_src[o.start_byte..o.end_byte],
                    &theirs_src[t.start_byte..t.end_byte],
                    o.name
                ));
            }
        } else {
            out.push_str("\n\n");
            out.push_str(&ours_src[o.start_byte..o.end_byte]);
            auto_merged_symbols.push(o.name.clone());
        }
    }

    for t in &theirs_syms {
        let key = sym_key(t);
        if base_keys.contains(&key) || ours_map.contains_key(&key) || !handled_added.insert(key) {
            continue;
        }
        out.push_str("\n\n");
        out.push_str(&theirs_src[t.start_byte..t.end_byte]);
        auto_merged_symbols.push(t.name.clone());
    }

    Ok(MergeResult {
        merged_source: out,
        conflicts,
        auto_merged_symbols,
    })
}
