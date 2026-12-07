#!/usr/bin/env python3
"""
Ind OS CI Performance Budget & Zero-Heap Render Fast-Path Gate (SP-67).
Standards: Bible §8.14.3 (SP-67), §16.3-16.4, REQ-PERF-101..105, INV-COMP-002.
"""

import os
import re
import subprocess
import sys

RENDER_FAST_PATH_FILES = [
    "userspace/ux/src/compositor.rs",
    "userspace/ux/src/perf_budget.rs",
    "userspace/ux/src/boot_animation.rs",
    "kernel/src/ui/mod.rs",
    "kernel/src/ui/tokens.rs",
    "kernel/src/ui/font.rs",
    "kernel/src/ui/font_data.rs",
    "kernel/src/ui/logo_data.rs",
    "kernel/src/ui/logo.rs",
    "kernel/src/ui/boot_animation.rs",
    "kernel/src/ui/notifications.rs",
    "kernel/src/ui/settings_store.rs",
    "kernel/src/ui/app_runtime.rs",
    "kernel/src/ui/a11y.rs",
    "kernel/src/ui/components.rs",
    "kernel/src/ui/shell.rs",
    "kernel/src/ui/shell/types.rs",
    "kernel/src/ui/shell/state.rs",
    "kernel/src/ui/shell/widgets.rs",
    "kernel/src/ui/shell/layout.rs",
    "kernel/src/ui/shell/actions.rs",
    "kernel/src/ui/shell/actions_guards.rs",
    "kernel/src/ui/shell/actions_system.rs",
    "kernel/src/ui/shell/actions_connectivity.rs",
    "kernel/src/ui/shell/actions_apps.rs",
    "kernel/src/ui/shell/actions_comms.rs",
    "kernel/src/ui/shell/actions_media.rs",
    "kernel/src/ui/shell/input.rs",
    "kernel/src/ui/shell/render_home.rs",
    "kernel/src/ui/shell/render_settings.rs",
    "kernel/src/ui/shell/render_system.rs",
    "kernel/src/ui/shell/render_diagnostics.rs",
    "kernel/src/ui/shell/render_apps.rs",
    "kernel/src/ui/shell/render_calendar_contacts.rs",
    "kernel/src/ui/shell/render_apps_media.rs",
    "kernel/src/ui/shell/render_home_living.rs",
    "kernel/src/ui/shell/render_companion.rs",
    "kernel/src/ui/shell/layout_core.rs",
    "kernel/src/ui/shell/layout_settings.rs",
    "kernel/src/ui/shell/layout_system.rs",
    "kernel/src/ui/shell/layout_apps.rs",
    "kernel/src/ui/shell/layout_comms.rs",
    "kernel/src/ui/shell/layout_apps_media.rs",
    "kernel/src/ui/motion.rs",
    "kernel/src/ui/surfaces.rs",
    "kernel/src/ui/companion.rs",
]

FORBIDDEN_ALLOC_PATTERNS = [
    (re.compile(r"\bextern\s+crate\s+alloc\b"), "extern crate alloc"),
    (re.compile(r"\balloc::"), "alloc crate usage"),
    (re.compile(r"\bVec::<|\bVec::new\b|\bBox::new\b|\bString::from\b|\bString::new\b"), "heap collection"),
    (re.compile(r"\bunsafe\b"), "unsafe block in UX perf/render module (Rule N-04)"),
]


def verify_static_fast_path():
    print("==================================================")
    print(" Ind OS SP-67 Zero-Heap Render & Budget CI Gate   ")
    print(" Target: INV-COMP-002, REQ-PERF-101..105          ")
    print("==================================================")

    for path in RENDER_FAST_PATH_FILES:
        if not os.path.isfile(path):
            print(f"FAIL: Missing required module {path}")
            return False
        with open(path, "r", encoding="utf-8") as fh:
            for idx, line in enumerate(fh, start=1):
                stripped = line.strip()
                if stripped.startswith("//") or stripped.startswith("/*") or stripped.startswith("*"):
                    continue
                for pattern, reason in FORBIDDEN_ALLOC_PATTERNS:
                    if pattern.search(stripped):
                        print(f"FAIL: {path}:{idx}: forbidden {reason} -> {stripped}")
                        return False
    print("[OK] Static INV-COMP-002 / Rule N-04 scan passed (zero heap/alloc/unsafe in compositor & perf_budget).")
    return True


def run_cmd(cmd, label):
    print(f"[RUN] {label}: {' '.join(cmd)}")
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.stdout:
        print(proc.stdout.strip())
    if proc.returncode != 0:
        if proc.stderr:
            print(proc.stderr.strip(), file=sys.stderr)
        print(f"FAIL: {label} exited with code {proc.returncode}")
        return False
    print(f"[OK] {label} passed.")
    return True


def main():
    if not verify_static_fast_path():
        sys.exit(1)

    if not run_cmd(
        ["cargo", "test", "--lib", "--manifest-path", "userspace/ux/Cargo.toml", "perf_budget::tests"],
        "SP-67 Performance Budget Unit Tests",
    ):
        sys.exit(1)

    if not run_cmd(
        ["cargo", "check", "--target", "aarch64-unknown-none", "--manifest-path", "userspace/ux/Cargo.toml"],
        "SP-67 aarch64-unknown-none Check",
    ):
        sys.exit(1)

    print("PASS: All SP-67 CI performance & zero-heap checks verified.")


if __name__ == "__main__":
    main()
