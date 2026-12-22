//! Aggiunge l'icona all'eseguibile di Windows.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=../../assets/prospicio.ico");
    println!("cargo:rerun-if-changed=../../assets/prospicio.rc");
    println!("cargo:rerun-if-env-changed=WindowsSdkDir");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // Fuori dal prompt di Visual Studio rc.exe può mancare nel PATH.
    let sdk = env::var_os("WindowsSdkDir").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default()).join("Windows Kits/10")
    });
    let rc = std::fs::read_dir(sdk.join("bin"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("x64/rc.exe"))
        .filter(|path| path.is_file())
        .max()
        .unwrap_or_else(|| "rc.exe".into());
    let res = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("prospicio.res");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let status = Command::new(rc)
        .current_dir(root)
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg("assets/prospicio.rc")
        .status()
        .expect("rc.exe non disponibile: installa Windows SDK");
    assert!(status.success(), "compilazione dell'icona fallita");
    println!("cargo:rustc-link-arg-bins={}", res.display());
}
