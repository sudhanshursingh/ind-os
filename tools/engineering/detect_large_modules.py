#!/usr/bin/env python3
"""
Ind OS Large Module & Refactoring Candidate Detector (Programme EAO-02, Phase 3B).

Applies Programme EAO-02 investigation thresholds (not blind hard limits):
- >= 500 lines:   INSPECT_COHESION
- >= 1,000 lines: REVIEW_DECOMPOSITION
- >= 2,500 lines: PRIORITIZE_ARCHITECTURAL_REVIEW
- >= 5,000 lines: EXPLICIT_DECISION_REQUIRED
- >= 10,000 lines: HIGH_PRIORITY_DECOMPOSITION

Explicitly classifies cohesive data tables and test fixtures separately so they
are not arbitrarily split.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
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

COHESIVE_DATA_FILES = {
    "kernel/src/ui/logo_data.rs",
    "kernel/src/ui/font_data.rs",
}

TEST_FIXTURE_FILES = {
    "tools/emulator_ui_test.rs",
    "tools/quarantine/test_firmware.rs",
}

PUB_FN_RE = re.compile(
    r"^\s*pub(?:\(super\)|\(crate\))?\s+(?:const\s+|async\s+|unsafe\s+|extern\s+\"C\"\s+)?fn\s+",
    re.M,
)
TEST_ATTR_RE = re.compile(r"#\[test\]")
UNSAFE_TOK_RE = re.compile(r"\bunsafe\b")


def find_repo_root(start: Path | None = None) -> Path:
    cur = (start or Path(__file__).resolve()).parent
    while cur != cur.parent:
        if (cur / ".git").exists() and (cur / "Cargo.toml").exists():
            return cur
        cur = cur.parent
    return Path("/Users/dhan/IndOS")


def classify_threshold(lines: int) -> str | None:
    if lines >= 10_000:
        return "HIGH_PRIORITY_DECOMPOSITION"
    if lines >= 5_000:
        return "EXPLICIT_DECISION_REQUIRED"
    if lines >= 2_500:
        return "PRIORITIZE_ARCHITECTURAL_REVIEW"
    if lines >= 1_000:
        return "REVIEW_DECOMPOSITION"
    if lines >= 500:
        return "INSPECT_COHESION"
    return None


def analyze(root: Path, min_lines: int = 500) -> list[dict[str, Any]]:
    results: list[dict[str, Any]] = []
    for base in ("kernel/src", "userspace", "tools"):
        base_dir = root / base
        if not base_dir.exists():
            continue
        for dp, dns, fns in os.walk(base_dir):
            dns[:] = [d for d in dns if d not in SKIP_DIRS]
            for fn in fns:
                if not fn.endswith(".rs"):
                    continue
                fp = Path(dp) / fn
                rel = fp.relative_to(root).as_posix()
                text = fp.read_text(encoding="utf-8", errors="replace")
                lines = len(text.splitlines())
                if lines < min_lines:
                    continue
                tier = classify_threshold(lines) or "BELOW_500"
                unsafe_cnt = sum(
                    1
                    for line in text.splitlines()
                    if not line.strip().startswith(("//", "/*", "*"))
                    and UNSAFE_TOK_RE.search(line)
                )
                if rel in COHESIVE_DATA_FILES:
                    category = "COHESIVE_GENERATED_DATA"
                elif rel in TEST_FIXTURE_FILES:
                    category = "TEST_FIXTURE_OR_HARNESS"
                else:
                    category = "SOURCE_MODULE"
                results.append(
                    {
                        "path": rel,
                        "lines": lines,
                        "tier": tier,
                        "category": category,
                        "pub_fns": len(PUB_FN_RE.findall(text)),
                        "tests": len(TEST_ATTR_RE.findall(text)),
                        "unsafe_lines": unsafe_cnt,
                    }
                )
    results.sort(key=lambda r: (-r["lines"], r["path"]))
    return results


def main() -> int:
    parser = argparse.ArgumentParser(description="Detect large Rust modules and refactoring candidates.")
    parser.add_argument("--root", type=Path, default=None)
    parser.add_argument("--min-lines", type=int, default=500)
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--markdown", action="store_true")
    args = parser.parse_args()

    root = find_repo_root(args.root)
    items = analyze(root, min_lines=args.min_lines)

    if args.json:
        sys.stdout.write(json.dumps(items, indent=2) + "\n")
        return 0

    if args.markdown:
        print("| Lines | Tier | Category | `pub fn` | `#[test]` | `unsafe` | File |")
        print("|---|---|---|---|---|---|---|")
        for it in items:
            print(
                f"| `{it['lines']}` | `{it['tier']}` | `{it['category']}` | `{it['pub_fns']}` | `{it['tests']}` | `{it['unsafe_lines']}` | `{it['path']}` |"
            )
        return 0

    print(f"Large modules (>= {args.min_lines} lines): {len(items)}")
    for it in items:
        print(
            f"{it['lines']:6d} L | {it['tier']:30s} | {it['category']:23s} | pub_fn={it['pub_fns']:3d} | tests={it['tests']:2d} | {it['path']}"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
