# IND OS — Experience Foundation Roadmap (`INDOS-UX-001`)

**Document ID:** `INDOS-UX-ROADMAP-001`  
**Starting Baseline:** `indos-touchscreen-operational-2026-11-28` (`29e34ad4a2fd22d45239870131c492740ca207ed`)  
**Scope:** Five sequential engineering milestones (`UX-01` -> `UX-05`) + EL0 Microkernel Handoff Track  
**Frozen Driver Covenant:** Every milestone MUST verify unchanged SHA-256 hashes of `geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`, and `tools/convert_fw.rs`, and deploy solely via `fastboot boot` (RAM-only, N-06).

---

## Milestone Dependency Graph

```
[Frozen Touchscreen Operational Baseline (29e34ad4)]
   │
   ▼
UX-01: System Shell & Decoupled UI Architecture   <── CURRENT MILESTONE
   │   (Home, App Launcher, Status Bar, Nav Bar, Gestures, Touch Feedback, Tokens, SHA fix)
   ▼
UX-02: Notifications & Quick Settings
   │   (Top pull-down shade, Consent receipts, AIS kill-switch, Honest HW controls vs UNAVAILABLE)
   ▼
UX-03: Settings & Personalization
   │   (Searchable categories, Light/Dark themes, Text scale, Reduced motion, Device/Consent inspector)
   ▼
UX-04: Application & Lifecycle Architecture
   │   (App lifecycle, Task Switcher/Recents, Built-in Native Apps, EL0 uxd syscall/IPC path)
   ▼
UX-05: Accessibility & Interaction Quality
       (Magnifier 1.0x..4.0x, Switch scan + K58, Full Indic Noto glyph atlases, Audio/Haptic fallback)
```

---

## UX-01 — System Shell (Active Now)

### Scope & Deliverables
1. **Decoupled UI Architecture (`kernel/src/ui/`):**
   - Extract pure `#![no_std]`, zero-`unsafe`, zero-heap-allocation UI modules cleanly separated from `kernel/src/hal/platform/`:
     - `tokens.rs`: Centralized `ThemeId` (`IndigoDark`, `LightCrisp`, `OledBlack`, `AmberNight`), normative Appendix A colors, spacing, typography scales.
     - `font.rs`: Expanded printable ASCII (upper + lowercase + symbols + punctuation) bitmap glyph renderer supporting multi-scale hierarchy & crisp vector UI icons.
     - `components.rs`: Shared reusable components (`StatusBar`, `NavigationBar`, `ButtonRole`, `SurfaceCard`, `FocusRing`, `PointerReticle`, `PixelSurface` trait).
     - `shell.rs`: `IndosShellState`, `ShellScreen` (Home, AppLauncher, QuickSettings, Settings, AboutDevice, HardwareDiagnostics, DisplayTest, TouchTest), `AppBackStack` (depth 16), `UiTarget` single-source layout table, tap capture/cancel state machine, directional gesture recognizer (top pull-down, left-edge swipe back, bottom swipe-up Home/Launcher), dirty-region tracker.
2. **Cohesive Physical Experience on Moto G60 (`hanoip_display.rs` integration):**
   - **Home Screen:** Intentional OS dashboard (welcome/device health header, quick launch dock/grid for core views, status summary of Touch & System Health, direct swipe/tap entry to App Launcher & Quick Settings).
   - **App Launcher:** Organized full-screen grid of all Ind OS built-in applications/utilities (`Quick Settings`, `Settings`, `About IndOS`, `Hardware Diagnostics`, `Display Lab`, `Touch Pad`, plus planned app placeholders clearly marked `PREVIEW` / `PLANNED` only if clearly separated — **never fake active buttons**; only list real runnable apps/tools + honest status!).
   - **Persistent Status Bar (`64 px`) & Navigation Bar (`128 px`):** Live uptime, active screen breadcrumb, touch source/theme pills, persistent `BACK`, `HOME`, and `APPS` targets across every app screen (optional immersive hide-nav toggle inside fullscreen `DisplayTest`/`TouchTest` escape button or double-tap/top-back!).
   - **Immediate Touch Feedback:** Highlight pressed target (`accent_soft` + `3 px` focus border), pointer halo, drag-cancel feedback, and subtle transition banner without exceeding `16.6 ms` frame budget.
   - **Housekeeping Fix:** Replace stale `SHA:AF8866B0` label in [hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs) and `kernel/src/ui/` with factual build/firmware provenance (`BUILD <INDK_GIT_HASH>` + `FW 3C73387B`).

