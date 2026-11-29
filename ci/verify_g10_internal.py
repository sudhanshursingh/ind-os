#!/usr/bin/env python3
"""
SP-116..118 Internal Verification Gate (Gate G10 Preparation)

Verifies ONLY the internal bounded/exhaustive software model suites:
  - SP-116: CapRights 4-bit lattice (256 pairs / 4096 triples) + depth-6 revocation + anti-ABA
  - SP-117: Kernel 13-lock Spinlock DAG acyclicity + static source nesting audit
  - SP-118: AuditLog 128-entry SHA-256 chain + 4-slot emergency reserve + tamper/seal

Honest Gate Status:
  Gate G10 remains NOT STARTED / BLOCKED until external hardware, SoC-level verification,
  third-party red-team/lab audits, and formal theorem prover deliverables (SP-119..126) complete.
"""

import json
import os
import re
import subprocess
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
os.chdir(ROOT)

LOCK_RANK = {
    "SCHEDULER": 0,
    "CURRENT_PROCESS": 1,
    "PROCESS_MANAGER": 2,
    "ENDPOINT_REGISTRY": 3,
    "NAMESPACE_REGISTRY": 4,
    "OBJECT_TABLE": 5,
    "CONSENT_BROKER": 6,
    "POLICY_ENGINE": 7,
    "AUDIT_LOG": 8,
    "SLAB_ALLOCATOR": 9,
    "HARDWARE_INVENTORY": 10,
    "FRAME_ALLOCATOR": 11,
    "UX_INPUT_QUEUE": 12,
    "WALL_CLOCK": 13,
}

# Declared nested edges `(outer, inner)` encoded in kernel/src/formal_models.rs
DECLARED_EDGES = {
    ("SCHEDULER", "PROCESS_MANAGER"),
    ("SCHEDULER", "ENDPOINT_REGISTRY"),
    ("SCHEDULER", "NAMESPACE_REGISTRY"),
    ("NAMESPACE_REGISTRY", "OBJECT_TABLE"),
    ("CONSENT_BROKER", "POLICY_ENGINE"),
    ("POLICY_ENGINE", "AUDIT_LOG"),
    ("CONSENT_BROKER", "AUDIT_LOG"),
    ("SLAB_ALLOCATOR", "FRAME_ALLOCATOR"),
    ("HARDWARE_INVENTORY", "FRAME_ALLOCATOR"),
}


def run(cmd, timeout=180):
    p = subprocess.run(cmd, shell=isinstance(cmd, str), capture_output=True, text=True, timeout=timeout)
    return p.returncode, p.stdout + p.stderr


