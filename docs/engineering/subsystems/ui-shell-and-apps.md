# Subsystem Guide: Native UI Shell, Design System & Apps (`ui-apps`)

- **Purpose:** Concise Level-2 reference for Ind OS's `CR-UX-002` / `MidnightZero` design tokens, zero-heap `PixelSurface` rendering primitives, `ui/shell/` router/layout/actions/renderers (`24` screens), and 16 native app state models (`kernel/src/ui/`).
- **Scope:** `kernel/src/ui/*` (`28` files) and `kernel/src/ui/shell/*` (`26` files).
- **Last Updated:** `2026-12-07`
- **Status:** `ACTIVE — IMPLEMENTED & MODULARIZED (Host + Perf Budget Verified)`

## Authoritative Source Files & Key Symbols
- **Design System & Rendering Core:** [ui/mod.rs](../../../kernel/src/ui/mod.rs), [tokens.rs](../../../kernel/src/ui/tokens.rs) (`MidnightZero`, `ThemeId`, `ThemePalette`), [components.rs](../../../kernel/src/ui/components.rs) (`PixelSurface`, `clip_overlaps`, `fill_rounded_rect`, `draw_elevated_card_scaled`), [surfaces.rs](../../../kernel/src/ui/surfaces.rs) (`GlassMaterial`, `BACKDROP_SOLID_RGBA`, `draw_liquid_glass_rect`, `capture_and_blur_quarter_backdrop`), [motion.rs](../../../kernel/src/ui/motion.rs) (`SpringPool`, `step_with_dirty_at_hz`).
- **Fonts & Boot Identity (`CR-UX-002`):** [font.rs](../../../kernel/src/ui/font.rs), [font_data.rs](../../../kernel/src/ui/font_data.rs) (`2,886` L data), [logo.rs](../../../kernel/src/ui/logo.rs), [logo_data.rs](../../../kernel/src/ui/logo_data.rs) (`14,633` L data), [boot_animation.rs](../../../kernel/src/ui/boot_animation.rs).
- **Shell Engine (`kernel/src/ui/shell/`):** [shell.rs](../../../kernel/src/ui/shell.rs) (`TransitionSurface` translated scroll path + `render_shell_frame`), [state.rs](../../../kernel/src/ui/shell/state.rs) (`IndosShellState`, `tick_scroll_physics`), [types.rs](../../../kernel/src/ui/shell/types.rs) (`ShellScreen`, `UiAction`, `contains_padded`), [input.rs](../../../kernel/src/ui/shell/input.rs) (`handle_pointer_input`), [widgets.rs](../../../kernel/src/ui/shell/widgets.rs), [actions.rs](../../../kernel/src/ui/shell/actions.rs) (`43` L router + `actions_{guards,system,connectivity,apps,comms,media}.rs`), [layout.rs](../../../kernel/src/ui/shell/layout.rs) (`298` L router + `layout_{core,settings,system,apps,comms,apps_media}.rs`), and `render_{apps,apps_media,calendar_contacts,companion,diagnostics,home,home_living,settings,system}.rs`.
- **Security, A11y & Core Models:** [security.rs](../../../kernel/src/ui/security.rs) (`UiSecurityHooks`), [a11y.rs](../../../kernel/src/ui/a11y.rs) (`SemanticTree`, `MagnifierViewport`), [notifications.rs](../../../kernel/src/ui/notifications.rs) (`AisSafetyMode`), [app_runtime.rs](../../../kernel/src/ui/app_runtime.rs) (`AppRuntimeEngine`), [settings_store.rs](../../../kernel/src/ui/settings_store.rs), plus per-app models (`alarm`, `audio_service`, `battery`, `calculator`, `calendar`, `camera`, `clock`, `companion`, `connectivity`, `contacts`, `location`, `messages`, `music`, `phone`, `screenshot`, `store`).

## Dependencies & Hard Invariants
- **Zero Unsafe & Zero Heap (`Rule N-04` / `INV-COMP-002`):** `#![forbid(unsafe_code)]` on `kernel/src/ui/`; every UI render path file MUST remain registered in `RENDER_FAST_PATH_FILES` inside [ci/check_perf_budget.py](../../../ci/check_perf_budget.py).
- **Security Inversion (`DEBT-03`):** Never import `consent`/`policy`/`audit` directly from `ui/`; route through `UiSecurityHooks`.

## Tests & Verification
- **Tier 1:** `python3 ci/check_perf_budget.py`, leaf unit tests (`clock`, `calculator`, `calendar`, `contacts`, `a11y`, `font`, `logo`, `boot_animation`, `motion`, `connectivity`, `settings_store`).
- **Tier 2:** `rustc --edition 2021 --test tools/emulator_ui_test.rs -o /tmp/t_ui && /tmp/t_ui`, `tools/security_spine_ui_test.rs`, `python3 ci/verify_g8.py`.

## Hardware Status & Known Limitations
- **Verified:** Host + QEMU (`SP-119`, `SP-143`, `SP-158`, `emulator_ui_test` `151/151`, `security_spine_ui_test` `60/60`); pre-split UI exercised on Moto G60 (`2026-11-28`).
- **Known Limitations:** EL0 `userspace/ux` parity on `hanoip` remains pending (`DEBT-01` HW side); `render_settings.rs` (`1,656` L) & `render_apps_media.rs` (`1,517` L) remain coherent multi-card renderers under `1,700` L.

## Related Documents
- [INDOS_UX_DESIGN_SYSTEM.md](../../../INDOS_UX_DESIGN_SYSTEM.md)
- [CR-UX-002-boot-identity.md](../../DECISIONS/CR-UX-002-boot-identity.md)
- [FRAMEBUFFER_COMPATIBILITY_REPORT.md](../FRAMEBUFFER_COMPATIBILITY_REPORT.md)
- [BOOT_ASSET_MEMORY_REPORT.md](../BOOT_ASSET_MEMORY_REPORT.md)