### Acceptance Gates (`UX-01`)
- **Architecture:** `kernel/src/ui/` contains zero `unsafe`, zero heap allocations (`INV-COMP-002`), zero HAL MMIO accesses, and zero modifications to `touch_controller_core.rs` / `geni_spi.rs` / `ilitek_tddi.rs` / `tools/convert_fw.rs`.
- **Implementation:** Every tile, nav button, gesture, back-stack unwind, theme switch (`Dark`, `Light`, `OLED`, `Amber`), and locale label is interactive via real shared `ShellScreen` target code — zero mock handlers.
- **Engineering:** `make check && make kernel && make kernel-hanoip && make test-harness && make perf-check` pass; expanded `tools/emulator_ui_test.rs` validates all `UX-01` screens, App Launcher, non-overlapping bounds (`>= 64px` targets), gestures, and legacy SP-80 regression tests; frozen file SHA-256 hashes match `INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md`.
- **Experience:** Moto G60 boots via `fastboot boot target/indos-hanoip-boot.img`; physical finger taps & swipes cleanly navigate Home <-> App Launcher <-> Quick Settings <-> Settings <-> About <-> Diagnostics <-> Display Test <-> Touch Pad with clear visual press feedback and readable contrast.

---

## UX-02 — Notifications & Quick Settings

- **Modules:** Bridge `userspace/ux/src/{notification_center.rs, quick_settings.rs}` semantics into `kernel/src/ui/`.
- **Capabilities:**
  - Two-stage top swipe/tap shade (`HalfExpanded` quick header vs `FullyExpanded` notification + tile canvas).
  - Real system/diagnostic notifications generated from real kernel events (`Touch IC Verified`, `UFS Read-Only Guard Active`, `APCS Watchdog Disarmed/Managed`, `Theme/Locale Changed`, `Consent Prompts`).
  - Persistent `AIS Advisory Mode` kill-switch bar (`INV-NC-004`).
  - Hardware tile matrix strictly split into working software controls (`Theme`, `Locale`, `Pointer Overlay`, `Reduced Motion`, `AIS Advisory`, `Clear Log`) vs honest `UNAVAILABLE (NO DRIVER)` tiles (`Wi-Fi`, `Bluetooth`, `Cellular`, `Hardware Brightness`, `Torch`).
- **Gates:** Non-empty real event queue test, Airplane/Unavailable honesty invariants, physical top-pull shade verification.

---

## UX-03 — Settings & Personalization

- **Modules:** Bridge `kernel/src/userspace/store.rs` / `userspace/store` concepts into `kernel/src/ui/settings.rs`.
- **Capabilities:**
  - Categorized & filterable Settings (`Display & Theme`, `Accessibility & Text`, `Privacy & Consent`, `System & Diagnostics`, `About Moto G60`).
  - Light / Dark / OLED / Amber theme engine, Font Scale (`1x` / `1.25x` / `1.5x` legible layout adjustments), Reduced Motion toggle, Background style preset (Solid Base vs Subtle Accent Top-Band).
  - Interactive Consent & Store viewer displaying `INV-STR-001` integrity checksums in RAM and explicitly showing `PERSISTENCE: RAM SESSION (UFS RO GUARD)`.
- **Gates:** Settings round-trip tests, `<= 3`-tap privacy/consent revocation parity (`INV-COREAPPS-002`), physical verification.

---

## UX-04 — Application Lifecycle & Native Workspace Architecture

- **Modules:** Bridge `userspace/ux/src/{app_framework.rs, app_framework_ext.rs, recents.rs}` + kernel syscall layer (`kernel/src/syscall/mod.rs`).
- **Capabilities:**
  - Six-state app lifecycle (`Unloaded`, `Created`, `Foreground`, `Background`, `Suspended`, `Terminated`) + Recents / Task Switcher UI via Navigation Overview action.
  - Interactive built-in tools/apps backed by real system data: **Why/Audit Inspector**, **Hardware Inspector**, **Display Lab**, **Touch Pad**, **Console/Shell Monitor**, and **Notes (RAM-backed scratchpad with CRC32C check)**.
  - **EL0 Microkernel Transition Track:** Introduce `SYS_FB_INFO`, `SYS_TOUCH_POLL`, and `CAP_DISPLAY_RENDER` shared-page mapping over `map_cross_granule_shared` so future builds can host `uxd` in EL0 (`TTBR0_EL1`).
- **Gates:** Lifecycle state machine tests, clean focus/state preservation across task switching, zero memory leaks on host & device tests.

---

## UX-05 — Accessibility & Interaction Quality

- **Modules:** Bridge `userspace/ux/src/{accessibility.rs, ux_validation.rs}` into `kernel/src/ui/`.
- **Capabilities:**
  - Viewport Magnification (`1.0×`..`4.0×` fixed-point zoom clamped per `INV-A11Y-002`) with touch coordinate un-projection so magnified controls remain accurately tappable.
  - Switch Access scanning overlay & `K58` hardware-key + on-screen sequential navigation parity (`INV-A11Y-003`).
  - Indic script Noto bitmap raster companion (`PEN-UX-007`) for genuine Devanagari & Tamil rendering alongside Latin grotesque.
  - Subtle `220 ms` CPU-budgeted transition cues + visual confirmation ticks (`PEN-UX-001` haptic fallback).
- **Gates:** `ux_validation` persona completion suite (`100%` pass), contrast & target size static audit across all themes & text scales, physical Moto G60 acceptance run.
