use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=icons/app_icon.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let res_path = out_dir.join("app_icon.res");
    let fo_arg = format!("/FO{}", res_path.display());

    let llvm_rc_candidates = [
        "llvm-rc",
        r"C:\Program Files\LLVM\bin\llvm-rc.exe",
    ];

    let mut status = None;
    for tool in llvm_rc_candidates {
        if let Ok(st) = Command::new(tool)
            .args(["/no-preprocess", &fo_arg, "app.rc"])
            .status()
        {
            status = Some(st);
            break;
        }
    }

    if status.is_none() {
        if let Ok(st) = Command::new("rc.exe")
            .args(["/nologo", "/fo", &res_path.to_string_lossy(), "app.rc"])
            .status()
        {
            status = Some(st);
        }
    }

    let status = status.expect("Failed to invoke llvm-rc or rc.exe to compile app.rc");
    if !status.success() {
        panic!("Resource compiler failed with status: {status}");
    }

    println!("cargo:rustc-link-arg-bins={}", res_path.display());
}
