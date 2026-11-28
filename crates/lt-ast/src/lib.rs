use lt_core::{AstLogicHash, Language, Symbol, SymbolKind, SymbolSkeleton};
use sha2::{Digest, Sha256};

pub struct AstEngine;

impl AstEngine {
    pub fn new() -> Self {
        Self
    }

    /// Computes an AST logic hash from a normalized token stream or code string,
    /// stripping whitespace and comments.
    pub fn compute_logic_hash(code: &str) -> AstLogicHash {
        let normalized: String = code
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty() && !l.starts_with("//") && !l.starts_with('#'))
            .collect::<Vec<_>>()
            .join(" ");

        let mut hasher = Sha256::new();
        hasher.update(normalized.as_bytes());
        AstLogicHash::new(hex::encode(hasher.finalize()))
    }

    /// Generates a high-density skeleton of the given code.
    pub fn extract_skeleton(&self, file_path: &str, content: &str, lang: Language) -> SymbolSkeleton {
        // Simple initial extractor; Tree-sitter grammars will be wired in next phase
        let mut symbols = Vec::new();
        let mut skeleton_lines = Vec::new();

        for (i, line) in content.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("pub fn ") || trimmed.starts_with("fn ") || trimmed.starts_with("export function ") || trimmed.starts_with("def ") {
                let name = trimmed
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("unknown")
                    .split('(')
                    .next()
                    .unwrap_or("unknown")
                    .to_string();

                let hash = Self::compute_logic_hash(trimmed);
                symbols.push(Symbol {
                    id: format!("{}:{}", file_path, name),
                    name: name.clone(),
                    kind: SymbolKind::Function,
                    file_path: file_path.to_string(),
                    start_byte: i * 20,
                    end_byte: (i + 1) * 20,
                    signature: trimmed.to_string(),
                    logic_hash: hash,
                    is_exported: trimmed.starts_with("pub ") || trimmed.starts_with("export "),
                });
                skeleton_lines.push(format!("{} {{ /* body */ }}", trimmed));
            } else if trimmed.starts_with("pub struct ") || trimmed.starts_with("struct ") || trimmed.starts_with("class ") || trimmed.starts_with("interface ") {
                skeleton_lines.push(trimmed.to_string());
            }
        }

        SymbolSkeleton {
            file_path: file_path.to_string(),
            language: lang,
            skeleton_code: skeleton_lines.join("\n"),
            symbols,
        }
    }
}
