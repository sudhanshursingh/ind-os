//! Build script for IndK kernel crate
//! Extracts git hash and build metadata for Gate G1 build provenance.

use std::process::Command;

fn main() {
    // Re-run if git HEAD changes
    println!("cargo:rerun-if-changed=../.git/HEAD");
    println!("cargo:rerun-if-changed=../.git/refs");

    let git_hash = Command::new("git")
        .args(["rev-parse", "--short=8", "HEAD"])
        .output()
        .ok()
        .and_then(|out| {
            if out.status.success() {
                String::from_utf8(out.stdout).ok().map(|s| s.trim().to_string())
            } else {
                None
            }
        })
        .unwrap_or_else(|| "unknown".to_string());

    let git_dirty = Command::new("git")
        .args(["status", "--porcelain"])
        .output()
        .ok()
        .map(|out| if out.stdout.is_empty() { "" } else { "-dirty" })
        .unwrap_or("");

    println!("cargo:rerun-if-env-changed=INDK_PLATFORM");
    let platform = std::env::var("INDK_PLATFORM").unwrap_or_else(|_| "qemu-virt".to_string());
    println!("cargo:rustc-env=INDK_GIT_HASH={}{}", git_hash, git_dirty);
    println!("cargo:rustc-env=INDK_TARGET_ARCH=aarch64");
    println!("cargo:rustc-env=INDK_PLATFORM={}", platform);

    println!("cargo::rustc-check-cfg=cfg(has_el0_testsuite)");
    println!("cargo::rustc-check-cfg=cfg(has_el0_daemons)");
    let manifest_dir = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let el0_ts = manifest_dir.join("../target/el0/testsuite.indbin");
    println!("cargo:rerun-if-changed=../target/el0/testsuite.indbin");
    if let Ok(canon) = el0_ts.canonicalize() {
        println!("cargo:rustc-cfg=has_el0_testsuite");
        println!("cargo:rustc-env=INDOS_EL0_TESTSUITE_BIN={}", canon.display());
    }

    let daemon_bins = [
        ("INDOS_EL0_INITD_BIN", "../target/el0/initd.indbin"),
        ("INDOS_EL0_DEVMGR_BIN", "../target/el0/devmgr.indbin"),
        ("INDOS_EL0_LOGD_BIN", "../target/el0/logd.indbin"),
        ("INDOS_EL0_UXD_BIN", "../target/el0/uxd.indbin"),
    ];
    for (_, rel) in &daemon_bins {
        println!("cargo:rerun-if-changed={}", rel);
    }
    let resolved: Vec<(&str, std::path::PathBuf)> = daemon_bins
        .iter()
        .filter_map(|(env_k, rel)| manifest_dir.join(rel).canonicalize().ok().map(|p| (*env_k, p)))
        .collect();
    if resolved.len() == daemon_bins.len() {
        println!("cargo:rustc-cfg=has_el0_daemons");
        for (env_k, path) in &resolved {
            println!("cargo:rustc-env={}={}", env_k, path.display());
        }
    }
}
