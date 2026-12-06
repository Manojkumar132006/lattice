use std::fs;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn cli_init_and_cas_put_get_roundtrip() {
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

    let sample_file = dir.path().join("sample.rs");
    let sample_bytes = b"pub fn hello() -> &'static str { \"world\" }\n";
    fs::write(&sample_file, sample_bytes).unwrap();

    let put_out = Command::new(lt_bin)
        .args(["cas", "put", "sample.rs"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        put_out.status.success(),
        "lt cas put failed: {}",
        String::from_utf8_lossy(&put_out.stderr)
    );

    let hash = String::from_utf8(put_out.stdout).unwrap().trim().to_string();
    assert_eq!(hash.len(), 64);

    let get_out = Command::new(lt_bin)
        .args(["cas", "get", &hash])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        get_out.status.success(),
        "lt cas get failed: {}",
        String::from_utf8_lossy(&get_out.stderr)
    );
    assert_eq!(get_out.stdout, sample_bytes);
}
