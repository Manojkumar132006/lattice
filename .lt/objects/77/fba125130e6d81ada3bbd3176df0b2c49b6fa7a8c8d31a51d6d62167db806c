# 01: Content-Addressed Mini Object Store (`lt-cas`)

**What to build:** A deterministic, content-addressable storage engine that hashes arbitrary byte payloads with SHA-256 and writes them to a 2-character fan-out directory structure (`objects/ab/cdef...`) using atomic temporary files, and reads them back while verifying cryptographic integrity to detect bit-rot corruption.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

## Sub-Tickets / Implementation Tasks
- [ ] **1.1: SHA-256 Byte Hasher:** Implement `hash_bytes(data: &[u8]) -> String` using the `sha2` crate, returning a lowercase 64-char hex string. Verify against terminal `echo "hello" | shasum -a 256`.
- [ ] **1.2: Atomic Fan-Out Object Writer (`put`):** Implement `put(root: &Path, data: &[u8]) -> io::Result<String>`. Create directory `objects/ab/` (first 2 chars), write to a unique temporary file, and atomically rename it to `objects/ab/cdef...`. Skip write if destination already exists.
- [ ] **1.3: Safe Object Reader with Corruption Detection (`get`):** Implement `get(root: &Path, hash: &str) -> io::Result<Vec<u8>>`. Read bytes from disk, re-hash, and return an `io::Error` if the hash does not match (bit-rot detection).
- [ ] **1.4: CLI Plumbing (`lt cas`):** Expose `lt cas put <file>` (prints hash) and `lt cas get <hash>` (prints content to stdout) in `crates/lt-cli`.
