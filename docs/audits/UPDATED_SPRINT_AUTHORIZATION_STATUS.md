# Updated Sprint Authorization Status
## Post-Acceptance Baseline Closure & Next Authorized Sprint Determination

**Document ID:** `INDOS-AUDIT-AUTH-02`  
**Updated Date:** 2026-11-28  
**Baseline Anchor:** `clean-baseline-2026-11-28` (`eac541e` + doc closure commit)  
**Governing Standards:** [Ind_OS_Development_Bible_v1.0.0.0.md](file:///Users/dhan/IndOS/Ind_OS_Development_Bible_v1.0.0.0.md) (`Rule N-01..N-14`, §8, §19), [UPDATED_SPRINT_STATUS.md](file:///Users/dhan/IndOS/docs/audits/UPDATED_SPRINT_STATUS.md)

---

## 1. Current Baseline Posture (`2026-11-28`)

1. **Accepted Physical Milestones (Frozen / Preserved):**
   - Moto G60 `hanoip` operational touchscreen (`29e34ad` / `indos-touchscreen-operational-2026-11-28`): frozen HAL (`geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`, `tools/convert_fw.rs`, `FW_ILITEK_TDDI_TM_BLOCKED.bin`).
   - `UX-01`..`UX-05` Experience Foundation: `IMPLEMENTED | HOST VERIFIED | HARDWARE VERIFIED (Functional UI) | FOUNDER ACCEPTED` (`f88cc90..c7bea5f`, Founder physical exercise confirmed `2026-11-28`).
2. **Boundary Preserved:** Physical functional acceptance of `UX-01..UX-05` does **not** close `Gate G0`, `Gate G5` EL0 process execution, `Gate G8` (`gate-G8-dec001-review.md`), `AUDIT_LOG`/`CONSENT_BROKER` wiring, `DEF-001` EL0 `uxd` syscalls, `Gate G9` missing hardware drivers (`SP-80..109`), or `Gate G9.5` perf benchmarks.

---

## 2. Exact Next Sprint Authorized by Bible Sequence

### **`SP-01` & `SP-03` Remediation (Phase 0 Foundation & CI Closure): Toolchain QEMU Restoration, `test_corrupt_boot.py` Fail-Loud Fix, and Gate G0 Evidence Verification**

1. **Sprint ID & Official Title:** **`SP-01` / `SP-03` (Phase 0 — Foundation Prerequisite Remediation):** *"Toolchain & Environment (`SP-01`) + Evidence & Test Harness (`SP-03`) → Gate G0 Closure & Downstream QEMU Unblock"*.
2. **Governing Bible References:** Bible §8.6 (`Phase 0: SP-01, SP-03`), §19.2 (`Gate G0`, `Gate G1`, `Gate G8`), `REQ-QA-201`, `REQ-QA-202`, Constitutional Rules `N-02` (*Evidence or it didn't happen*), `N-03` (*No silent assumptions*), `N-07` (*One milestone at a time*), `N-10` (*Tests exist with code*), `N-13` (*Honesty over momentum*).
3. **Why This Is the Next Sprint in the Approved Sequence:**
   - By strict Bible §8.6 / §19.2 ordering, **`Gate G0` precedes all downstream gates (`G1`..`G12`)**. Currently on this workstation: (a) `qemu-system-aarch64` / Docker daemon are absent (`run_qemu.sh` exits `127`), preventing live QEMU execution of `indk` (`make qemu-boot`, `verify_dual_granule_qemu.py`), AND (b) `ci/test_corrupt_boot.py` **violates §8.6 `SP-03` ("fails loudly on any deviation") and `Rule N-02/N-13`** by ignoring `run_qemu.sh`'s exit code `127` and reporting false PASS from stale `2026-11-03` `evidence/G1/corrupt_dtb_test.log`.
   - Advancing directly to **`DEF-001` EL0 `uxd` syscalls** without working QEMU/EL0 CI risks kernel memory-isolation bugs that cannot be automatically tested in CI, and advancing **`Gate G8`** is explicitly blocked by [gate-G8-dec001-review.md](file:///Users/dhan/IndOS/docs/DECISIONS/gate-G8-dec001-review.md) Item #2 (*live QEMU runtime reproduction*).
   - **Accountability for Earlier Incomplete Sprints:**
     - **`SP-01`/`SP-03` (`G0`):** Addressed directly by this sprint.
     - **`SP-32..59` (`G5`–`G7` partial EL0/runtime):** Cannot be completed until live QEMU reproduces EL0 binary execution (`SP-01`/`SP-03`); stays queued behind Foundation CI + Security Spine convergence.
     - **`SP-74..75` (`UFS` RW):** Intentionally write-locked (`INV-UFS-JRN-003`, `Rule N-06`) so RAM boots never risk physical phone partitions; skipped explicitly until Founder authorizes storage layout.
     - **`SP-80+` (PMIC) & `Gate G8` Closure:** Legitimately queued right after `SP-01/03` + UI Security Spine (`AUDIT_LOG`/`CONSENT_BROKER`) + `DEF-001` EL0 plan alignment.
4. **Prerequisites & Current Satisfaction:**
   - `PEN-013` Option C resolved (`2026-11-01`), `DEC-001` recorded: **SATISFIED**.
   - `SP-03` CI / launcher fail-loud remediation (`tools/run_qemu.sh`, `ci/test_corrupt_boot.py`, `ci/cold_boot_matrix.py`, `ci/verify_dual_granule_qemu.py`) + `evidence/G0/` partial evidence pack: **HOST SELF-TEST VERIFIED (`PASS`); LIVE RUNS `BLOCKED` ON QEMU**.
   - Host `qemu-system-aarch64` or Docker daemon (`indos-qemu`): **BLOCKED (REQUIRES ADMIN INSTALLATION / DAEMON START)** — `brew`/`/opt/homebrew` absent (`sudo` password required), Docker `29.9.2` socket `/Users/dhan/.docker/run/docker.sock` stopped.
   - Frozen `hanoip` baseline clean at `clean-baseline-2026-11-28`: **SATISFIED**.
5. **Scope & Explicit Non-Goals:**
   - **In Scope:** (a) Provision reproducible `qemu-system-aarch64` (native macOS Homebrew or Docker `tools/Containerfile`) and verify `tools/bootstrap.sh`; (b) Patch `ci/test_corrupt_boot.py` to remove stale logs before run AND assert `returncode == 0` / handle runner failure explicitly; (c) Run live `make qemu-boot`, `ci/run_qemu_test.py`, `ci/verify_dual_granule_qemu.py`, `ci/test_corrupt_boot.py`, `ci/verify_g2.py`..`verify_g5.py`; (d) Assemble verifiable `evidence/G0/` pack (`manifest.json`, clean logs, SHA-256 hashes).
   - **Explicit Non-Goals:** Do NOT alter `kernel/src/hal/platform/*` frozen touch files, do NOT implement EL0 `uxd` syscalls (`DEF-001`), do NOT start `SP-80` PMIC drivers, and do NOT alter `kernel/src/ui/` UX flows.
6. **Files Likely Affected:** `ci/test_corrupt_boot.py`, `tools/run_qemu.sh` (only if container path needs fix), `tools/bootstrap.sh` / `tools/Containerfile` (if outdated), `evidence/G0/*`, `evidence/G1/corrupt_*` (regenerated genuinely). Zero kernel TCB edits unless live QEMU exposes a genuine boot/MMU regression.
7. **Security, Memory, Boot & Compatibility Constraints:** Zero weakening of `Rule N-01` (0 external crates), `Rule N-04` (0 unsafe in userspace), `Rule N-06` (no flash writes), dual-granule `16KB/4KB` integrity (`Rule N-07`), and `Rule N-10` commit ID tagging.
8. **Objective Acceptance Criteria:**
   - `qemu-system-aarch64` (or `indos-qemu` container) executes `make qemu-boot` cleanly with non-stale serial log.
   - `ci/test_corrupt_boot.py` fails loudly if QEMU is absent (`exit != 0`) and passes ONLY on fresh execution producing genuine DTB/binary rejection logs.
   - `evidence/G0/manifest.json` exists with reproducible artifact SHA-256 digests and clean-checkout timing (`<= 30 min`).
9. **Required Validation Plan:** Run `make check && make kernel && make kernel-hanoip && make qemu-boot && python3 ci/test_corrupt_boot.py && python3 ci/verify_dual_granule_qemu.py && python3 ci/verify_g2.py && python3 ci/verify_g4.py && python3 ci/verify_g5.py && make test-harness && make perf-check && cargo test --lib --manifest-path userspace/ux/Cargo.toml && tools/emulator_ui_test`, verify frozen `hanoip` hashes unchanged, plus confirm `fastboot` boot image builds cleanly (`hanoip` optional smoke check only if kernel changes, none planned here).
10. **Evidence & Documentation to Preserve:** Fresh QEMU serial logs, SHA-256 manifests in `evidence/G0/`, updated `docs/audits/IMPROVEMENT_AND_DEBT_REGISTER.md` closing `DEBT-06`, without mutating historical `docs/audits/*` or `evidence/touchscreen-operational-2026-11-28/`.

---

## 3. Authorized Post-`SP-01/03` Dependency Queue (Do Not Start Yet)

1. **`SP-20` / `SP-21` Security Spine Alignment on `hanoip` (`IMPLEMENTED / HOST VERIFIED; HW & QEMU re-run pending`):** `kernel/src/ui/` consent grants/revocations, settings reset, & AIS mode/kill-switch transitions now mediate through kernel [AUDIT_LOG](file:///Users/dhan/IndOS/kernel/src/audit/log.rs) and [CONSENT_BROKER](file:///Users/dhan/IndOS/kernel/src/consent/broker.rs) via `KERNEL_UI_SECURITY_HOOKS` (`ui_bridge.rs`, `DEBT-03` code resolved).
2. **Next Pending Gate Item (QEMU Blocked -> Needs Host QEMU Install First):** Close `SP-01` / `Gate G0` live QEMU verification (`Phase 1..5`), then decide **`DEF-001` / `SP-60` EL0 `uxd` Transition** (`SYS_SHM_MAP`, `SYS_FB_PRESENT`, `SYS_INPUT_POLL`, `DEBT-01`) vs hardware/userspace tracks based on empirical Gate G0 evidence.
3. **`Gate G8` Formal Closure & `SP-80` PMIC Bring-up:** Present signed `gate-G8-dec001-review.md` and begin read-only Qualcomm `PM7150`/`SPMI` discovery (`SP-80`).
