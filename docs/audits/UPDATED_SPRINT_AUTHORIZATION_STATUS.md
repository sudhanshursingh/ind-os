# Updated Sprint Authorization Status
## Post-Cleanup Baseline Reset & Priority Reconciliation

**Document ID:** `INDOS-AUDIT-AUTH-01`  
**Reconciled Date:** 2026-11-28  
**Governing Standards:** [Ind_OS_Development_Bible_v1.0.0.0.md](file:///Users/dhan/IndOS/Ind_OS_Development_Bible_v1.0.0.0.md) (`v1.1.1.1`), Rules N-02, N-07, N-12, N-13  
**Master Status Source:** [UPDATED_SPRINT_STATUS.md](file:///Users/dhan/IndOS/docs/audits/UPDATED_SPRINT_STATUS.md)

---

## 1. Reset Posture (`2026-11-28`)

1. **Frozen Hardware Protection:** Physical touchscreen drivers and assets (`geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`, `tools/convert_fw.rs`, `FW_ILITEK_TDDI_TM_BLOCKED.bin`, `29e34ad` / `indos-touchscreen-operational-2026-11-28`) remain frozen and strictly non-destructive RAM-boot (`Rule N-06`).
2. **Pause on Unverified Feature Waves:** Development MUST proceed strictly one verified milestone at a time (`Rule N-07`). No new Phase 11 application expansion or Wave 3 UI generation is authorized until the reconciled backlog below is verified.

---

## 2. Authorized Verification & Remediation Sequence

| Order | Authorized Activity | Scope & Exit Criteria | Blocking / Governing Refs |
| :---: | :--- | :--- |---|
| **1** | **Physical Moto G60 Acceptance of `UX-02`..`UX-05`** | Boot verified RAM image via `fastboot boot` on `ZD2225QGHM` and record Founder-verified finger tests across Notification shade/DND/AIS kill-switch, Settings/Consent, Recents/Notes/Why, `150%..400%` Magnifier touch accuracy, and `K58` Switch parity. | `Rule N-02`, `Rule N-13`, `UX-02..UX-05` |
| **2** | **QEMU Host Environment Restoration & CI Fix** | Install `qemu-system-aarch64` or start Docker `indos-qemu` daemon to restore live `make qemu-boot` / G0..G8 reproduction, and fix `ci/test_corrupt_boot.py` unchecked runner exit code `127`. | `SP-01`, `SP-03`, `Gate G0`, `Gate G8` |
| **3** | **EL1 UI -> Kernel Audit/Consent Wiring** | Wire `kernel/src/ui/` `ConsentScope` grants/revocations & safety events directly into kernel `AUDIT_LOG` (`kernel/src/audit/log.rs`) and `CONSENT_BROKER` (`kernel/src/consent/broker.rs`). | `REQ-SEC-103/104`, `INV-AUD-001` |
| **4** | **EL0 `uxd` Transition Seam (`DEF-001`)** | Implement capability-gated `SYS_SHM_MAP`, `SYS_FB_PRESENT`, and `SYS_INPUT_POLL` over `map_cross_granule_shared` (`16KB <-> 4x4KB`) so `userspace/ux` runs in isolated EL0 (`TTBR0_EL1`) rather than EL1 `hanoip_display.rs`. | `DEF-001`, Bible §6.1, `INDOS_EXPERIENCE_ARCHITECTURE.md` |
| **5** | **Gate G8 / Phase 9 Hardware Foundations** | Close remaining Gate G8 items (`docs/evidence/gate-g8-audit-report.md`) and implement real drivers in priority order (`SP-80` PMIC/fuel gauge, `SP-74` non-destructive storage boundary plan, `PEN-UX-007` Indic bitmap glyphs) with Founder sign-off. | `Gate G8`, `Gate G9`, `PEN-004`, `PEN-UX-007` |
