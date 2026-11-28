# IND OS — Experience Foundation Roadmap (`INDOS-UX-001`)

**Document ID:** `INDOS-UX-ROADMAP-001`  
**Starting Baseline:** `indos-touchscreen-operational-2026-11-28` (`29e34ad4a2fd22d45239870131c492740ca207ed`)  
**Scope:** Five Experience Foundation milestones (`UX-01`..`UX-05`) implemented in EL1 `kernel/src/ui/`, followed by physical Moto G60 verification and EL0 microkernel migration (`DEF-001`)  
**Frozen Driver Covenant:** Every milestone MUST verify unchanged SHA-256 hashes of `geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`, and `tools/convert_fw.rs`, and deploy solely via `fastboot boot` (RAM-only, N-06).

---

## Reconciled Status Overview (`2026-11-28`)

| Milestone | Commit | Architectural Location | Current Status | Critical Caveats / Remaining Scope |
|---|---|---|---|---|
| **UX-01: System Shell & Warm Ivory Identity** | `f88cc90` | EL1 `kernel/src/ui/` (`tokens`, `font`, `components`, `shell`) + `hanoip_display.rs` | **`COMPLETE — HARDWARE VERIFIED`** | Host fallback string `"29E34AD4"` remains when compiled without Cargo `build.rs`. |
| **UX-02: Notifications, Discipline & Quick Controls** | `d919a46` | EL1 `kernel/src/ui/notifications.rs` | **`IMPLEMENTED — VERIFICATION PENDING`** | Host emulator verified only; physical Moto G60 finger testing pending. AIS kill switch does not yet signal an active EL0 `aisd` process. |
| **UX-03: Integrity Settings & 2-Tap Consent** | `31a8c40` | EL1 `kernel/src/ui/settings_store.rs` | **`IMPLEMENTED — VERIFICATION PENDING`** | Host emulator verified only; physical finger testing pending. Isolated from kernel `AUDIT_LOG` / `CONSENT_BROKER` and `RamOnlyGuarded` (`INV-UFS-JRN-003`). |
| **UX-04: App Lifecycle, Recents, Notes & Why** | `d500e22` | EL1 `kernel/src/ui/app_runtime.rs` | **`IMPLEMENTED — VERIFICATION PENDING`** | Built cleanly after pre-commit typo fix (`shell.rs`). **Deviations:** EL0 `uxd` syscalls (`SYS_FB_INFO`, `SYS_TOUCH_POLL`, `DEF-001`) skipped/deferred; cooperative EL1 slots rather than isolated EL0 processes; physical validation pending. |
| **UX-05: Accessibility, Magnifier & Switch Parity** | `c7bea5f` | EL1 `kernel/src/ui/a11y.rs` | **`IMPLEMENTED — VERIFICATION PENDING`** | Host emulator verified after fixing inverse-touch zoom coord / pan-focus test failure. **Deviations:** Indic Noto bitmap glyphs (`PEN-UX-007`) and HW haptics (`PEN-UX-001`) remain open; physical validation pending. |

---

## Next Authorized Prerequisites (Do Not Advance Waves Without Verification)

1. **Physical Validation Gate on Moto G60 (`hanoip`):** Boot clean baseline image via `fastboot boot` and physically validate `UX-02`..`UX-05` flows (Notification shade/DND/AIS kill switch, Categorized Settings/Consent revoke, Notes/Recents/Why Explorer, `150%..400%` Magnifier zoomed touch targets, `K58` Switch Access) on real finger touch.
2. **Security & Kernel Enforcement Wiring:** Bridge `kernel/src/ui/` consent & safety state changes to kernel `AUDIT_LOG` (`kernel/src/audit/log.rs`) and `CONSENT_BROKER` (`kernel/src/consent/broker.rs`).
3. **EL0 `uxd` Syscall Transition (`DEF-001`):** Implement `SYS_SHM_MAP` / `SYS_FB_PRESENT` / `SYS_INPUT_POLL` across `kernel/src/syscall/mod.rs` and dual-granule `map_cross_granule_shared` so `userspace/ux` runs in isolated EL0 (`TTBR0_EL1`).
4. **Deferred Assets (`PEN-UX-007`, `PEN-UX-001`, Lock Screen `REQ-APP-COMMON-015`):** Schedule Indic Devanagari/Tamil bitmap font atlas, haptic actuator feedback, and hardware-isolated Lock Screen in dedicated follow-up sprints after G8/G9 physical acceptance.
