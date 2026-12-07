#!/usr/bin/env python3
"""
Ind OS Documentation Link & Reference Validator (Programme EAO-02, Phase 3C).

Validates Markdown links across authoritative documentation (and optionally all
docs under `docs/`):
- Broken relative paths and `file:///Users/dhan/IndOS/...` absolute repo paths
- Out-of-range `#L123` / `#L123-L145` line anchors
- References to removed paths (e.g. `kernel/src/userspace/<old>`, `tools/qemu-run.sh`)
- References to ephemeral `target/` artifacts inside active engineering docs
"""

from __future__ import annotations

import argparse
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

LINK_RE = re.compile(r"\[[^\]]+\]\(([^)]+)\)")
LINE_FRAG_RE = re.compile(r"^L(\d+)(?:-L(\d+))?$")
KNOWN_REMOVED_PATHS = (
    "tools/qemu-run.sh",
    "kernel/src/userspace/store.rs",
    "kernel/src/userspace/init.rs",
    "kernel/src/userspace/devmgr.rs",
    "kernel/src/userspace/logd.rs",
    "docs/architecture/hardware-compatibility-matrix-v1.md",
)


def find_repo_root(start: Path | None = None) -> Path:
    cur = (start or Path(__file__).resolve()).parent
    while cur != cur.parent:
        if (cur / ".git").exists() and (cur / "Cargo.toml").exists():
            return cur
        cur = cur.parent
    return Path("/Users/dhan/IndOS")


def collect_doc_paths(root: Path, include_all_docs: bool) -> list[Path]:
    files: list[Path] = []
    for p in sorted(root.glob("*.md")):
        files.append(p)
    if include_all_docs:
        for base in ("docs", "userspace", "kernel", "tools"):
            base_dir = root / base
            if not base_dir.exists():
                continue
            for dp, dns, fns in os.walk(base_dir):
                dns[:] = [d for d in dns if d not in SKIP_DIRS]
                for fn in sorted(fns):
                    if fn.endswith(".md"):
                        files.append(Path(dp) / fn)
    else:
        eng_dir = root / "docs" / "engineering"
        if eng_dir.exists():
            for dp, dns, fns in os.walk(eng_dir):
                dns[:] = sorted(d for d in dns if d not in SKIP_DIRS)
                for fn in sorted(fns):
                    if fn.endswith(".md"):
                        files.append(Path(dp) / fn)
    return sorted(set(files))


