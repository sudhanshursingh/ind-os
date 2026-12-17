# IND OS — Experience Architecture (`INDOS-UX-001`)

**Document ID:** `INDOS-EXP-ARCH-001`  
**Target Device:** Motorola Moto G60 (`hanoip`, Qualcomm SM7150 / Snapdragon 732G)  
**Baseline Anchor:** Commit `29e34ad4a2fd22d45239870131c492740ca207ed` · Tag `indos-touchscreen-operational-2026-11-28`  
**Governing Standards:** [Ind_OS_Development_Bible_v1.0.0.0.md](file:///Users/dhan/IndOS/Ind_OS_Development_Bible_v1.0.0.0.md) (`N-01..N-13`, `DEF-001`, `DEF-002`, `PEN-004`, `PEN-013`, `INV-TOK-001`, `INV-COMP-001..004`, `REQ-AI-001..005`, `REQ-PERF-101..107`, `REQ-UX-304`)  
**Hardware Acceptance Anchor:** [INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md](file:///Users/dhan/IndOS/INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md)

---

## 1. Executive Summary

Ind OS now boots in RAM onto the physical Motorola Moto G60 (`ZD2225QGHM`) with verified Ilitek ILI7807S touch input and active 1080×2460 scanout output. However, the repository currently contains **two disconnected UI tracks**:

1. **A model-level EL0 UX workspace ([userspace/ux/](file:///Users/dhan/IndOS/userspace/ux/src/lib.rs)):** 39 `#![no_std]` safe-Rust modules modeling compositing (`compositor.rs`), shell chrome (`shell_hw.rs`, `shell_v2.rs`), quick settings (`quick_settings.rs`), notifications (`notification_center.rs`), accessibility (`accessibility.rs`), performance budgeting (`perf_budget.rs`), and normative tokens (`polish.rs`). It has zero framebuffer output and no runtime launch path on `hanoip`.
2. **A monolithic kernel-resident bring-up UI ([kernel/src/hal/platform/hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs)):** Running directly inside higher-half EL1 after `hanoip` bootstrap ([kernel/src/main.rs](file:///Users/dhan/IndOS/kernel/src/main.rs)), coupled tightly to frozen prototype screen target arrays inside [kernel/src/hal/platform/touch_controller_core.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/touch_controller_core.rs).

**Core Architectural Mandate:**  
Evolving Ind OS into an intuitive, cohesive touch-first OS must:
- **Strictly preserve** frozen touchscreen HAL modules (`geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`, `tools/convert_fw.rs`, GPIO9 `0x7F` dual-edge config, Tag `0xB0` firmware relocation).
- **Decouple** non-driver UI state, design tokens, typography, layout, navigation, and gesture recognition out of `kernel/src/hal/platform/` into a pure, zero-`unsafe`, zero-heap-allocation, platform-independent UI subsystem (`kernel/src/ui/`), separated cleanly from hardware scanout (`hanoip_display.rs`) and hardware touch acquisition (`touch_controller_core.rs`).
- **Keep every control 100% honest:** Surface live hardware capabilities where drivers exist, and label missing hardware paths (UFS NAND write, Wi-Fi/BT/Cellular radios, PMIC battery gauge, backlight PWM, haptics) accurately as `UNAVAILABLE`.
- **Maintain a clean EL0 migration seam** toward future microkernel separation (`uxd` under `DEF-001` once `SYS_FB_MAP` / `SYS_TOUCH_RECV` / cross-granule IPC are implemented for `hanoip`).

---

## 2. Current UI & Boot Execution Architecture

### 2.1 Boot Path Divergence (`hanoip` vs QEMU)

In [kernel/src/main.rs](file:///Users/dhan/IndOS/kernel/src/main.rs):

1. `kernel_main(dtb_addr)` runs `platform_early_init()`:
   - On `PLATFORM == "hanoip"`: disables QEMU PL011 UART (`set_console_base(0)`) and GICv2 (`set_bases(0, 0)`), disarms the Qualcomm APCS hardware watchdog (`0x17C1_0000`) via `qcom_watchdog::early_disable_physical()`, and paints the initial hardware boot splash directly into `HANOIP_SPLASH_FB_PRIMARY` (`0x9c00_0000`).
2. `verification::run_early_bootstrap(dtb_addr)` validates DTB inventory, initializes the 16 KB page-frame allocator (`PAGE_SIZE = 16384`, capped safely to `HANOIP_SAFE_FALLBACK_SIZE = 256 MiB` in [kernel/src/mm/mod.rs](file:///Users/dhan/IndOS/kernel/src/mm/mod.rs)), allocates a `1 MiB` kernel heap (`DEFAULT_HEAP_SIZE`), and activates dual-granule MMU (`16 KB` TTBR1_EL1 kernel + `4 KB` TTBR0_EL1 user).
3. After `transition_to_higher_half(kernel_root)`, `kernel_main_higher_half` diverges:
   - **QEMU branch:** Runs verification stages and launches EL0 userspace (`userspace::launch_autonomous_runtime()` in [kernel/src/userspace/runtime.rs](file:///Users/dhan/IndOS/kernel/src/userspace/runtime.rs)).
   - **Hanoip branch:** Disarms APCS watchdog, brings up GICv3 NS Group 1 + arch timer PPI, and immediately calls `hal::platform::hanoip_display::run_interactive_display_loop()` (`-> !`), remaining inside EL1 kernel space.

### 2.2 Frozen Input Pipeline (Do Not Alter)

All low-level SPI, controller firmware, and raw coordinate delivery modules remain under Part A freeze rules:

```
Physical Finger -> ILI7807S/TDDI -> QUPv3 SE6 SPI + GPIO9 (INTR_CFG=0x7F dual-edge)
   -> kernel/src/hal/platform/ilitek_tddi.rs::poll_capacitive_touch() [FROZEN]
   -> kernel/src/hal/platform/touch_controller_core.rs::KernelTouchControllerHarness [FROZEN]
      (bounds clamping to 1080x2460, K58 button debounce, 32-slot ring buffer, PointerEvent/PointerSource)
   -> Shell Input Router (hanoip_display.rs loop -> decoupled kernel/src/ui router)
```

**Observed Constraints on Input Pipeline:**
- GPIO9 uses the proven SP-80C-3 dual-edge configuration (`0x7F`); polling + interrupt acquisition runs safely inside the interactive loop alongside `qcom_watchdog::pet()`.
- `touch_controller_core.rs` contains both raw touch mechanics (`KernelTouchPoint`, `KernelTouchControllerHarness`, `PointerEvent`, `PointerSource`) and prototype screen target tables (`AppScreen`, `HOME_TARGETS..TOUCH_TEST_TARGETS`). Because `touch_controller_core.rs` is frozen (`SHA-256: dcf40d8f...`), evolving the Ind OS shell must **not** edit `touch_controller_core.rs`; instead, all UI screen enums, layout rects, hit-testing, gestures, and focus targets must live in the non-driver UI layer, using `touch_controller_core` strictly as the raw `PointerEvent` and K58 source.

---

## 3. Memory, Display & Performance Constraints on Moto G60

| Resource / Constraint | Observed Code Fact | Implication for UX Architecture |
|---|---|---|
| **Display Geometry** | `1080 × 2460` 32bpp (`display_panel.rs`, `hanoip_display.rs`) | Each frame buffer is `10,627,200` bytes (`~10.13 MiB`); dual-buffer redraw touches `21.25 MiB` if redrawn blindly. |
| **Framebuffer Scanout Memory** | `0x9c00_0000` (primary) & `0x9d00_0000` (secondary), mapped via `PageTableFlags::FRAMEBUFFER_BLOCK_32M` / `FRAMEBUFFER_BLOCK_2M` with `PTE_ATTR_NORMAL_NC` ([page_table.rs](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs)) | Mapped **Normal Non-Cacheable (`NORMAL_NC`)**. Uncoalesced byte/pixel reads/writes bypass D-cache; contiguous horizontal spans (`u32`/`u64` fills) and dirty-rect clipping are essential for smooth CPU rendering. |
| **MDSS / DSI0 Control** | Strictly read-only probe ([display_panel.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/display_panel.rs)); ABL pre-configured DSI Video/Cmd mode; GPU disabled (`PEN-004`) | 100% CPU software rendering. Complex multi-pass Gaussian blurs (`TOK-BLUR-1..3`) are infeasible at 60/120 Hz on CPU over Non-Cacheable DRAM; blur degrades to solid/tinted surfaces + crisp hairline borders (expressly permitted by Bible Appendix A.2). |
| **Kernel Heap & Allocator** | `DEFAULT_HEAP_SIZE = 1 MiB` (`kernel/src/mm/heap.rs`), allocator window clamped to `256 MiB` (`HANOIP_SAFE_FALLBACK_SIZE`) | UI must be **zero-heap-allocation** (`INV-COMP-002`): fixed-size stack/static arrays for window stack, dirty rects, glyph buffers, stroke ring, and notification/launcher items. |
| **Frame & Latency Budgets** | `MAX_FRAME_TIME_US = 16,600` (60 Hz), `TARGET_120HZ_FRAME_TIME_US = 8,333` (120 Hz), verified by [ci/check_perf_budget.py](file:///Users/dhan/IndOS/ci/check_perf_budget.py) | Render loop must track dirty damage regions (`StatusBarOnly`, `NavBarOnly`, `Region(Rect)`, `FullFrame`), suppress redundant full-frame repaints at idle, and keep loop cadence crisp without starving touch polling or watchdog petting (`~5s` ABL bite timeout). |

---

## 4. State, Theme, Font & Persistence Analysis

### 4.1 State Management
- **Current State:** `ShellUiState` in [hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs) combines hardware pointer tracking (`pointer_x`, `pointer_y`, `pointer_down`, `captured_target_idx`), navigation (`screen`, `prev_screen`, 8-deep `nav_stack`), user preferences (`locale_idx`, `theme`, `reticle_mode`), touch-pad trace history (`recent_pts`), and prototype UI labels in one struct.
- **Target UX Architecture:** Partition shell state cleanly into bounded, zero-heap records inside the non-driver UI crate/module:
  - `ShellRouterState`: active `ShellScreen`, `nav_stack` (depth 16 matching `app_framework_ext::MAX_BACK_STACK_DEPTH`), modal sheet / overlay state (`ConsentOverlayState` / `QuickDrawerState`), transition animation phase.
  - `InputGestureState`: pointer contact (`down`, active start `(x, y)`, current `(x, y)`, velocity/delta, edge-swipe/top-pull/bottom-home gesture state), captured interactive widget ID, press-highlight rect, K58 hardware focus index.
  - `SystemPrefsState`: active `ThemeId` (Light High-Contrast, Indigo Dark, OLED Contrast, Amber Night), font scale (`Normal`, `Large`, `ExtraLarge`), `ReticleMode`, active locale (`EN`, `HI`, `TA`), high-contrast/reduced-motion toggle, RAM-session provenance status.
  - `DiagnosticsSnapshot`: read-only snapshot populated by HAL probes (`ilitek_tddi`, `display_panel`, `ufs_hanoip`, `qcom_watchdog`, build/firmware ID) passed **into** UI rather than UI reading MMIO directly.

### 4.2 Theme & Visual Token Architecture
- **Observed Gap:** While Bible Appendix A (`INV-TOK-001`) and [userspace/ux/src/polish.rs](file:///Users/dhan/IndOS/userspace/ux/src/polish.rs) mandate centralized design tokens (`#0E0F14`, `#16181F`, `#7C6CFF`, `#4CD9A6`, `#FF6B6B`, `#F2F3F7`, `#9BA0AE`, `220ms`), `hanoip_display.rs` currently hardcodes numerous ad-hoc hex colors inline across rendering functions (`0xFF1B_1D28`, etc.) and lacks a true **Light** theme.
- **Target Architecture:** Central `ThemeTokens` struct (`tokens.rs`) supplying every surface, border, primary/secondary/muted text, accent, accent-soft, ok, warning, alert, pressed-fill, and status/nav chrome color. No screen renderer may hardcode raw `0xFFxxxxxx` colors outside `tokens.rs` (`INV-TOK-001`).

### 4.3 Typography & Localization Architecture
- **Observed Fact:** `hanoip_display.rs` uses an embedded 56-glyph `8×16` monochrome bitmap table covering uppercase ASCII (`A-Z`, `0-9`, limited punctuation) scaled by integer multipliers (`1x..4x`). Lowercase ASCII falls back or uppercases, and Hindi/Tamil currently display transliterated uppercase strings.
- **Target Architecture (`UX-01` -> `UX-05`):**
  1. **Immediate (`UX-01`):** Expand the zero-heap pixel font engine cleanly with full printable ASCII (uppercase + lowercase + crisp UI symbols + tabular figures) and consistent typographic roles (`Display`, `Heading`, `Title`, `Body`, `Caption`, `Label`) aligned to Bible Appendix A.3 pixel sizes on 1080p (~2.5x density).
  2. **Roadmap (`UX-05`):** Add pre-baked Noto-class Indic bitmap/SDF glyph atlases (`PEN-UX-007`) without heap allocations when Devanagari/Tamil script assets are compiled into `ui/fonts/`.

### 4.4 Persistence & Hardware Truthfulness Architecture
- **Observed Fact:** [kernel/src/hal/platform/ufs_hanoip.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/ufs_hanoip.rs) strictly enforces non-destructive RAM boot (`INV-UFS-JRN-003`: zero physical NAND writes); USB/ADB/Wi-Fi/Bluetooth/Cellular/PMIC fuel-gauge/backlight-PWM/audio/haptic kernel drivers do **not** exist on `hanoip` today. [userspace/store](file:///Users/dhan/IndOS/userspace/store/src/lib.rs) and [kernel/src/ui/settings_store.rs](file:///Users/dhan/IndOS/kernel/src/ui/settings_store.rs) (which replaced the earlier in-kernel prototype store) provide integrity-checksummed (`INV-STR-001`) key/value & consent stores in RAM.
- **Architectural Rule:**
  - Settings (`Theme`, `Locale`, `TextScale`, `ReducedMotion`, `ReticleMode`, consent toggles) are stored in an integrity-checked in-RAM configuration store backed by a clean `SettingsBackend` trait (`RamVolatile` today, `IndFsUfs` when writable IndFS is explicitly authorized later).
  - The UI explicitly communicates persistence status (`RAM SESSION — UFS RO GUARD ACTIVE`) and labels unimplemented hardware radios/sliders as `UNAVAILABLE (NO DRIVER)` — **zero fake sliders, fake Wi-Fi lists, or fake battery percentages**.

---

## 5. Application & Microkernel Service Boundary (Now vs Target EL0)

| Aspect | Phase `UX-01..UX-03` (Current Transitional EL1 UI Host) | Target `DEF-001` EL0 `uxd` Architecture (`UX-04+` / Post-IPC) |
|---|---|---|
| **Process Boundary** | Pure safe module `kernel/src/ui/` (`#![forbid(unsafe_code)]`) invoked by `hanoip_display.rs` loop in EL1 | Standalone EL0 process (`userspace/ux/src/main.rs` -> `uxd`) isolated under `TTBR0_EL1` (`4 KB` pages) |
| **Display Ownership** | `hanoip_display.rs` owns `0x9c00_0000` / `0x9d00_0000` scanout & exposes a clean `PixelSurface` trait/slice | Kernel grants capability-checked shared scanout buffer via new `SYS_FB_MAP` + `map_cross_granule_shared` (`16KB<->4x4KB`) |
| **Touch Delivery** | `touch_controller_core::KernelTouchControllerHarness` dequeues `PointerEvent` into `kernel/src/ui/` router | Kernel enqueues `FastTouchPoint` ring via `SYS_IPC_RECV` / shared ring gated by `CAP_TOUCH_INPUT` |
| **Security & Overlay** | Topmost modal/consent overlay layer inside `ShellRouterState` locks out underlying widgets (`INV-COMP-003`) | `uxd` (`CAP_DISPLAY_OVERLAY`) renders un-spoofable `PlaneId::HardwareIsolated` consent sheets above all app windows (`SYSTEM_OVERLAY_Z_BASE = 100_000`) |
| **Syscall Gap Identified** | [kernel/src/syscall/mod.rs](file:///Users/dhan/IndOS/kernel/src/syscall/mod.rs) only implements syscalls `0..11` (`SYS_YIELD`..`SYS_SPAWN`); no display/input/shm syscalls exist yet | Requires `SYS_SHM_MAP`, `SYS_FB_PRESENT`, and `SYS_INPUT_POLL` before EL0 `uxd` can drive hardware physical scanout |

---

## 6. Current Reconciled Status & Open Architectural Gaps (`2026-11-28`)

1. **Completed in `UX-01..UX-05` (`kernel/src/ui/` + `hanoip_display.rs`):**
   - Decoupled pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero-heap UI modules (`tokens.rs`, `font.rs`, `components.rs`, `notifications.rs`, `settings_store.rs`, `app_runtime.rs`, `a11y.rs`, `shell.rs`) cleanly from HAL drivers without altering frozen touch files.
   - Replaced the stale `AF8866B0` / `81916B` label with live `INDK_GIT_HASH` (`81920B` / `3C73387B`); added dirty-region clipping, `LightCrisp` default palette, proportional anti-aliased ASCII rendering, and host emulator test coverage (`41` tests in `tools/emulator_ui_test.rs`).
2. **Remaining Open Architectural Gaps (Tracked in [IMPROVEMENT_AND_DEBT_REGISTER.md](file:///Users/dhan/IndOS/docs/audits/IMPROVEMENT_AND_DEBT_REGISTER.md)):**
   - **EL1 Shell-Local Containment vs. `DEF-001` EL0 `uxd`:** Although `UX-01..UX-05` are physically exercised and Founder-accepted on Moto G60 (`2026-11-28`), they still execute inside EL1 `kernel/src/ui/`. Neither kernel syscalls `SYS_FB_MAP`/`SYS_TOUCH_POLL` (`kernel/src/syscall/mod.rs`) nor EL0 IPC dispatch to `userspace/ux` (`uxd`) are implemented yet.
   - **Disconnection from Kernel Enforcement Services:** `SystemSettingsStore`, `ConsentRecord`, and `WhyEvent` in `kernel/src/ui/` are self-contained UI structures not yet wired to kernel `AUDIT_LOG` (`kernel/src/audit/log.rs`) or `CONSENT_BROKER` (`kernel/src/consent/broker.rs`).
   - **Underlying Service & Perf Gaps:** Functional UX acceptance does **not** establish formal hardware performance metrics (`G9.5`), persistent UFS settings (`RamOnlyGuarded` per `INV-UFS-JRN-003`), live `aisd`, hardware radios/PMIC/backlight/haptics, Indic Noto bitmap glyphs (`PEN-UX-007`), or dynamic non-Cargo fallback (`"29E34AD4"` in `shell.rs:326` / `hanoip_display.rs:2096`).
