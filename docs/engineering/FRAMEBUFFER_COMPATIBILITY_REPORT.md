# Ind OS Framebuffer Compatibility Report (Moto G60 `hanoip` & QEMU `virt`)

**Report ID:** `INDOS-FB-COMPAT-001`  
**Date:** 2026-12-05  
**Target Hardware:** Motorola Moto G60 4G (`hanoip`, Qualcomm SM7150 / Snapdragon 732G)  
**Secondary Target:** ARM64 QEMU `virt` (`qemu-virt`)

---

## 1. Inspected Boot & Display Ownership Findings

1. **Early Boot Ownership (`kernel/src/arch/aarch64/boot.s` -> `kernel/src/main.rs`):**
   - Motorola ABL initializes the display panel, MDSS/MDP, and DSI0 Video Mode pipeline prior to jumping to IndK `_start` (`0x8008_0000`) in EL2/EL1 with MMU disabled.
   - `platform_early_init()` ([kernel/src/main.rs](file:///Users/dhan/IndOS/kernel/src/main.rs#L49-L64)) executes first on `hanoip` with MMU disabled, immediately calls `qcom_watchdog::early_disable_physical()` (`0x17C1_0000`, disarming ABL's ~5s APCS hardware watchdog), and calls `hanoip_display::paint_indos_hardware_splash()` via physical identity pointers (`phys_to_kernel_ptr` in [page_table.rs](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs#L85-L93)).
   - After `verification::run_early_bootstrap()` activates dual-granule MMU (`16 KiB` TTBR1_EL1 kernel + `4 KiB` TTBR0_EL1 user) and `transition_to_higher_half()` jumps to `kernel_main_higher_half()`, `hanoip` activates GICv3 NS Group 1 + `CNTPCT_EL0` timer PPI and enters `hanoip_display::run_interactive_display_loop()`.
2. **Earliest Safe & Reliable Rendering Points:**
   - **Static Initial Takeover (MMU OFF, `t ≈ 0 ms`):** `platform_early_init()` after `qcom_watchdog::early_disable_physical()`. Safe ONLY for bounded static framebuffer fills inside `0x9C00_0000..` without heap allocation or interrupt reliance.
   - **Animated 30 FPS Rendering (MMU ON, `t >= higher-half`):** Inside `kernel_main_higher_half()` -> `run_interactive_display_loop()` after `CNTPCT_EL0`/`CNTFRQ_EL0` pacing and TTBR1 `Normal NC` mappings are active.

---

## 2. Verified Framebuffer Geometry, Format & Memory Aperture

| Parameter | Verified Value | Source Evidence |
|---|---|---|
| **Panel & DDIC** | Tianma 6.78" `ILI7807S` TDDI IPS LCD, `mdss_dsi_ctrl0 @ 0x0AE9_4000` (DSI Video Mode) | [display_panel.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/display_panel.rs#L1-L18), [MOTO_G60_BACKLIGHT_SPEC.md](file:///Users/dhan/IndOS/docs/architecture/MOTO_G60_BACKLIGHT_SPEC.md#L10-L14) |
| **Resolution & Orientation** | `1080 × 2460` Portrait (`width = 1080`, `height = 2460`) | [hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs#L9-L10) |
| **Pixel Format** | `32 bpp` `0xAARRGGBB` `u32` (little-endian `[B, G, R, A]`) | [hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs#L13-L21), [components.rs](file:///Users/dhan/IndOS/kernel/src/ui/components.rs#L35-L44) |
| **Stride & Frame Size** | `1080` pixels = `4,320` bytes/row; `10,627,200` bytes (`0x00A2_2800`, `~10.135 MiB`) per buffer | [syscall/mod.rs](file:///Users/dhan/IndOS/kernel/src/syscall/mod.rs#L613-L623) |
| **Primary FB Address** | `0x9C00_0000` (`HANOIP_SPLASH_FB_PRIMARY`) | [hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs#L7), [hanoip.dts](file:///Users/dhan/IndOS/tools/hanoip_assets/hanoip.dts#L13651-L13654) |
| **Secondary FB Address** | `0x9D00_0000` (`HANOIP_SPLASH_FB_SECONDARY`) | [hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs#L8) |
| **TTBR1 MMU Mapping** | `0x9C00_0000..0x9E00_0000` (`32 MiB`) mapped `PTE_ATTR_NORMAL_NC` (`FRAMEBUFFER_BLOCK_32M`), `PXN | UXN`, excluded from `PageFrameAllocator` | [layout.rs](file:///Users/dhan/IndOS/kernel/src/mm/layout.rs#L53-L54), [page_table.rs](file:///Users/dhan/IndOS/kernel/src/mm/page_table.rs#L559-L590) |
| **Camera Cutout Zone** | Center punch-hole `x = 460..620`, `y = 0..64` | [tokens.rs](file:///Users/dhan/IndOS/kernel/src/ui/tokens.rs#L20-L21) |

---

## 3. Compatibility Findings & Architectural Mitigations

1. **`NORMAL_NC` Uncached Bandwidth Constraint:**
   - Because `0x9C00_0000..0x9E00_0000` is mapped Normal Non-Cacheable, every read/write bypasses L1/L2 D-cache. Full-screen writes across both primary and secondary buffers write `21.25 MB` per frame (`~637 MB/s` at 30 FPS).
   - **Mitigation:** Clear the screen to `#080D1A` **once** upon boot entry; render subsequent animation frames strictly within bounded dirty rectangles (`Act 1..2`: moving dot box `<= 140 × 360 px`; `Act 3..4`: logo box `480 × 380 px`; `Act 5`: wordmark box `320 × 96 px`) using write-only contiguous horizontal span operations (`row_slice.fill` / `copy_from_slice`) with **zero framebuffer reads**.
2. **Secondary Buffer (`0x9D00_0000`) & `hanoip.dts` `cont_splash_region` Boundary Observation:**
   - `tools/hanoip_assets/hanoip.dts` reserves `cont_splash_region@9c000000` (`0x170_0000` bytes -> `0x9C00_0000..0x9D70_0000`, `23 MiB`) followed by `dfps_data_region@9d700000` (`1 MiB`). A `10.135 MiB` frame at `0x9D00_0000` extends to `0x9DA2_2800` (inside the kernel's `32 MiB` `NORMAL_NC` aperture and safe against `no-map` holes, though past `cont_splash_region`'s nominal `23 MiB` limit).
   - **Mitigation:** Preserve existing dual-buffer mirror compatibility (`[HANOIP_SPLASH_FB_PRIMARY, HANOIP_SPLASH_FB_SECONDARY]`) while strictly enforcing `HardwareScreenPainter` width/height bounds (`x < 1080`, `y < 2460`) and clipping so no write ever escapes the framebuffer rectangle. Furthermore, never flip MDSS CTL/SSPP registers without a dedicated verified MDP driver (`display_panel.rs` remains read-only).
3. **QEMU `virt` Display Limitation:**
   - `tools/run_qemu.sh` launches QEMU `virt` headless (`-nographic`) using PL011 serial (`0x0900_0000`). No VirtIO-GPU or `ramfb` scanout device is currently implemented in `qemu_virt.rs` (`SYS_FB_INFO` on non-`hanoip` reports `phys_base: 0`).
   - **Mitigation:** Validate the pure `kernel/src/ui/` boot animation engine, bounds safety, and pixel output deterministically on host via `HardwareScreenPainter::from_host_buffer` (`tools/emulator_ui_test.rs` + `userspace/ux` unit tests) and in the interactive `simulator/` (`1080 × 2460` model), while explicitly documenting the QEMU headless graphics limitation.
