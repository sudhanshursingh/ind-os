# Gate G2 Live Revalidation Report (`SP-10..SP-15`, Docker QEMU `11.0.3`)

**Document ID:** `INDOS-G2-LIVE-REVAL-2026-11-28`  
**Phase:** Phase 2 — Core Kernel (`SP-10..SP-15`)  
**Policy Note (`DEBT-10`):** Purged Oct-26 `efe308b` files (`docs/evidence/SP-15-validation.md`, `docs/evidence/golden-boot-sp15.log`) were NOT restored. Revalidation rests strictly on live Docker QEMU (`indos-qemu:latest`) execution against [golden-boot-g2.log](file:///Users/dhan/IndOS/docs/evidence/golden-boot-g2.log).

## 1. Live Verification Summary (`G2-01..G2-09`)

1. **Dual-Granule Virtual Memory (`G2-02`, `SP-10`):** `ci/verify_dual_granule.py` + `ci/verify_dual_granule_qemu.py` verified `16KB` `TTBR1_EL1` + `4KB` `TTBR0_EL1`, NULL trap zone `[0x0..0x0040_0000]`, Copy-on-Write, ASID switch, `10/10` hardening markers, `-smp 2`, and `indk-mmudiag` `[HW]` checks.
2. **Real EL0 User Mode & Preemptive Scheduling (`G2-01`, `SP-11`/`SP-12`):** `STAGE:20_USER_MODE_HELLO` drops cleanly to EL0 (`Hello from Ind OS User Mode (EL0)!`), returns via `SVC #0` `sys_exit`, and `STAGE:23_PREEMPTIVE_MULTITASKING` preempts `proc_alpha`/`proc_beta` under timer quantum IRQs (`[INFO ] sched: Multitasking verified: 10 context switches, 7 preemptions`).
3. **Syscall ABI, KObjectModel, Lock Discipline & Safety (`G2-03`, `G2-04`, `G2-08`, `G2-09`):** `SYS_YIELD..SYS_IPC_CALL` (`0..9`) + `SYS_WAITPID`/`SYS_SPAWN` verified; `KObjectTable` Anti-ABA (`INV-OBJ-001`) + lock hierarchy under `without_interrupts` (`INV-STRESS-004`) pass live; `kernel/Cargo.toml` has zero external crates (`Rule N-01`); `ci/check_unsafe_budget.py` & `ci/check_zero_ambient_authority.py` pass (`DEBT-07`: `// SAFETY:` comments tracked non-fatally).
4. **Honest Technical & Governance Distinctions:**
   - **Stage 31 Stress Soak (`G2-01`/`G2-05`):** Live QEMU creates/reclaims 8/8 `KObjectTable` processes and allocates/frees 64/64 physical frames (`INV-STRESS-002`); note line `905` logs the `scheduler-latency-baseline.md` `2.4 us` baseline while Stage 23/36 measure live QEMU timer preemptions and real `cntpct_el0` IPC round-trip ticks (`0.397 us/transfer`).
   - **Governance Metadata:** `docs/evidence/GATE-G2-AUDIT.md` records `RATIFIED & PASSED`, whereas historical `evidence/G2/manifest.json` recorded `PENDING_RATIFICATION` under `REQ-GOV-106`. Live pack recorded in `evidence/G2/manifest_live.json`.
