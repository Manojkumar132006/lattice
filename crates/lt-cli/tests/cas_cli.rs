use std::fs;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn cli_init_and_cas_put_get_sample_objects_cleaned_up() {
    let dir = tempdir().unwrap();
    let lt_bin = env!("CARGO_BIN_EXE_lt");

    let init_out = Command::new(lt_bin)
        .arg("init")
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        init_out.status.success(),
        "lt init failed: {}",
        String::from_utf8_lossy(&init_out.stderr)
    );
    assert!(dir.path().join(".lt/objects").exists());

    // Create multiple sample files (Rust source, JSON metadata, empty, binary bytes)
    // inside the tempdir so they are automatically cleaned up after the test.
    let samples: Vec<(&str, &[u8])> = vec![
        ("sample.rs", b"pub fn hello() -> &'static str { \"world\" }\n"),
        ("empty.txt", b""),
        ("tree.json", br#"{"entries":{"a.rs":"0000"}}"#),
        ("bytes.bin", &[0x00, 0x01, 0xfe, 0xff, 0x42]),
    ];

    let mut hashes = Vec::new();
    for (name, bytes) in &samples {
        let file_path = dir.path().join(name);
        fs::write(&file_path, bytes).unwrap();

        let put_out = Command::new(lt_bin)
            .args(["cas", "put", name])
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(
            put_out.status.success(),
            "lt cas put {name} failed: {}",
            String::from_utf8_lossy(&put_out.stderr)
        );

        let hash = String::from_utf8(put_out.stdout).unwrap().trim().to_string();
        assert_eq!(hash.len(), 64, "expected 64-char sha256 hex for {name}");
        assert!(
            hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            "hash must be lowercase hex"
        );

        let (prefix, rest) = hash.split_at(2);
        assert!(dir.path().join(".lt/objects").join(prefix).join(rest).exists());
        hashes.push((hash, *bytes));
    }

    // Verify `lt cas get <hash>` returns exact bytes for every sample object.
    for (hash, expected_bytes) in &hashes {
        let get_out = Command::new(lt_bin)
            .args(["cas", "get", hash])
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(
            get_out.status.success(),
            "lt cas get {hash} failed: {}",
            String::from_utf8_lossy(&get_out.stderr)
        );
        assert_eq!(&get_out.stdout, expected_bytes);
    }

    // Verify `lt cas get` fails on an unknown hash.
    let missing_hash = "0".repeat(64);
    let missing_out = Command::new(lt_bin)
        .args(["cas", "get", &missing_hash])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(!missing_out.status.success());
}

#[test]
fn cli_help_hides_cas_plumbing_and_runs_porcelain_commands() {
    let dir = tempdir().unwrap();
    let lt_bin = env!("CARGO_BIN_EXE_lt");

    // `lt --help` should not advertise internal `cas` plumbing
    let help_out = Command::new(lt_bin).arg("--help").output().unwrap();
    assert!(help_out.status.success());
    let help_text = String::from_utf8(help_out.stdout).unwrap();
    assert!(!help_text.contains("\n  cas "), "cas should be hidden from --help");

    // `lt status` before `lt init` should fail cleanly
    let pre_status = Command::new(lt_bin)
        .arg("status")
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(!pre_status.status.success());

    // Initialize repo and run `lt status`, `lt diff`, and `lt skeleton`
    assert!(Command::new(lt_bin)
        .arg("init")
        .current_dir(dir.path())
        .output()
        .unwrap()
        .status
        .success());

    let status_out = Command::new(lt_bin)
        .arg("status")
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(status_out.status.success());

    let diff_out = Command::new(lt_bin)
        .arg("diff")
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(diff_out.status.success());

    let sample_rs = dir.path().join("demo.rs");
    fs::write(
        &sample_rs,
        "pub fn compute(x: i32) -> i32 {\n    x + 1\n}\n",
    )
    .unwrap();
    let skel_out = Command::new(lt_bin)
        .args(["skeleton", "demo.rs"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(skel_out.status.success());
    let skel_text = String::from_utf8(skel_out.stdout).unwrap();
    assert!(skel_text.contains("pub fn compute(x: i32) -> i32"));
}
