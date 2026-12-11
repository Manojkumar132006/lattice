# Exercise 1: Build a Content-Addressed Mini Object Store in Rust

This is your first hands-on systems programming exercise. It teaches you the core foundation underlying both **Git** and **Lattice**: **content-addressable storage (CAS)**.

In a normal filesystem, data is stored by **name** (`/path/to/my_file.txt`). If the contents change, the name stays the same.  
In a content-addressed store, data is stored by its **cryptographic hash** (`objects/ab/cdef1234...`). If the contents change by even 1 bit, its address completely changes.

---

## 🎯 The Goals

You will implement three core functions:

1. **`hash_bytes(data: &[u8]) -> String`**
   - Returns the lowercase hexadecimal SHA-256 hash of the input bytes.
   - Test against your terminal: `echo -n "hello" | shasum -a 256`.

2. **`put(root: &Path, data: &[u8]) -> io::Result<String>`**
   - Hashes `data`.
   - Takes the first 2 characters of the hash as a directory name (`objects/ab/`).
   - Takes the remaining 62 characters as the filename (`objects/ab/cdef...`).
   - Writes `data` to disk atomically.
   - If the object already exists, skips writing (content-addressing is idempotent).
   - Returns the 64-character hash.

3. **`get(root: &Path, hash: &str) -> io::Result<Vec<u8>>`**
   - Locates the object from its 64-character hash.
   - Reads the bytes from disk.
   - **Verification:** Re-hashes the bytes on read to detect data corruption! If the hash doesn't match, return an error.

---

## 💡 Systems Engineering Questions to Think About

1. **Atomic Writes:** Why shouldn't you write directly to `objects/ab/cdef...`?  
   *What happens if your power cuts or process dies halfway through writing a 10MB file?*  
   *Hint:* Write to a temporary file in the same filesystem, then use an atomic rename (`fs::rename`).
2. **The 2-character fan-out:** Why does Git split `abcdef...` into `ab/cdef...` instead of storing 500,000 files in one flat folder?  
   *Hint:* Traditional Linux/Unix filesystems (ext4, APFS) degrade in performance when a single directory contains tens of thousands of file entries. A 2-character prefix creates $16^2 = 256$ subdirectories, evenly distributing the filesystem inodes.
3. **Immutability:** Why do you never need to "update" an object in a CAS store?

---

## 🚀 Starter Scaffold

You can write this in a small standalone Rust binary or as part of `crates/lt-store/src/cas.rs`. 

When you're ready to write your first implementation or want guidance on error handling with `std::io::Result`, just ask!
