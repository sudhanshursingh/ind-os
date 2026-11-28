# Gate G3 Live Revalidation Report (`SP-16..SP-23`, Security Spine & `DEBT-03`)

**Document ID:** `INDOS-G3-LIVE-REVAL-2026-11-28`  
**Phase:** Phase 3 — The Security Spine (`SP-16..SP-23`)  
**Commit Anchor:** Remediated in `972c5359cda677de66064bf58c15b1915508d07b` (`[SP-21][REQ-SEC-106]`).

## 1. Live QEMU & Host Verification Scope

- **Capabilities I & II (`G3-01`):** Stages `38..44` execute live (`11/11` `SP-17` + `4/4` `SP-18` suites, multi-hop delegation `P1->P2->P3->P4`, monotonic attenuation `INV-CAP-001`, cascading revocation `INV-CAP-002`, zero leaked tokens `INV-CAP-LEAK-001`).
- **Zero Ambient Authority (`G3-02`):** `ci/check_zero_ambient_authority.py` passes (`0` violations).
- **IPC Core Latency (`G3-03`):** Stage `36` measures 1,000 rendezvous transfers on live QEMU `cntpct_el0` (`~397 us` total / `< 1 us` avg, well within `10 us` `INV-IPC-002`).
- **Policy v1 / ENF, Audit SHA-256, Consent Broker & Redteam (`G3-04..G3-06`):** Stages `45..61` pass live (`6/6` ENF, `6/6` FIPS 180-4 SHA-256 + 1-bit tamper localization `INV-AUD-001`, `8/8` Consent Broker incl. `DEBT-03` atomic audit/clock-regression `test_con_008`, `6/6` adversarial vectors, `11/11` `tools/security_spine_ui_test.rs`).
- **DEC-001 & Rule N-01 (`G3-07..G3-08`):** [gate-G3-dec001-review.md](file:///Users/dhan/IndOS/docs/DECISIONS/gate-G3-dec001-review.md) on file; zero external crates in `kernel/Cargo.toml`.

## 2. Physical Hardware Distinction

- On Moto G60 (`hanoip`), EL1 Security Spine UI integration compiled cleanly (`make kernel-hanoip`), while interactive physical device re-exercise of remediated `DEBT-03` Privacy/Kill-Switch UI flows remains **HARDWARE TEST REQUIRED** until device attachment.
