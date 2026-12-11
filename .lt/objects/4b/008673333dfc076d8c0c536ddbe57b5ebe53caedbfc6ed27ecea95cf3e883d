# 01: Content-Addressed Object & Token-Tree Store (`lt-store` / `lt-cas`)

**What to build:** A deterministic, zero-dependency Content-Addressed Store (`ObjectStore`) inside `.lt/objects/ab/cdef...` that hashes arbitrary payloads and `TokenTree` Merkle nodes with SHA-256, writes them atomically (temp file + rename), verifies integrity on read (bit-rot detection), and exposes `lt cas put <file>` and `lt cas get <hash>` via `lt-cli`.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

## Acceptance Criteria
- [ ] `hash_bytes(&[u8]) -> String` produces lowercase 64-char SHA-256 hex matching `shasum -a 256`.
- [ ] `ObjectStore::put(&self, data: &[u8])` writes atomically via `tempfile` + `rename` into `.lt/objects/<2-hex>/<62-hex>` and skips duplicate writes idempotently.
- [ ] `ObjectStore::get(&self, hash: &str)` reads bytes, re-hashes them, and returns a corruption error if the content does not match `hash`.
- [ ] `TokenTree` Merkle nodes (`lt-core`) serialize deterministically and round-trip through `ObjectStore`.
- [ ] `lt cas put <file>` and `lt cas get <hash>` work end-to-end from the CLI.