def audit_kernel_lock_nesting():
    """
    Scans Rust kernel sources for active named-guard Spinlock co-holds within lexical scopes:
    e.g. `let [mut] g = LOCK_NAME.lock[_irqsave]()` held across another `OTHER_LOCK.lock[_irqsave]()`.
    Sequential lock-drop (`{ let g = A.lock(); }; B.lock()`) or `drop(g)` releases the guard first.
    Verifies every genuinely co-held `(outer, inner)` pair has rank(outer) < rank(inner) and is
    covered by `DECLARED_EDGES` (zero unmodeled inversions).
    """
    scan_dirs = [
        "kernel/src/syscall",
        "kernel/src/task",
        "kernel/src/consent",
        "kernel/src/capability",
        "kernel/src/audit",
        "kernel/src/ipc",
        "kernel/src/mm",
    ]
    lock_names_re = "|".join(re.escape(k) for k in LOCK_RANK.keys())
    bind_pat = re.compile(rf"\blet\s+(?:mut\s+)?([a-zA-Z0-9_]+)\s*=\s*(?:[a-zA-Z0-9_:]+::)?({lock_names_re})\.lock(?:_irqsave)?\(\)\s*;")
    drop_pat = re.compile(r"\bdrop\s*\(\s*([a-zA-Z0-9_]+)\s*\)")
    anon_pat = re.compile(rf"(?:[a-zA-Z0-9_:]+::)?({lock_names_re})\.lock(?:_irqsave)?\(")

    observed_coheld = set()
    inversions = []
    unmodeled = []

    for rel_dir in scan_dirs:
        full_dir = os.path.join(ROOT, rel_dir)
        for dirpath, _, filenames in os.walk(full_dir):
            for fn in sorted(filenames):
                if not fn.endswith(".rs"):
                    continue
                fpath = os.path.join(dirpath, fn)
                with open(fpath, "r", encoding="utf-8") as f:
                    lines = f.readlines()

                depth = 0
                # List of (var_name, lock_name, brace_depth)
                active_guards = []
                for lineno, raw in enumerate(lines, 1):
                    line = raw.split("//")[0]
                    # Check drops before new acquisitions on this line
                    for dm in drop_pat.finditer(line):
                        v = dm.group(1)
                        active_guards = [g for g in active_guards if g[0] != v]

                    # Any lock acquisition while named guards remain active in outer/same scope
                    m_bind = bind_pat.search(line)
                    acquired_on_line = []
                    if m_bind:
                        acquired_on_line.append((m_bind.group(1), m_bind.group(2)))
                    else:
                        for am in anon_pat.finditer(line):
                            acquired_on_line.append((None, am.group(1)))

                    for var_name, inner_lock in acquired_on_line:
                        for _, outer_lock, _ in active_guards:
                            if outer_lock == inner_lock:
                                inversions.append((fpath, lineno, outer_lock, inner_lock, "self-reentrancy"))
                                continue
                            pair = (outer_lock, inner_lock)
                            observed_coheld.add(pair)
                            if LOCK_RANK[outer_lock] >= LOCK_RANK[inner_lock]:
                                inversions.append((fpath, lineno, outer_lock, inner_lock, "rank-inversion"))
                            elif pair not in DECLARED_EDGES:
                                unmodeled.append((fpath, lineno, outer_lock, inner_lock))

                        if var_name is not None:
                            active_guards.append((var_name, inner_lock, depth))

                    # Update lexical brace depth; pop guards created inside a closed block
                    depth += line.count("{") - line.count("}")
                    if depth < 0:
                        depth = 0
                    active_guards = [g for g in active_guards if g[2] <= depth]

    return sorted(observed_coheld), inversions, unmodeled


