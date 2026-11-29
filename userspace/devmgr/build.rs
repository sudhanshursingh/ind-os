use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR missing"));
    let rt_asm = manifest_dir.join("../libindus/el0_daemon_rt.s");
    let linker = manifest_dir.join("../testsuite/linker_el0.ld");
    println!("cargo:rerun-if-changed={}", rt_asm.display());
    println!("cargo:rerun-if-changed={}", linker.display());

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("none") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let rt_obj = out_dir.join("el0_daemon_rt.o");
    let status = Command::new("clang")
        .args(["--target=aarch64-unknown-none-elf", "-c", rt_asm.to_str().unwrap(), "-o", rt_obj.to_str().unwrap()])
        .status()
        .expect("Failed to invoke clang for EL0 daemon runtime");
    assert!(status.success(), "clang failed assembling el0_daemon_rt.s");
    println!("cargo:rustc-link-arg-bin=devmgr={}", rt_obj.display());
    println!("cargo:rustc-link-arg-bin=devmgr=-T{}", linker.display());
}
