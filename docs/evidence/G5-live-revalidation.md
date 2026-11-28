# Gate G5 Live Verification & Standalone EL0 Revalidation Report (`SP-32..SP-40`, `DEBT-05`)

**Document ID:** `INDOS-G5-LIVE-REVAL-2026-11-28`  
**Phase:** Phase 5 — Userspace & the Developer OS (`SP-32..SP-40`)  
**Policy Note (`DEBT-10`):** Purged Oct-27 `efe308b` stubs (`docs/evidence/SP-32..40-validation.md`, `ci/verify_sp32..40.py`) remain unrestored. Validation rests on real standalone crate tests, `INDBIN` EL0 execution in Docker QEMU `11.0.3`, and release packaging.

## 1. Real Engineering Advances (`DEBT-05` Progress)

1. **Host Unit Tests Added Across All 8 Phase 5 Crates (`10/10` Pass):**
   - `libindus` (`test_inv_lib_001_heap_and_collections`, `test_inv_lib_002_ipc_capability_attenuation`)
   - `indus-init` (`test_inv_init_001_topological_order_and_cycle_rejection`, `test_inv_init_002_crash_exponential_backoff_and_max_retries`)
   - `indus-devmgr` (`test_inv_dev_001_002_plug_bounds_and_unplug_revocation`)
   - `indus-shell` (`test_inv_sh_001_002_parse_pipeline_and_builtins`)
   - `indus-logd` (`test_inv_log_001_002_redaction_and_why_engine`)
   - `indus-store` (`test_inv_str_001_002_tamper_and_ab_update_rollback`)
   - `indus-edit` (`test_inv_devx_001_editor_bounds_and_modes`)
   - `indus-testsuite` (`test_inv_qa_001_002_all_journeys_and_100_cycle_soak`)
2. **Real Standalone ARM64 EL0 `indus-testsuite` Execution in QEMU (`STAGE:152_EL0_TESTSUITE_PASS`):**
   - Built standalone `userspace/testsuite` (`aarch64-unknown-none`, static relocations, `el0_crt0.s` + `linker_el0.ld`, `ZERO unsafe` in `.rs` per `Rule N-04`) via [build_el0_userspace.py](file:///Users/dhan/IndOS/tools/build_el0_userspace.py) into `target/el0/testsuite.indbin` (`25,539` B, entry `0x0040_0000`, `128 KB` user stack).
   - Spawned via `task::spawn_process("testsuite-el0", ...)` inside [runtime.rs](file:///Users/dhan/IndOS/kernel/src/userspace/runtime.rs), timer-preempted mid-flight during EL0 execution, resumed, executed `UserJourneyRunner::run_all()` (`5/5`) and `SoakHarness::run_cycles(100)` across all workspace crates, wrote `[EL0:TESTSUITE] Standalone indus-testsuite 5/5 Journeys + 100-Cycle Soak PASS` via `SVC #0 SYS_WRITE`, exited cleanly (`SYS_EXIT(0)`), and passed 0-leak capability/zombie assertions.
3. **Developer OS Packaging (`G5-03`):** `./tools/package_developer_os.sh` checks all 8 standalone crates and builds `target/developer-os-v0.1.tar.gz` cleanly in `< 5s` (`<= 30 min` budget).

## 2. Honest Residual Boundaries (`DEBT-05`)

- `kernel/src/userspace/` mirrors remain active for Stages `106..151` alongside standalone EL0 `testsuite-el0`. Multi-process EL0 IPC across independent `/bin/init`, `/bin/devmgr`, `/bin/logd`, `/bin/stored`, and `/bin/shell` binaries (and physical `hanoip` EL0 bring-up) remain open before retiring `kernel/src/userspace/` entirely.