def main():
    checks = []

    def record(name, ok, detail=""):
        checks.append((name, ok, detail))
        tag = "[PASS]" if ok else "[FAIL]"
        print(f"  {tag} {name}" + (f" ({detail})" if detail else ""))
        return ok

    print("=" * 68)
    print("Ind OS Gate G10 Internal Model Verification (SP-116..118)")
    print("Scope: Bounded/Exhaustive Internal Models ONLY (NOT Formal Proof / G10)")
    print("=" * 68)

    print("\n[1] Static Safety & Lock-Hierarchy Audit (SP-117)")
    fm_path = os.path.join(ROOT, "kernel/src/formal_models.rs")
    with open(fm_path, "r", encoding="utf-8") as f:
        fm_src = f.read()
    has_forbid = "#![forbid(unsafe_code)]" in fm_src
    unsafe_hits = len(re.findall(r"\bunsafe\b", "\n".join(
        ln for ln in fm_src.splitlines() if "unsafe_code" not in ln and not ln.strip().startswith("//")
    )))
    record("formal_models.rs enforces #![forbid(unsafe_code)] (0 unsafe)", has_forbid and unsafe_hits == 0, f"hits={unsafe_hits}")

    coheld, inversions, unmodeled = audit_kernel_lock_nesting()
    record("Static scan found zero lock rank inversions / self-reentrancy", len(inversions) == 0, f"inversions={inversions}")
    record("All statically co-held kernel lock pairs modeled in DAG", len(unmodeled) == 0, f"unmodeled={unmodeled}; observed={len(coheld)}")

    print("\n[2] Host Model Suite (tools/verify_g10_models.rs)")
    bin_path = "target/verify_g10_models_host"
    rc_c, out_c = run(f"rustc --edition 2021 --test tools/verify_g10_models.rs -O -o {bin_path}")
    record("Compile tools/verify_g10_models.rs", rc_c == 0, f"exit={rc_c}")
    if rc_c == 0:
        rc_r, out_r = run(f"./{bin_path}")
        try:
            os.remove(bin_path)
        except OSError:
            pass
        m = re.search(r"test result: ok\. (\d+) passed; 0 failed", out_r)
        record("Host model tests passed", rc_r == 0 and m is not None, f"passed={m.group(1) if m else '0'}")
    else:
        print(out_c)
        record("Host model tests passed", False, "compile failed")

    print("\n[3] Live Docker QEMU Boot Verification (Stage 156)")
    rc_b, out_b = run("make kernel", timeout=240)
    record("make kernel clean build", rc_b == 0, f"exit={rc_b}")

    os.makedirs("evidence/G10", exist_ok=True)
    qemu_log = "evidence/G10/qemu_g10_internal.log"
    qemu_meta = "evidence/G10/qemu_g10_internal.meta.json"
    rc_q, out_q = run(
        f"./tools/run_qemu.sh --kernel kernel/target/aarch64-unknown-none/debug/indk --timeout 10 --log {qemu_log} --meta {qemu_meta}",
        timeout=120,
    )
    record("Live Docker QEMU boot exited 0", rc_q == 0, f"exit={rc_q}")

    log_txt = ""
    if os.path.exists(qemu_log):
        with open(qemu_log, "r", encoding="utf-8", errors="replace") as f:
            log_txt = f.read()

    record("[SP-116] CapRights lattice & depth-6 revocation verified in QEMU", "[SP-116]" in log_txt and "anti-ABA=true" in log_txt)
    record("[SP-117] Spinlock DAG acyclicity verified in QEMU", "[SP-117]" in log_txt and "visited=14" in log_txt and "cyclic_inversions_caught=10" in log_txt)
    record("[SP-118] AuditLog 128-entry SHA-256 chain & reserve verified in QEMU", "[SP-118]" in log_txt and "chain=128/128" in log_txt and "seal=true" in log_txt)
    record("[STAGE:156_G10_INTERNAL_MODELS_PASS] marker present", "STAGE:156_G10_INTERNAL_MODELS_PASS" in log_txt)

    all_ok = all(ok for _, ok, _ in checks)
    manifest = {
        "gate": "G10",
        "gate_g10_status": "NOT_STARTED_BLOCKED_ON_EXTERNAL_HW_AND_LAB_AUDIT",
        "internal_prep_status": "PASS" if all_ok else "FAIL",
        "verification_class": "BOUNDED_EXHAUSTIVE_INTERNAL_MODELS_ONLY",
        "formal_theorem_prover_used": False,
        "checks_passed": sum(1 for _, ok, _ in checks if ok),
        "checks_total": len(checks),
        "sp_116_118_scope": {
            "SP-116": "Exhaustive 256-pair / 4096-triple CapRights lattice + bounded depth-6 CapTable cascading revocation + anti-ABA",
            "SP-117": "13-node Spinlock DAG topological acyclicity + 9 adversarial cyclic-inversion rejections + static source scan",
            "SP-118": "128-entry AuditLog SHA-256 hash chain + 4-slot emergency reserve boundary + pointwise tamper + checkpoint seal",
        },
        "observed_coheld_kernel_lock_pairs": [f"{a} -> {b}" for a, b in coheld],
        "open_external_prereqs": ["SP-119", "SP-120", "SP-121", "SP-122", "SP-123", "SP-124", "SP-125", "SP-126"],
    }
    with open("evidence/G10/manifest_internal.json", "w", encoding="utf-8") as mf:
        json.dump(manifest, mf, indent=2)

    print("\n" + "=" * 68)
    print(f"G10 Internal Model Checks: {manifest['checks_passed']}/{manifest['checks_total']} PASS")
    print(f"GATE G10 FORMAL STATUS: {manifest['gate_g10_status']}")
    print("=" * 68)
    sys.exit(0 if all_ok else 1)


if __name__ == "__main__":
    main()
