use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some(PathBuf::from("rc.exe"));
    }

    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = fs::read_dir(kits_bin) {
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        versions.reverse();
        for ver_dir in versions {
            let candidate = ver_dir.join("x64").join("rc.exe");
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }

    None
}

fn main() {
    println!("cargo:rerun-if-changed=assets/umbrabar.rc");
    println!("cargo:rerun-if-changed=assets/umbrabar.ico");

    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".to_string());
    let rc_file = Path::new(&manifest_dir).join("assets").join("umbrabar.rc");
    if !rc_file.exists() {
        return;
    }

    let Some(rc_bin) = find_rc_exe() else {
        return;
    };

    let out_dir = env::var("OUT_DIR").unwrap();
    let res_out = Path::new(&out_dir).join("umbrabar.res");

    let status = Command::new(rc_bin)
        .args([
            "/nologo",
            "/fo",
            &res_out.to_string_lossy(),
            &rc_file.to_string_lossy(),
        ])
        .status();

    if let Ok(st) = status {
        if st.success() && res_out.exists() {
            println!("cargo:rustc-link-arg={}", res_out.display());
        }
    }
}
