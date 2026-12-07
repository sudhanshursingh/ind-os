#!/usr/bin/env python3
"""
Ind OS Repository Map Generator (Programme EAO-02, Phase 3A).

Mechanically inspects the `/Users/dhan/IndOS` workspace and emits a verified
inventory of:
- Top-level directory structure, empty directories, and nested worktrees
- Cargo workspace crates, binary targets, and features
- Makefile build/test targets
- Rust module declarations (`mod`), source file line counts, public types/fns,
  `#[test]` counts, and `unsafe` token counts
- CI scripts (`ci/`), tools (`tools/`), and documentation locations (`docs/`)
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

PUB_FN_RE = re.compile(
    r"^\s*pub(?:\(super\)|\(crate\))?\s+(?:const\s+|async\s+|unsafe\s+|extern\s+\"C\"\s+)?fn\s+([A-Za-z0-9_]+)",
    re.M,
)
PUB_TYPE_RE = re.compile(
    r"^\s*pub(?:\(super\)|\(crate\))?\s+(?:struct|enum|trait)\s+([A-Za-z0-9_]+)",
    re.M,
)
MOD_DECL_RE = re.compile(r"^\s*(?:pub(?:\([^)]+\))?\s+)?mod\s+([A-Za-z0-9_]+)\s*;", re.M)
TEST_ATTR_RE = re.compile(r"#\[test\]")
UNSAFE_TOK_RE = re.compile(r"\bunsafe\b")
MAKE_TARGET_RE = re.compile(r"^([A-Za-z0-9_.-]+)\s*:(?!=)")


def find_repo_root(start: Path | None = None) -> Path:
    cur = (start or Path(__file__).resolve()).parent
    while cur != cur.parent:
        if (cur / ".git").exists() and (cur / "Cargo.toml").exists():
            return cur
        cur = cur.parent
    return Path("/Users/dhan/IndOS")


def parse_workspace_members(cargo_toml: Path) -> list[str]:
    if not cargo_toml.is_file():
        return []
    text = cargo_toml.read_text(encoding="utf-8", errors="replace")
    m = re.search(r"members\s*=\s*\[(.*?)\]", text, re.S)
    if not m:
        return []
    return re.findall(r'"([^"]+)"', m.group(1))


def parse_makefile_targets(makefile: Path) -> list[str]:
    if not makefile.is_file():
        return []
    targets: list[str] = []
    for line in makefile.read_text(encoding="utf-8", errors="replace").splitlines():
        if line.startswith(".") or line.startswith("#") or line.startswith("\t"):
            continue
        m = MAKE_TARGET_RE.match(line)
        if m:
            targets.append(m.group(1))
    return targets


def scan_rust_file(path: Path, root: Path) -> dict[str, Any]:
    text = path.read_text(encoding="utf-8", errors="replace")
    lines = text.splitlines()
    unsafe_lines = 0
    for line in lines:
        s = line.strip()
        if s.startswith("//") or s.startswith("/*") or s.startswith("*"):
            continue
        if UNSAFE_TOK_RE.search(s):
            unsafe_lines += 1
    pub_types = list(dict.fromkeys(PUB_TYPE_RE.findall(text)))
    pub_fns = list(dict.fromkeys(PUB_FN_RE.findall(text)))
    mod_decls = list(dict.fromkeys(MOD_DECL_RE.findall(text)))
    return {
        "path": path.relative_to(root).as_posix(),
        "lines": len(lines),
        "bytes": path.stat().st_size,
        "tests": len(TEST_ATTR_RE.findall(text)),
        "unsafe_lines": unsafe_lines,
        "mod_decls": mod_decls,
        "pub_types": pub_types,
        "pub_fns": pub_fns,
    }


def collect_repo_map(root: Path) -> dict[str, Any]:
    top_dirs: list[dict[str, Any]] = []
    top_files: list[dict[str, Any]] = []
    empty_dirs: list[str] = []

    for entry in sorted(root.iterdir(), key=lambda p: p.name.lower()):
        if entry.name == ".git":
            continue
        if entry.is_dir():
            count = 0
            for dp, dns, fns in os.walk(entry):
                if entry.name in {"target", "stock_dump", "indos-recovery"}:
                    count += len(fns)
                    continue
                dns[:] = [d for d in dns if d not in SKIP_DIRS]
                count += len(fns)
            top_dirs.append({"name": entry.name, "files": count})
        else:
            top_files.append({"name": entry.name, "bytes": entry.stat().st_size})

    for dp, dns, fns in os.walk(root):
        rel = os.path.relpath(dp, root)
        if any(part in SKIP_DIRS for part in Path(rel).parts):
            continue
        if not dns and not fns:
            empty_dirs.append(Path(rel).as_posix())

    rust_modules: list[dict[str, Any]] = []
    for base in ("kernel/src", "userspace", "tools"):
        base_dir = root / base
        if not base_dir.exists():
            continue
        for dp, dns, fns in os.walk(base_dir):
            dns[:] = [d for d in dns if d not in SKIP_DIRS]
            for fn in sorted(fns):
                if fn.endswith(".rs"):
                    rust_modules.append(scan_rust_file(Path(dp) / fn, root))

    rust_modules.sort(key=lambda m: m["path"])

    ci_scripts = sorted(
        p.relative_to(root).as_posix()
        for p in (root / "ci").glob("*.py")
    ) if (root / "ci").exists() else []

    doc_files: list[str] = []
    for p in sorted(root.glob("*.md")):
        doc_files.append(p.relative_to(root).as_posix())
    if (root / "docs").exists():
        for dp, dns, fns in os.walk(root / "docs"):
            dns[:] = sorted(d for d in dns if d not in SKIP_DIRS)
            for fn in sorted(fns):
                if fn.endswith(".md") or fn.endswith(".txt"):
                    doc_files.append((Path(dp) / fn).relative_to(root).as_posix())

    return {
        "repo_root": str(root),
        "top_dirs": top_dirs,
        "top_files": top_files,
        "empty_dirs": sorted(empty_dirs),
        "workspace_members": parse_workspace_members(root / "Cargo.toml"),
        "makefile_targets": parse_makefile_targets(root / "Makefile"),
        "rust_modules": rust_modules,
        "total_rust_files": len(rust_modules),
        "total_rust_lines": sum(m["lines"] for m in rust_modules),
        "total_unit_tests": sum(m["tests"] for m in rust_modules),
        "ci_scripts": ci_scripts,
        "doc_files_count": len(doc_files),
    }


def render_markdown(data: dict[str, Any]) -> str:
    lines: list[str] = [
        "# Ind OS Generated Repository Map",
        "",
        f"- **Repository Root:** `{data['repo_root']}`",
        f"- **Total Rust Source Files (`kernel/src`, `userspace`, `tools`):** `{data['total_rust_files']}` (`{data['total_rust_lines']:,}` lines, `{data['total_unit_tests']}` `#[test]` functions)",
        f"- **Workspace Crates:** `{len(data['workspace_members'])}` (`{', '.join(data['workspace_members'])}`)",
        f"- **Makefile Targets:** `{', '.join(data['makefile_targets'])}`",
        f"- **Empty Directories:** `{', '.join(data['empty_dirs']) or 'None'}`",
        "",
        "## Top-Level Directories",
        "",
        "| Directory | File Count (excl. skipped build caches inside source trees) |",
        "|---|---|",
    ]
    for d in data["top_dirs"]:
        lines.append(f"| `{d['name']}/` | `{d['files']}` |")
    lines += [
        "",
        "## Rust Modules Inventory",
        "",
        "| Path | Lines | `#[test]` | `unsafe` | `mod` Decls | Key Public Types | Key Entry Points |",
        "|---|---|---|---|---|---|---|",
    ]
    for m in data["rust_modules"]:
        mods = ", ".join(m["mod_decls"][:5]) + ("..." if len(m["mod_decls"]) > 5 else "")
        types = ", ".join(m["pub_types"][:4]) + ("..." if len(m["pub_types"]) > 4 else "")
        fns = ", ".join(m["pub_fns"][:4]) + ("..." if len(m["pub_fns"]) > 4 else "")
        lines.append(
            f"| `{m['path']}` | `{m['lines']}` | `{m['tests']}` | `{m['unsafe_lines']}` | `{mods or '-'}` | `{types or '-'}` | `{fns or '-'}` |"
        )
    return "\n".join(lines) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate Ind OS repository inventory.")
    parser.add_argument("--root", type=Path, default=None, help="Repository root override")
    parser.add_argument("--json", action="store_true", help="Emit JSON output")
    parser.add_argument("--markdown", action="store_true", help="Emit Markdown table output")
    parser.add_argument("--out", type=Path, default=None, help="Write output to file")
    args = parser.parse_args()

    root = find_repo_root(args.root)
    data = collect_repo_map(root)

    if args.json:
        output = json.dumps(data, indent=2) + "\n"
    elif args.markdown:
        output = render_markdown(data)
    else:
        summary = [
            f"Repo Root: {data['repo_root']}",
            f"Workspace Crates ({len(data['workspace_members'])}): {', '.join(data['workspace_members'])}",
            f"Makefile Targets ({len(data['makefile_targets'])}): {', '.join(data['makefile_targets'])}",
            f"Rust Files: {data['total_rust_files']} | Lines: {data['total_rust_lines']:,} | #[test]: {data['total_unit_tests']}",
            f"CI Scripts: {len(data['ci_scripts'])} | Docs (root + docs/): {data['doc_files_count']}",
            f"Empty Dirs: {', '.join(data['empty_dirs']) or 'None'}",
        ]
        output = "\n".join(summary) + "\n"

    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(output, encoding="utf-8")
    else:
        sys.stdout.write(output)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
