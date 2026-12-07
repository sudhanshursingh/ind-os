#!/usr/bin/env python3
"""
Ind OS Deterministic Context Router (Programme EAO-02, Phase 3E).

Implements the 3-level targeted context loading workflow for any Ind OS
task, feature, subsystem, or source path — returning exact primary source
files, module documentation, dependencies, consumers, interfaces, tests,
hardware validation status, and known defects without scanning the whole repo.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

from architecture_inventory import analyze_dependencies, find_repo_root
from generate_repo_map import scan_rust_file

SUBSYSTEMS: dict[str, dict[str, Any]] = {
    "boot-arch": {
        "title": "Boot Sequence & AArch64 Core",
        "keywords": ["boot", "aarch64", "el2", "el1", "vbar", "errata", "main", "panic", "console", "logger", "time", "rtc", "ramoops", "mmudiag"],
        "doc": "docs/engineering/subsystems/boot-and-arch.md",
        "arch_section": "ARCHITECTURE_MAP.md §1–§2, §5",
        "primary_files": [
            "kernel/src/arch/aarch64/boot.s",
            "kernel/src/arch/aarch64/mod.rs",
            "kernel/src/arch/aarch64/cpu.rs",
            "kernel/src/main.rs",
            "kernel/src/time.rs",
            "kernel/src/bin/mmudiag.rs",
        ],
        "interfaces": ["kernel_main(dtb_addr)", "kernel_main_higher_half(kernel_root)", "SystemTimeSnapshot", "CpuFeatures"],
        "tests": [
            "make check",
            "make verify-dual-granule-qemu",
            "python3 ci/cold_boot_matrix.py",
            "python3 ci/verify_sp119_clock.py",
        ],
        "tier": "Tier 3 (Platform) / Tier 2 (Clock)",
        "hardware_status": "Physically Validated on Moto G60 (SP-70B..73, mmudiag); single Kryo Core 0 only.",
        "defects": ["DEBT-05 (EL0 on hanoip pending)", "DEBT-13 (PM6150 RTC sync pending HW log)"],
    },
    "memory": {
        "title": "Memory Management & DTB (16K/4K Dual-Granule)",
        "keywords": ["mm", "mmu", "page_table", "dtb", "frame", "heap", "slab", "asid", "oom", "pressure", "no-map", "16kb", "4kb", "layout"],
        "doc": "docs/engineering/subsystems/memory-management.md",
        "arch_section": "ARCHITECTURE_MAP.md §3",
        "primary_files": [
            "kernel/src/mm/mod.rs",
            "kernel/src/mm/dtb.rs",
            "kernel/src/mm/layout.rs",
            "kernel/src/mm/page_table.rs",
            "kernel/src/mm/frame.rs",
            "kernel/src/mm/heap.rs",
        ],
        "interfaces": ["PageTableManager16K", "PageTableManager4K", "KernelMemoryPlan", "PageFrameAllocator", "NOMAP_SHMEM_VA_BASE"],
        "tests": [
            "rustc --edition 2021 --test kernel/src/mm/dtb.rs -o /tmp/t_dtb && /tmp/t_dtb",
            "rustc --edition 2021 --test kernel/src/mm/layout.rs -o /tmp/t_lay && /tmp/t_lay",
            "rustc --edition 2021 --test kernel/src/mm/frame.rs -o /tmp/t_frm && /tmp/t_frm",
            "make verify-dual-granule-qemu",
        ],
        "tier": "Tier 1 (unit) -> Tier 3 (make verify-dual-granule-qemu & kernel-hanoip-mmudiag)",
        "hardware_status": "Physically Validated via mmudiag (256 MiB safe cap, no-map holes excluded).",
        "defects": ["6 GiB full DRAM expansion beyond 256 MiB window planned"],
    },
    "security": {
        "title": "Security Spine, IPC, Task & Syscalls",
        "keywords": ["security", "capability", "cap", "policy", "enf", "audit", "consent", "ui_bridge", "ipc", "syscall", "task", "smp", "formal", "redteam", "object", "loader", "indbin"],
        "doc": "docs/engineering/subsystems/security-spine.md",
        "arch_section": "ARCHITECTURE_MAP.md §4, §11–§12",
        "primary_files": [
            "kernel/src/capability/table.rs",
            "kernel/src/policy/engine.rs",
            "kernel/src/audit/log.rs",
            "kernel/src/consent/broker.rs",
            "kernel/src/consent/ui_bridge.rs",
            "kernel/src/syscall/mod.rs",
            "kernel/src/formal_models.rs",
        ],
        "interfaces": ["CapTable", "PolicyEngine", "AuditLog", "ConsentBroker", "KERNEL_UI_SECURITY_HOOKS", "handle_syscall"],
        "tests": [
            "rustc --edition 2021 --test tools/security_spine_ui_test.rs -o /tmp/t_sec && /tmp/t_sec --test-threads=1",
            "rustc --edition 2021 --test tools/verify_g10_models.rs -o /tmp/t_g10 && /tmp/t_g10",
            "python3 ci/check_zero_ambient_authority.py",
            "python3 ci/verify_g10_internal.py",
        ],
        "tier": "Tier 2 (security_spine_ui_test + g10_models) / Tier 4 (QEMU Stages 25..61)",
        "hardware_status": "Host + QEMU Verified (Stages 25..61, 156); DEBT-03 physical hanoip re-test pending.",
        "defects": ["DEBT-02/03 physical verification pending", "DEBT-07 unsafe comments", "G10 external audit blocked"],
    },
    "storage": {
        "title": "Storage, UFS, VFS & IndFS Persistence",
        "keywords": ["storage", "ufs", "ufshci", "ufs_hanoip", "sdhci", "virtio_blk", "vfs", "fs", "indfs", "journal", "fsck", "persist", "vfat_ro", "ext4_ro", "crc32"],
        "doc": "docs/engineering/subsystems/storage-and-fs.md",
        "arch_section": "ARCHITECTURE_MAP.md §8–§9",
        "primary_files": [
            "kernel/src/fs/persist.rs",
            "kernel/src/fs/indfs.rs",
            "kernel/src/fs/journal.rs",
            "kernel/src/fs/fsck.rs",
            "kernel/src/hal/platform/ufs_hanoip.rs",
            "kernel/src/drivers/ufshci.rs",
        ],
        "interfaces": ["boot_init_and_load_on", "flush_state_on", "IndFs", "SealedExclusiveHandoff", "UfsReadOnlyWriteGuard"],
        "tests": [
            "rustc --edition 2021 --test kernel/src/drivers/ufshci.rs -o /tmp/t_ufs && /tmp/t_ufs",
            "rustc --edition 2021 --test kernel/src/drivers/ufs_queue_lifecycle.rs -o /tmp/t_uql && /tmp/t_uql",
            "rustc --edition 2021 --test kernel/src/hal/platform/ufs_hanoip.rs -o /tmp/t_uh && /tmp/t_uh",
            "python3 ci/verify_persistent_qemu.py",
        ],
        "tier": "Tier 2 (unit + services_host_test) / Tier 3 (verify_persistent_qemu.py + kernel-hanoip)",
        "hardware_status": "PHYSICALLY CLOSED (c98fa6d Slot A indos_persist/kpan/last_parti*). Never alter GPT allowlist casually (Rule N-06).",
        "defects": ["hanoip_subsystems.rs MATRIX-HW-001 table still stale", "sdhci_hanoip RO probe unvalidated on silicon"],
    },
    "hanoip-drivers": {
        "title": "Moto G60 (hanoip) HAL & Silicon Drivers (Display, Touch, Wireless, PMIC, USB)",
        "keywords": ["hanoip", "display", "backlight", "touch", "ilitek", "geni_spi", "spmi", "pmic", "rpmh", "qcom_ipc", "smem", "glink", "qrtr", "qmi", "wifi", "wcn3990", "bt", "bluetooth", "usb", "dwc3", "i2c", "geni_i2c", "uart", "audio_hanoip", "battery_hanoip", "camera_hanoip", "probes", "resources", "wireless"],
        "doc": "docs/engineering/subsystems/hanoip-hal-drivers.md",
        "arch_section": "ARCHITECTURE_MAP.md §6–§7, §13–§16; HARDWARE_MAP.md",
        "primary_files": [
            "kernel/src/hal/platform/hanoip_display.rs",
            "kernel/src/hal/platform/hanoip_display/event_loop.rs",
            "kernel/src/hal/platform/hanoip_display/snapshot.rs",
            "kernel/src/hal/platform/display_panel.rs",
            "kernel/src/hal/platform/ilitek_tddi.rs",
            "kernel/src/hal/platform/geni_spi.rs",
            "kernel/src/hal/platform/hanoip_wireless.rs",
            "kernel/src/hal/platform/hanoip_wireless/coord.rs",
            "kernel/src/hal/platform/hanoip_wireless/wifi_bringup.rs",
            "kernel/src/hal/platform/hanoip_wireless/wifi_bt_api.rs",
            "kernel/src/drivers/qcom_ipc.rs",
            "kernel/src/drivers/qcom_ipc/pil_ssr.rs",
            "kernel/src/drivers/wcn3990_wifi.rs",
            "kernel/src/drivers/wcn3990_bt.rs",
            "kernel/src/drivers/spmi.rs",
            "kernel/src/drivers/usb_dwc3.rs",
            "kernel/src/hal/platform/hanoip_resources.rs",
        ],
        "interfaces": ["HardwareScreenPainter", "run_interactive_display_loop", "Coordinator", "SpmiBus", "SmemHwBus"],
        "tests": [
            "make kernel-hanoip",
            "rustc --edition 2021 --test kernel/src/drivers/qcom_ipc.rs -o /tmp/t_ipc && /tmp/t_ipc",
            "rustc --edition 2021 --test kernel/src/drivers/wifi_net.rs -o /tmp/t_net && /tmp/t_net",
            "rustc --edition 2021 --test kernel/src/drivers/wcn3990_bt.rs -o /tmp/t_bt && /tmp/t_bt",
            "rustc --edition 2021 --test kernel/src/drivers/spmi.rs -o /tmp/t_spmi && /tmp/t_spmi",
            "rustc --edition 2021 --test kernel/src/hal/platform/display_panel.rs -o /tmp/t_dp && /tmp/t_dp",
        ],
        "tier": "Tier 1 (driver unit tests) -> Tier 3 (make kernel-hanoip + fastboot boot)",
        "hardware_status": "Touch 29e34ad FROZEN & Physically Validated; simplefb scanout & GICv3/WDT Validated; SPMI/PMIC/WCN3990/QCOM_IPC/DWC3/I2C/Audio/Camera HAL are Host Verified / Hardware Validation Pending.",
        "defects": ["Backlight WLED/DCS HW write unverified", "WCN3990/MPSS/ADSP/CAM silicon logs pending", "hanoip_subsystems.rs matrix stale"],
    },
    "services": {
        "title": "Kernel System Services (Shared Audio, Battery, Alarm, Screenshot, Location, Comms, PkgMgr)",
        "keywords": ["services", "alarm", "audio", "battery", "camera", "location", "messaging", "music", "net", "pkgmgr", "screenshot", "telephony"],
        "doc": "docs/engineering/subsystems/system-services.md",
        "arch_section": "ARCHITECTURE_MAP.md §7; FEATURE_REGISTRY.md §3 (NAE)",
        "primary_files": [
            "kernel/src/services/mod.rs",
            "kernel/src/services/audio.rs",
            "kernel/src/services/battery.rs",
            "kernel/src/services/alarm.rs",
            "kernel/src/services/screenshot.rs",
            "kernel/src/services/location.rs",
            "kernel/src/services/pkgmgr.rs",
            "tools/services_host_test.rs",
        ],
        "interfaces": ["services::{alarm,audio,battery,camera,location,messaging,music,net,pkgmgr,screenshot,telephony}"],
        "tests": [
            "rustc --edition 2021 --test tools/services_host_test.rs -o /tmp/t_svc && /tmp/t_svc --test-threads=1",
            "python3 ci/check_zero_ambient_authority.py",
            "make check",
        ],
        "tier": "Tier 1/2 (services_host_test + make check)",
        "hardware_status": "Host + QEMU IndFS Verified (#![forbid(unsafe_code)]); live silicon telemetry depends on PM6150/ADSP/MPSS/CAM HW bring-up.",
        "defects": ["Honest offline fail-closed when HW unattached (Rule N-02)"],
    },
    "ui-apps": {
        "title": "Native UI Shell, Design System & Apps (EL1 kernel/src/ui + EL0 userspace/ux)",
        "keywords": ["ui", "shell", "ux", "actions", "layout", "render", "widgets", "tokens", "midnightzero", "cr-ux-002", "logo", "boot_animation", "font", "surfaces", "motion", "companion", "a11y", "settings", "clock", "calculator", "calendar", "contacts", "phone", "messages", "store", "notifications", "uxd"],
        "doc": "docs/engineering/subsystems/ui-shell-and-apps.md",
        "arch_section": "ARCHITECTURE_MAP.md §13, §17",
        "primary_files": [
            "kernel/src/ui/mod.rs",
            "kernel/src/ui/shell.rs",
            "kernel/src/ui/shell/state.rs",
            "kernel/src/ui/shell/actions.rs",
            "kernel/src/ui/shell/actions_system.rs",
            "kernel/src/ui/shell/layout.rs",
            "kernel/src/ui/shell/render_diagnostics.rs",
            "kernel/src/ui/shell/render_calendar_contacts.rs",
            "kernel/src/ui/components.rs",
            "kernel/src/ui/surfaces.rs",
            "kernel/src/ui/tokens.rs",
            "tools/emulator_ui_test.rs",
        ],
        "interfaces": ["PixelSurface", "IndosShellState", "layout_targets", "execute_ui_action", "handle_pointer_input", "render_shell_frame"],
        "tests": [
            "python3 ci/check_perf_budget.py",
            "rustc -O --edition 2021 --test tools/emulator_ui_test.rs -o /tmp/t_ui && /tmp/t_ui --test-threads=1",
            "cargo test --lib --manifest-path userspace/ux/Cargo.toml",
            "python3 ci/verify_g8.py",
        ],
        "tier": "Tier 1 (perf-check + ux lib) -> Tier 2 (emulator_ui_test) -> Tier 3 (kernel-hanoip)",
        "hardware_status": "Host + QEMU Verified (SP-119/143/158); pre-split UI physically exercised 2026-11-28; MidnightZero & shell/ split pending hanoip RAM-boot check.",
        "defects": ["Zero heap/unsafe enforced by ci/check_perf_budget.py", "Dual tree with userspace/ux (DEBT-01 HW side)", "7 unlinked Phase 11 drafts in userspace/ux"],
    },
    "userspace-ais": {
        "title": "EL0 Userspace Daemons & Advisory AIS Subsystem",
        "keywords": ["userspace", "ais", "libindus", "init", "initd", "devmgr", "logd", "store", "edit", "net", "testsuite", "el0", "neon", "aisd", "indus"],
        "doc": "docs/engineering/subsystems/userspace-and-ais.md",
        "arch_section": "ARCHITECTURE_MAP.md §10, §18",
        "primary_files": [
            "userspace/libindus/src/lib.rs",
            "userspace/libindus/src/el0_abi.rs",
            "userspace/ais/src/lib.rs",
            "userspace/init/src/lib.rs",
            "userspace/devmgr/src/lib.rs",
            "userspace/net/src/lib.rs",
            "kernel/src/userspace/runtime.rs",
        ],
        "interfaces": ["El0Req", "El0Resp", "IntentBroker", "ModelRuntimeSandbox", "launch_autonomous_runtime"],
        "tests": [
            "for c in init libindus devmgr shell logd store edit testsuite ais net ux; do cargo test --lib --manifest-path userspace/$c/Cargo.toml; done",
            "make el0-userspace",
            "python3 ci/verify_g5.py",
            "python3 ci/verify_g6.py",
        ],
        "tier": "Tier 1 (crate cargo test) -> Tier 2 (make el0-userspace) -> Tier 4 (QEMU Stage 152/155)",
        "hardware_status": "Host + QEMU Verified (EL0 multi-daemon Stage 155); not yet launched as EL0 on physical Moto G60.",
        "defects": ["PEN-008 LLM weights empty in ais/", "DEC-004 rustls crate not linked in userspace/net"],
    },
    "build-ci": {
        "title": "Build System, Packaging, Simulator & CI Verification",
        "keywords": ["build", "makefile", "ci", "qemu", "simulator", "evidence", "package", "flash", "verification", "perf", "unsafe", "tools", "engineering"],
        "doc": "docs/engineering/subsystems/build-ci-and-verification.md",
        "arch_section": "SYSTEM_OVERVIEW.md §2; TEST_REGISTRY.md",
        "primary_files": [
            "Makefile",
            "Cargo.toml",
            "tools/build_el0_userspace.py",
            "tools/package_boot_image.py",
            "ci/check_perf_budget.py",
            "ci/run_qemu_test.py",
            "kernel/src/verification.rs",
        ],
        "interfaces": ["make check", "make kernel", "make kernel-hanoip", "ci/verify_g*.py"],
        "tests": [
            "make perf-check",
            "make test-harness",
            "python3 ci/check_unsafe_budget.py",
            "python3 tools/engineering/validate_doc_links.py",
        ],
        "tier": "Tier 1..4 (see VERIFICATION_TIERS.md)",
        "hardware_status": "Docker indos-qemu:latest operational for QEMU; fastboot boot packager active.",
        "defects": ["indos-recovery/ nested git worktree inside repo root", "target_hanoip_check missing from .gitignore"],
    },
}


def resolve_targets(query: str, root: Path, deps_data: dict[str, Any]) -> tuple[list[str], list[str]]:
    q = query.strip().lower()
    matched_subsystems: list[str] = []
    matched_files: list[str] = []

    # 1. Exact or partial subsystem key / keyword match
    for key, info in SUBSYSTEMS.items():
        if q == key or any(kw in q for kw in info["keywords"]) or q in info["title"].lower():
            matched_subsystems.append(key)

    # 2. Direct file match if query looks like a file path or module name
    for path in sorted(set(list(deps_data["kernel_dependencies"].keys()) + list(deps_data["kernel_consumers"].keys()))):
        if q in path.lower():
            matched_files.append(path)

    # Map matched files back to subsystem if none matched directly
    if not matched_subsystems and matched_files:
        for key, info in SUBSYSTEMS.items():
            for pf in info["primary_files"]:
                if any(f == pf or f.startswith(pf.rsplit("/", 1)[0] + "/") for f in matched_files):
                    if key not in matched_subsystems:
                        matched_subsystems.append(key)

    return matched_subsystems, matched_files[:10]


def main() -> int:
    parser = argparse.ArgumentParser(description="Route an Ind OS task or file to its bounded context packet.")
    parser.add_argument("query", help="Subsystem, feature ID, topic keyword, or source path (e.g. 'display', 'qcom_ipc', 'storage', 'ui-apps')")
    parser.add_argument("--root", type=Path, default=None)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()

    root = find_repo_root(args.root)
    deps_data = analyze_dependencies(root)
    sub_keys, file_hits = resolve_targets(args.query, root, deps_data)

    if not sub_keys and not file_hits:
        print(f"No direct subsystem match for '{args.query}'. Available subsystems: {', '.join(SUBSYSTEMS.keys())}")
        print("Level 1 Entry: AGENTS.md -> docs/engineering/INDEX.md -> docs/engineering/bible/CURRENT_DIRECTION.md")
        return 1

    packet: dict[str, Any] = {
        "query": args.query,
        "level_1_always": [
            "AGENTS.md",
            "docs/engineering/INDEX.md",
            "docs/engineering/bible/CURRENT_DIRECTION.md",
            "docs/engineering/ACTIVE_WORK.md",
        ],
        "matched_subsystems": [],
        "matched_files": [],
    }

    for sk in sub_keys:
        info = SUBSYSTEMS[sk]
        file_stats = []
        for pf in info["primary_files"]:
            fp = root / pf
            if fp.is_file() and pf.endswith(".rs"):
                meta = scan_rust_file(fp, root)
                file_stats.append(
                    {
                        "path": pf,
                        "lines": meta["lines"],
                        "tests": meta["tests"],
                        "deps_count": len(deps_data["kernel_dependencies"].get(pf, [])),
                        "consumers_count": len(deps_data["kernel_consumers"].get(pf, [])),
                    }
                )
            else:
                file_stats.append({"path": pf, "exists": fp.exists()})
        packet["matched_subsystems"].append(
            {
                "id": sk,
                **info,
                "file_details": file_stats,
            }
        )

    for mf in file_hits:
        fp = root / mf
        meta = scan_rust_file(fp, root) if fp.is_file() else {}
        packet["matched_files"].append(
            {
                "path": mf,
                "lines": meta.get("lines", 0),
                "pub_types": meta.get("pub_types", [])[:8],
                "pub_fns": meta.get("pub_fns", [])[:8],
                "dependencies": deps_data["kernel_dependencies"].get(mf, []),
                "consumers": deps_data["kernel_consumers"].get(mf, []),
            }
        )

    if args.json:
        sys.stdout.write(json.dumps(packet, indent=2) + "\n")
        return 0

    print("=== TASK CONTEXT PACKET ===")
    print(f"Query: {args.query}")
    print("\n[Level 1 — Load First]")
    for p in packet["level_1_always"]:
        print(f"  - {p}")

    for sub in packet["matched_subsystems"]:
        print(f"\n[Level 2/3 — Subsystem: {sub['title']} ({sub['id']})]")
        print(f"  Subsystem Doc:  {sub['doc']}")
        print(f"  Arch/Maps:      {sub['arch_section']}")
        print(f"  Interfaces:     {', '.join(sub['interfaces'])}")
        print(f"  HW Status:      {sub['hardware_status']}")
        print(f"  Known Defects:  {'; '.join(sub['defects'])}")
        print(f"  Verify Tier:    {sub['tier']}")
        print("  Primary Files:")
        for fd in sub["file_details"]:
            if "lines" in fd:
                print(
                    f"    - {fd['path']} ({fd['lines']}L, tests={fd['tests']}, deps={fd['deps_count']}, consumers={fd['consumers_count']})"
                )
            else:
                print(f"    - {fd['path']} (exists={fd['exists']})")
        print("  Relevant Tests:")
        for t in sub["tests"]:
            print(f"    $ {t}")

    if packet["matched_files"]:
        print("\n[Direct File Matches & Blast Radius]")
        for mf in packet["matched_files"]:
            print(f"  * {mf['path']} ({mf['lines']}L)")
            if mf["pub_types"]:
                print(f"    Types:     {', '.join(mf['pub_types'])}")
            if mf["pub_fns"]:
                print(f"    Fns:       {', '.join(mf['pub_fns'])}")
            if mf["dependencies"]:
                print(f"    Deps:      {', '.join(mf['dependencies'][:8])}")
            if mf["consumers"]:
                print(f"    Consumers: {', '.join(mf['consumers'][:8])}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
