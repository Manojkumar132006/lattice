use lt_core::{AstLogicHash, Symbol, SymbolKind};
use rusqlite::{params, Connection, Result};
use std::path::Path;

pub struct LocalStore {
    conn: Connection,
}

impl LocalStore {
    /// Opens or initializes the SQLite database inside `.lt/store.db`.
    pub fn open(lt_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(lt_dir).ok();
        let db_path = lt_dir.join("store.db");
        let conn = Connection::open(db_path)?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS symbols (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                kind TEXT NOT NULL,
                file_path TEXT NOT NULL,
                start_byte INTEGER NOT NULL,
                end_byte INTEGER NOT NULL,
                signature TEXT NOT NULL,
                logic_hash TEXT NOT NULL,
                is_exported INTEGER NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS op_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp DATETIME DEFAULT CURRENT_TIMESTAMP,
                operation TEXT NOT NULL,
                details TEXT NOT NULL
            )",
            [],
        )?;

        Ok(Self { conn })
    }

    /// Stores or updates an extracted symbol.
    pub fn save_symbol(&self, sym: &Symbol) -> Result<()> {
        let kind_str = format!("{:?}", sym.kind);
        self.conn.execute(
            "INSERT OR REPLACE INTO symbols (id, name, kind, file_path, start_byte, end_byte, signature, logic_hash, is_exported)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                sym.id,
                sym.name,
                kind_str,
                sym.file_path,
                sym.start_byte,
                sym.end_byte,
                sym.signature,
                sym.logic_hash.0,
                if sym.is_exported { 1 } else { 0 }
            ],
        )?;
        Ok(())
    }

    /// Retrieves all symbols for a given file path.
    pub fn get_symbols_by_file(&self, path: &str) -> Result<Vec<Symbol>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, kind, file_path, start_byte, end_byte, signature, logic_hash, is_exported
             FROM symbols WHERE file_path = ?1",
        )?;

        let rows = stmt.query_map(params![path], |row| {
            let kind_str: String = row.get(2)?;
            let kind = match kind_str.as_str() {
                "Function" => SymbolKind::Function,
                "Method" => SymbolKind::Method,
                "Class" => SymbolKind::Class,
                "Struct" => SymbolKind::Struct,
                "Trait" => SymbolKind::Trait,
                "Interface" => SymbolKind::Interface,
                "Enum" => SymbolKind::Enum,
                "Module" => SymbolKind::Module,
                _ => SymbolKind::Constant,
            };

            let is_exported_int: i32 = row.get(8)?;
            Ok(Symbol {
                id: row.get(0)?,
                name: row.get(1)?,
                kind,
                file_path: row.get(3)?,
                start_byte: row.get(4)?,
                end_byte: row.get(5)?,
                signature: row.get(6)?,
                logic_hash: AstLogicHash(row.get(7)?),
                is_exported: is_exported_int == 1,
            })
        })?;

        let mut symbols = Vec::new();
        for sym in rows {
            symbols.push(sym?);
        }
        Ok(symbols)
    }

    /// Logs an operation to the local audit log.
    pub fn log_op(&self, op: &str, details: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO op_log (operation, details) VALUES (?1, ?2)",
            params![op, details],
        )?;
        Ok(())
    }
}