def validate_files(root: Path, files: list[Path], check_line_ranges: bool = True) -> dict[str, Any]:
    broken_links: list[dict[str, Any]] = []
    stale_line_refs: list[dict[str, Any]] = []
    ephemeral_target_links: list[dict[str, Any]] = []
    removed_path_mentions: list[dict[str, Any]] = []
    line_count_cache: dict[Path, int] = {}

    for doc in files:
        rel_doc = doc.relative_to(root).as_posix()
        text = doc.read_text(encoding="utf-8", errors="replace")
        in_fence = False
        for line_no, line in enumerate(text.splitlines(), 1):
            stripped = line.strip()
            if stripped.startswith("```") or stripped.startswith("````"):
                in_fence = not in_fence
                continue
            if in_fence:
                continue

            for m in LINK_RE.finditer(line):
                raw_target = m.group(1).strip()
                if not raw_target or raw_target.startswith(("http://", "https://", "mailto:", "#")):
                    continue
                if "#" in raw_target:
                    path_part, frag = raw_target.split("#", 1)
                else:
                    path_part, frag = raw_target, ""

                if path_part.startswith("file:///Users/dhan/IndOS/"):
                    resolved = root / path_part[len("file:///Users/dhan/IndOS/") :]
                elif path_part.startswith("file://"):
                    resolved = Path(path_part[7:])
                else:
                    resolved = (doc.parent / path_part).resolve()

                if not resolved.exists():
                    broken_links.append(
                        {"doc": rel_doc, "line": line_no, "target": raw_target}
                    )
                    continue

                if resolved.is_relative_to(root):
                    rel_resolved = resolved.relative_to(root).as_posix()
                    if rel_resolved.startswith("target/") and rel_doc.startswith("docs/engineering/"):
                        ephemeral_target_links.append(
                            {"doc": rel_doc, "line": line_no, "target": raw_target}
                        )

                is_frozen_historical_sp = (
                    rel_doc.startswith("docs/engineering/SP-")
                )
                if check_line_ranges and frag and resolved.is_file() and not is_frozen_historical_sp:
                    lm = LINE_FRAG_RE.match(frag)
                    if lm:
                        end_line = int(lm.group(2) or lm.group(1))
                        if resolved not in line_count_cache:
                            try:
                                line_count_cache[resolved] = len(
                                    resolved.read_text(encoding="utf-8", errors="replace").splitlines()
                                )
                            except OSError:
                                line_count_cache[resolved] = 0
                        actual = line_count_cache[resolved]
                        if end_line > actual:
                            stale_line_refs.append(
                                {
                                    "doc": rel_doc,
                                    "line": line_no,
                                    "target": raw_target,
                                    "referenced_end": end_line,
                                    "actual_lines": actual,
                                }
                            )

            # Skip Bible §27/archive historical notes when flagging removed paths
            if rel_doc not in {
                "Ind_OS_Development_Bible_v1.0.0.0.md",
                "docs/engineering/DOCUMENT_ARCHIVE_INDEX.md",
                "docs/engineering/bible/BIBLE_RECONCILIATION.md",
                "docs/audits/IMPROVEMENT_AND_DEBT_REGISTER.md",
            }:
                for removed in KNOWN_REMOVED_PATHS:
                    if removed in line:
                        removed_path_mentions.append(
                            {"doc": rel_doc, "line": line_no, "removed_path": removed}
                        )

    return {
        "files_checked": len(files),
        "broken_links": broken_links,
        "stale_line_refs": stale_line_refs,
        "ephemeral_target_links": ephemeral_target_links,
        "removed_path_mentions": removed_path_mentions,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Validate Ind OS Markdown links and source references.")
    parser.add_argument("--root", type=Path, default=None)
    parser.add_argument("--all", action="store_true", help="Check all docs under docs/, userspace/, kernel/, tools/")
    parser.add_argument("--no-line-check", action="store_true")
    parser.add_argument("--strict-lines", action="store_true", help="Treat stale line anchors as non-zero exit failure")
    args = parser.parse_args()

    root = find_repo_root(args.root)
    files = collect_doc_paths(root, include_all_docs=args.all)
    report = validate_files(root, files, check_line_ranges=not args.no_line_check)

    print(f"Files checked: {report['files_checked']}")
    print(f"Broken links: {len(report['broken_links'])}")
    for b in report["broken_links"]:
        print(f"  [BROKEN] {b['doc']}:{b['line']} -> {b['target']}")

    print(f"Stale line anchors: {len(report['stale_line_refs'])}")
    for s in report["stale_line_refs"]:
        print(
            f"  [STALE_LINE] {s['doc']}:{s['line']} -> {s['target']} (end={s['referenced_end']} > actual={s['actual_lines']})"
        )

    print(f"Ephemeral target/ links in active docs: {len(report['ephemeral_target_links'])}")
    for e in report["ephemeral_target_links"]:
        print(f"  [EPHEMERAL] {e['doc']}:{e['line']} -> {e['target']}")

    print(f"Stale removed-path mentions: {len(report['removed_path_mentions'])}")
    for r in report["removed_path_mentions"]:
        print(f"  [REMOVED_REF] {r['doc']}:{r['line']} -> {r['removed_path']}")

    failed = bool(report["broken_links"]) or (args.strict_lines and bool(report["stale_line_refs"]))
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
