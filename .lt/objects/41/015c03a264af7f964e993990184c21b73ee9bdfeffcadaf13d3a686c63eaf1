use crate::{find_callers, AstEngine, AstError};
use lt_core::{Language, SemanticSlice};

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
