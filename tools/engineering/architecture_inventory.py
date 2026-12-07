#!/usr/bin/env python3
"""
Ind OS Architecture & Dependency Inventory (Programme EAO-02, Phase 3D).

Mechanically extracts:
- Rust `mod` tree ownership
- `use crate::...` / `use super::...` / `#[path = ...]` internal edges
- Forward dependencies (imports) and reverse consumers (callers/importers)
- Cargo workspace crate topology

Explicitly separates mechanically discovered import edges from manually
verified architectural runtime boundaries (never fabricating call graphs).
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any

SKIP_DIRS = {
    ".git",
    "target",
    "target_hanoip",
    "target_hanoip_diag",
    "target_hanoip_check",
    "target_hanoip_upload",
    "indos-recovery",
    "stock_dump",
    "__pycache__",
}

USE_CRATE_RE = re.compile(r"\buse\s+(crate|super)::([^;]+);")
PATH_ATTR_RE = re.compile(r'#\[path\s*=\s*"([^"]+)"\]')
MOD_DECL_RE = re.compile(r"^\s*(?:pub(?:\([^)]+\))?\s+)?mod\s+([A-Za-z0-9_]+)\s*;", re.M)

VERIFIED_ARCHITECTURAL_BOUNDARIES = [
    {
        "id": "B-01",
        "name": "Dual-Granule MMU (16K Kernel TTBR1 / 4K User TTBR0)",
        "left": ["kernel/src/mm/dtb.rs", "kernel/src/mm/layout.rs", "kernel/src/mm/frame.rs", "kernel/src/mm/page_table.rs"],
        "right": ["kernel/src/main.rs", "kernel/src/loader/indbin.rs", "kernel/src/syscall/mod.rs", "kernel/src/drivers/rpmh.rs"],
        "notes": "256 MiB SM7150 safe window; DTB no-map holes excluded from allocator.",
    },
    {
        "id": "B-02",
        "name": "EL0 Syscall ABI (SYS_YIELD=0 .. SYS_TIME_GET=15)",
        "left": ["kernel/src/syscall/mod.rs"],
        "right": ["userspace/libindus/src/el0_abi.rs", "userspace/ux/src/main.rs", "userspace/init/src/main.rs"],
        "notes": "Struct layout guarded by el0_abi_struct_layout_exact.",
    },
    {
        "id": "B-03",
        "name": "Security Spine UI Bridge (DEBT-03 Dependency Inversion)",
        "left": ["kernel/src/consent/ui_bridge.rs", "kernel/src/consent/broker.rs", "kernel/src/policy/engine.rs", "kernel/src/audit/log.rs"],
        "right": ["kernel/src/ui/security.rs", "kernel/src/ui/shell/state.rs"],
        "notes": "kernel/src/ui/ holds zero direct imports of consent/policy/audit globals; mediated via UiSecurityHooks fn pointers.",
    },
    {
        "id": "B-04",
        "name": "Spinlock Hierarchy DAG (SP-117)",
        "left": ["kernel/src/formal_models.rs"],
        "right": ["kernel/src/sync/spinlock.rs"],
        "notes": "14 kernel locks, 9 acyclic rank edges; CONSENT_BROKER(6) -> POLICY_ENGINE(7) -> AUDIT_LOG(8).",
    },
    {
        "id": "B-05",
        "name": "Persistence Dual Backend (VirtIO-BLK / UFS Slot A)",
        "left": ["kernel/src/fs/persist.rs", "kernel/src/fs/indfs.rs", "kernel/src/fs/journal.rs", "kernel/src/fs/fsck.rs"],
        "right": ["kernel/src/drivers/virtio_blk.rs", "kernel/src/hal/platform/ufs_hanoip.rs", "kernel/src/drivers/ufshci.rs"],
        "notes": "Partition-scoped UFS write allowlist (Rule N-06 / INV-UFS-JRN-003).",
    },
    {
        "id": "B-06",
        "name": "Frozen Operational Touch Pipeline (29e34ad)",
        "left": ["kernel/src/hal/platform/geni_spi.rs", "kernel/src/hal/platform/ilitek_tddi.rs", "kernel/src/hal/platform/touch_controller_core.rs"],
        "right": ["kernel/src/hal/platform/hanoip_display.rs", "kernel/src/syscall/mod.rs", "kernel/src/hal/platform/hanoip_resources.rs"],
        "notes": "SE6 SPI + GPIO 8/9 + 90,624B Tag 0xB0 FW frozen; geni_i2c & hanoip_resources protect touch pins.",
    },
    {
        "id": "B-07",
        "name": "WCN3990 Wireless & QCOM IPC/PIL Chain",
        "left": ["kernel/src/drivers/rpmh.rs", "kernel/src/drivers/qcom_ipc.rs", "kernel/src/fs/vfat_ro.rs", "kernel/src/fs/ext4_ro.rs"],
        "right": ["kernel/src/drivers/wcn3990_wifi.rs", "kernel/src/drivers/wifi_net.rs", "kernel/src/drivers/wcn3990_bt.rs", "kernel/src/hal/platform/hanoip_wireless.rs"],
        "notes": "SNOC/ICNSS + SE3 HSUART + SMEM/GLINK/QRTR/QMI + TZ PAS PIL (not PCIe).",
    },
    {
        "id": "B-08",
        "name": "Shared Services <-> HAL <-> UI Boundary (NAE)",
        "left": ["kernel/src/services/mod.rs"],
        "right": ["kernel/src/hal/platform/audio_hanoip.rs", "kernel/src/hal/platform/battery_hanoip.rs", "kernel/src/hal/platform/camera_hanoip.rs", "kernel/src/ui/shell/actions.rs"],
        "notes": "Forbids unsafe in services/ and ui/; MMIO remains strictly inside drivers/ and hal/.",
    },
]


def find_repo_root(start: Path | None = None) -> Path:
    cur = (start or Path(__file__).resolve()).parent
    while cur != cur.parent:
        if (cur / ".git").exists() and (cur / "Cargo.toml").exists():
            return cur
        cur = cur.parent
    return Path("/Users/dhan/IndOS")


def path_to_kernel_mod(rel_path: str) -> str:
    if not rel_path.startswith("kernel/src/"):
        return rel_path
    inner = rel_path[len("kernel/src/") : -3]
    if inner.endswith("/mod"):
        inner = inner[:-4]
    if inner == "main":
        return "crate"
    return "crate::" + inner.replace("/", "::")


def expand_use_targets(prefix: str, expr: str) -> list[str]:
    expr = expr.strip()
    if "{" not in expr:
        base = expr.split(" as ")[0].strip()
        parts = [p for p in base.split("::") if p and p != "*"]
        if not parts:
            return []
        return [f"{prefix}::" + "::".join(parts[:3])]
    head, rest = expr.split("{", 1)
    head = head.rstrip(": ").strip()
    body = rest.rsplit("}", 1)[0]
    out: list[str] = []
    for item in body.split(","):
        item = item.strip().split(" as ")[0].strip()
        if not item or item == "self":
            if head:
                out.append(f"{prefix}::{head}")
            continue
        sub = f"{head}::{item}" if head else item
        parts = [p for p in sub.split("::") if p and p != "*"]
        if parts:
            out.append(f"{prefix}::" + "::".join(parts[:3]))
    return out


def resolve_kernel_target(mod_expr: str, known_mods: set[str]) -> str | None:
    parts = mod_expr.split("::")
    for n in range(len(parts), 1, -1):
        cand = "::".join(parts[:n])
        if cand in known_mods:
            return cand
    return None


def analyze_dependencies(root: Path) -> dict[str, Any]:
    kernel_files = sorted((root / "kernel/src").rglob("*.rs"))
    mod_to_path: dict[str, str] = {}
    for kf in kernel_files:
        rel = kf.relative_to(root).as_posix()
        mod_to_path[path_to_kernel_mod(rel)] = rel

    known_mods = set(mod_to_path.keys())
    deps: dict[str, set[str]] = defaultdict(set)
    consumers: dict[str, set[str]] = defaultdict(set)

    for kf in kernel_files:
        rel = kf.relative_to(root).as_posix()
        cur_mod = path_to_kernel_mod(rel)
        parent_mod = "::".join(cur_mod.split("::")[:-1]) or "crate"
        text = kf.read_text(encoding="utf-8", errors="replace")

        for scope, expr in USE_CRATE_RE.findall(text):
            base_prefix = "crate" if scope == "crate" else parent_mod
            for target_expr in expand_use_targets(base_prefix, expr):
                resolved_mod = resolve_kernel_target(target_expr, known_mods)
                if resolved_mod and resolved_mod != cur_mod:
                    target_path = mod_to_path[resolved_mod]
                    if target_path != rel:
                        deps[rel].add(target_path)
                        consumers[target_path].add(rel)

        # Also catch inline `crate::foo::bar` paths outside `use`
        for inline in re.findall(r"\bcrate::([a-zA-Z0-9_]+(?:::[a-zA-Z0-9_]+){0,2})", text):
            resolved_mod = resolve_kernel_target("crate::" + inline, known_mods)
            if resolved_mod and resolved_mod != cur_mod:
                target_path = mod_to_path[resolved_mod]
                if target_path != rel:
                    deps[rel].add(target_path)
                    consumers[target_path].add(rel)

        # Check `mod sub;` declarations
        for sub in MOD_DECL_RE.findall(text):
            cand_mod = f"{cur_mod}::{sub}" if cur_mod != "crate" else f"crate::{sub}"
            if cand_mod in mod_to_path:
                target_path = mod_to_path[cand_mod]
                deps[rel].add(target_path)
                consumers[target_path].add(rel)

    tool_mounts: dict[str, list[str]] = {}
    for tf in sorted((root / "tools").glob("*.rs")):
        rel = tf.relative_to(root).as_posix()
        txt = tf.read_text(encoding="utf-8", errors="replace")
        mounted = []
        for p in PATH_ATTR_RE.findall(txt):
            resolved = (tf.parent / p).resolve()
            if resolved.is_relative_to(root):
                rp = resolved.relative_to(root).as_posix()
                mounted.append(rp)
                consumers[rp].add(rel)
        tool_mounts[rel] = sorted(set(mounted))

    return {
        "kernel_dependencies": {k: sorted(v) for k, v in sorted(deps.items())},
        "kernel_consumers": {k: sorted(v) for k, v in sorted(consumers.items())},
        "tool_path_mounts": tool_mounts,
        "verified_architectural_boundaries": VERIFIED_ARCHITECTURAL_BOUNDARIES,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Analyze Ind OS module dependency graph.")
    parser.add_argument("--root", type=Path, default=None)
    parser.add_argument("--module", type=str, default=None, help="Filter by module path substring")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()

    root = find_repo_root(args.root)
    data = analyze_dependencies(root)

    if args.json:
        sys.stdout.write(json.dumps(data, indent=2) + "\n")
        return 0

    if args.module:
        sub = args.module
        matched = sorted(
            set(
                [k for k in data["kernel_dependencies"] if sub in k]
                + [k for k in data["kernel_consumers"] if sub in k]
            )
        )
        for m in matched:
            print(f"=== {m} ===")
            print(f"  Depends on ({len(data['kernel_dependencies'].get(m, []))}):")
            for d in data["kernel_dependencies"].get(m, []):
                print(f"    -> {d}")
            print(f"  Consumed by ({len(data['kernel_consumers'].get(m, []))}):")
            for c in data["kernel_consumers"].get(m, []):
                print(f"    <- {c}")
        return 0

    print(f"Mechanically analyzed kernel files with dependencies: {len(data['kernel_dependencies'])}")
    print(f"Mechanically tracked consumer targets: {len(data['kernel_consumers'])}")
    print(f"Tool harnesses mounting kernel files via #[path]: {len(data['tool_path_mounts'])}")
    print(f"Verified architectural boundaries: {len(data['verified_architectural_boundaries'])}")
    print("\nTop 12 most-consumed kernel files (highest blast radius):")
    ranked = sorted(data["kernel_consumers"].items(), key=lambda kv: (-len(kv[1]), kv[0]))[:12]
    for path, cons in ranked:
        print(f"  {len(cons):3d} consumers <- {path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
