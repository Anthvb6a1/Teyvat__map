use std::path::PathBuf;
use std::process::Command;

#[test]
fn rebuild_index_exits_cleanly_when_tile_cache_is_empty() {
    let bin = env!("CARGO_BIN_EXE_teyvat_map");
    let tmp = std::env::temp_dir().join(format!("teyvat_cli_rebuild_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let fake_home = tmp.join("fake_home");
    let out_idx = tmp.join("out_index");
    std::fs::create_dir_all(&fake_home).unwrap();

    let output = Command::new(bin)
        .args(["--rebuild-index", "--index-dir"])
        .arg(&out_idx)
        .env("USERPROFILE", &fake_home)
        .output()
        .expect("failed to launch teyvat_map binary");

    assert!(
        !output.status.success(),
        "expected --rebuild-index with empty tile cache to fail cleanly"
    );

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn self_check_passes_with_bundled_index_and_samples() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if !repo_root.join("locator_index").is_dir() || !repo_root.join("spot_kinds.json").is_file() {
        return;
    }

    let bin = env!("CARGO_BIN_EXE_teyvat_map");
    let output = Command::new(bin)
        .arg("--self-check")
        .output()
        .expect("failed to launch teyvat_map --self-check");

    assert!(
        output.status.success(),
        "expected --self-check to pass, status={:?}, stderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
}
