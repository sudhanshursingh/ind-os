# IND OS — Experience Foundation Roadmap (`INDOS-UX-001`)

**Document ID:** `INDOS-UX-ROADMAP-001`  
**Starting Baseline:** `indos-touchscreen-operational-2026-11-28` (`29e34ad4a2fd22d45239870131c492740ca207ed`)  
**Scope:** Five Experience Foundation milestones (`UX-01`..`UX-05`) implemented in EL1 `kernel/src/ui/`, followed by physical Moto G60 verification and EL0 microkernel migration (`DEF-001`)  
**Frozen Driver Covenant:** Every milestone MUST verify unchanged SHA-256 hashes of `geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`, and `tools/convert_fw.rs`, and deploy solely via `fastboot boot` (RAM-only, N-06).

---

## Reconciled Status Overview (`2026-11-28`)

| Milestone | Commit | Architectural Location | Current Status | Critical Caveats / Remaining Scope |
|---|---|---|---|---|
| **UX-01: System Shell & Warm Ivory Identity** | `f88cc90` | EL1 `kernel/src/ui/` (`tokens`, `font`, `components`, `shell`) + `hanoip_display.rs` | **`IMPLEMENTED \| HOST VERIFIED \| HARDWARE VERIFIED \| FOUNDER ACCEPTED`** | Host fallback string `"29E34AD4"` remains when compiled without Cargo `build.rs`. |
| **UX-02: Notifications, Discipline & Quick Controls** | `d919a46` | EL1 `kernel/src/ui/notifications.rs` | **`IMPLEMENTED \| HOST VERIFIED \| HARDWARE VERIFIED \| FOUNDER ACCEPTED`** *(Physical Moto G60 confirmed `2026-11-28`)* | Hardware radios remain `UNAVAILABLE`; AIS kill switch updates shell state cleanly without commanding an EL0 `aisd` daemon. |
| **UX-03: Integrity Settings & 2-Tap Consent** | `31a8c40` | EL1 `kernel/src/ui/settings_store.rs` | **`IMPLEMENTED \| HOST VERIFIED \| HARDWARE VERIFIED \| FOUNDER ACCEPTED`** *(Physical Moto G60 confirmed `2026-11-28`)* | Volatile RAM (`INV-UFS-JRN-003`); **not yet wired to kernel `AUDIT_LOG` or `CONSENT_BROKER`**. |
| **UX-04: App Lifecycle, Recents, Notes & Why** | `d500e22` | EL1 `kernel/src/ui/app_runtime.rs` | **`IMPLEMENTED \| HOST VERIFIED \| HARDWARE VERIFIED \| FOUNDER ACCEPTED`** *(Physical Moto G60 confirmed `2026-11-28`)* | Cooperative EL1 app slots; **EL0 `uxd` syscalls (`SYS_FB_INFO`, `SYS_TOUCH_POLL`, `DEF-001`) remain deferred**. |
| **UX-05: Accessibility, Magnifier & Switch Parity** | `c7bea5f` | EL1 `kernel/src/ui/a11y.rs` | **`IMPLEMENTED \| HOST VERIFIED \| HARDWARE VERIFIED \| FOUNDER ACCEPTED`** *(Physical Moto G60 confirmed `2026-11-28`)* | **Indic Noto bitmap glyphs (`PEN-UX-007`), HW haptics (`PEN-UX-001`), and formal `G9.5` perf benchmarks remain open**. |

---

## Next Authorized Dependency Sequence (`2026-11-28`)

1. **`SP-01` / `SP-03` Foundation Closure (Next Authorized Sprint):** Restore host QEMU execution (`qemu-system-aarch64` / container), fix `ci/test_corrupt_boot.py` silent pass on exit `127`, and assemble `evidence/G0/`.
2. **Security Spine Convergence (`SP-20` / `SP-21`):** Bridge `kernel/src/ui/` consent & AIS kill-switch transitions into kernel `AUDIT_LOG` (`kernel/src/audit/log.rs`) and `CONSENT_BROKER` (`kernel/src/consent/broker.rs`).
3. **EL0 `uxd` Syscall Transition (`DEF-001`):** Implement `SYS_SHM_MAP` / `SYS_FB_PRESENT` / `SYS_INPUT_POLL` over `map_cross_granule_shared` (`16KB <-> 4x4KB`) so `userspace/ux` runs in isolated EL0 (`TTBR0_EL1`).
4. **Deferred Assets & Downstream Gates:** Gate G8 review/sign-off (`gate-G8-dec001-review.md`), `SP-80` PMIC bring-up, `PEN-UX-007` Indic bitmap glyphs, and `REQ-APP-COMMON-015` Lock Screen.
