use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=el0_crt0.s");
    println!("cargo:rerun-if-changed=linker_el0.ld");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("none") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR missing"));
    let crt0_obj = out_dir.join("el0_crt0.o");

    let status = Command::new("clang")
        .args([
            "--target=aarch64-unknown-none-elf",
            "-c",
            manifest_dir.join("el0_crt0.s").to_str().unwrap(),
            "-o",
            crt0_obj.to_str().unwrap(),
        ])
        .status()
        .expect("Failed to invoke clang for el0_crt0.s");

    assert!(status.success(), "clang failed assembling el0_crt0.s");

    println!("cargo:rustc-link-arg-bin=testsuite={}", crt0_obj.display());
    println!(
        "cargo:rustc-link-arg-bin=testsuite=-T{}",
        manifest_dir.join("linker_el0.ld").display()
    );
}
