# Ind OS Boot Asset Size & Memory Footprint Report — Project: From Zero to Infinity

**Report ID:** `INDOS-ASSET-MEM-001`  
**Date:** 2026-12-05  
**Target Kernel:** `aarch64-indk` (`hanoip` SM7150 & QEMU `virt`)  
**Governing Change Request:** [CR-UX-002-boot-identity.md](file:///Users/dhan/IndOS/docs/DECISIONS/CR-UX-002-boot-identity.md)

---

## 1. Deliverable Source & Vector Asset Sizes

| Asset File | Purpose | Format / Dimensions | Measured File Size |
|---|---|---|---:|
| [indos-logo.svg](file:///Users/dhan/IndOS/assets/branding/indos-logo.svg) | Official scalable full-color symbol | SVG (`480 × 380` viewBox) | `3,311 B` |
| [indos-logo-monochrome.svg](file:///Users/dhan/IndOS/assets/branding/indos-logo-monochrome.svg) | Official single-ink monochrome variant (`currentColor` + fold cutouts) | SVG (`480 × 380` viewBox) | `2,106 B` |
| [indos-logo-lockup.svg](file:///Users/dhan/IndOS/assets/branding/indos-logo-lockup.svg) | Combined symbol + `"Ind OS"` `#FFFFFF` wordmark lockup | SVG (`480 × 480` viewBox) | `2,872 B` |
| [indos-logo-transparent.png](file:///Users/dhan/IndOS/assets/branding/indos-logo-transparent.png) | High-resolution transparent-background export (`alpha = 0` corners) | RGBA8888 PNG (`960 × 760`) | `320,233 B` |

---

## 2. In-Kernel Static `.rodata` & `.text` Footprint (`llvm-nm -S`)

To preserve zero dynamic allocation (`INV-COMP-002`), zero external crates (`Rule N-01`), and zero `unsafe` in `kernel/src/ui/` (`Rule N-04`), the `480 × 380` official logo and `280 × 64` wordmark are encoded in [logo_data.rs](file:///Users/dhan/IndOS/kernel/src/ui/logo_data.rs) as run-length sparse horizontal spans rather than storing `~145` full `1080 × 2460` pre-rendered frames (which would exceed `1.5 GiB` uncompressed).

### A. Static `.rodata` Symbol Breakdown (`kernel/target_hanoip/aarch64-unknown-none/debug/indk`)

| Symbol | Element Count / Layout | Measured ELF Size |
|---|---|---:|
| `LOGO_SPANS` | `674` sparse `(y: u16, x: u16, len: u16, offset: u32)` structs | `8,088 B` (`0x1F98`) |
| `LOGO_ROW_SPAN_BOUNDS` | `380` `(u16, u16)` row index pairs | `1,520 B` (`0x05F0`) |
| `LOGO_PIXELS_RGBA` | `70,098` active anti-aliased `u32` pixels (`38.43%` sparse coverage of `182,400`) | `280,392 B` (`0x44748`) |
| `LOGO_PIXELS_META` | `70,098` packed `u8` metadata (`arc_t: 6b` + `mono_keep: 2b`) | `70,098 B` (`0x111D2`) |
| `WORDMARK_SPANS` | `239` sparse `"Ind OS"` wordmark spans (`280 × 64`) | `2,868 B` (`0x0B34`) |
| `WORDMARK_ALPHA` | `2,370` anti-aliased alpha `u8` values | `2,370 B` (`0x0942`) |
| **Total Official Identity `.rodata`** | **All logo, reveal metadata, monochrome mask & wordmark tables** | **`365,336 B` (`356.77 KiB`)** |

### B. Compiled Renderer Code Size (`.text`)

| Symbol | Module | Measured ELF Size |
|---|---|---:|
| `draw_indos_logo_native` | [kernel/src/ui/logo.rs](file:///Users/dhan/IndOS/kernel/src/ui/logo.rs) | `1,316 B` (`0x0524`) |
| `draw_indos_logo_scaled` | [kernel/src/ui/logo.rs](file:///Users/dhan/IndOS/kernel/src/ui/logo.rs) | `1,864 B` (`0x0748`) |
| `draw_indos_wordmark` | [kernel/src/ui/logo.rs](file:///Users/dhan/IndOS/kernel/src/ui/logo.rs) | `828 B` (`0x033C`) |
| `render_boot_frame` | [kernel/src/ui/boot_animation.rs](file:///Users/dhan/IndOS/kernel/src/ui/boot_animation.rs) | `1,756 B` (`0x06DC`) |

---

## 3. Compiled Kernel & Boot Image Fit Against SM7150 Constraints

| Artifact / Section | Measured Size | Budget / Ceiling | Headroom Status |
|---|---:|---:|---|
| `target/indk-hanoip.bin` | `1,802,240 B` (`1.72 MiB`) | `2,097,152 B` (`boot.s` `.quad 0x200000` header) / `3,670,016 B` DRAM reserve | `OK` (`294,912 B` header headroom; `1,867,776 B` DRAM reserve headroom) |
| `target/indos-hanoip-boot.img` (V2 boot image) | `2,150,400 B` (`2.05 MiB`) | `100,663,296 B` (`boot_a` 96 MiB) / `fastboot boot` DRAM | `OK` |
| `kernel/target/aarch64-unknown-none/debug/indk.bin` (`qemu-virt`) | `1,851,392 B` (`1.77 MiB`) | `2,097,152 B` (`boot.s` header `image_size`) | `OK` (`245,760 B` headroom) |
| `indk` ELF (`hanoip`) via `llvm-size` | `.text = 1,556,220 B`, `.data = 229,376 B`, `.bss = 1,028,304 B` | Contained in `[0x8008_0000 .. 0x8040_0000)` | `OK` |
| Runtime Heap Usage (`alloc` / `Vec` / `Box`) | **`0 B`** | `0 B` (`INV-COMP-002` + `ci/check_perf_budget.py`) | `OK` (`0` heap allocations) |
| Stack Working Set (worst-case scanline buffer) | `<= 2,560 B` (`[u32; 480]` = `1,920 B` + `[bool; 380]` = `380 B` + locals) | `16 KiB+` kernel exception/init stack | `OK` (`100%` bounded) |

---

## 4. `NORMAL_NC` Framebuffer Bandwidth Profile (Five-Act Cycle)

- **Full Clear:** `1` pass on Act 1 entry (`1080 × 2460 × 4 = 10,627,200 B` per framebuffer).
- **Act 1 (`0..700 ms`):** `84 × 84` (`28,224 B` / frame / FB) bounded around `(540, 1230)`.
- **Act 2 (`700..1,450 ms`):** Dynamic bounding box around center-to-dot travel (`<= 310 × 310 px` = `<= 384 KiB` / frame / FB).
- **Act 3 & Act 4 (`1,450..3,900 ms`):** `480 × 380` (`729,600 B` / frame / FB) using `HardwareScreenPainter::blit_row` (`copy_from_slice`) with zero framebuffer read-back.
- **Act 5 (`3,900..4,800 ms`):** Settled logo painted once (`729,600 B`), followed only by `280 × 64` wordmark fade (`71,680 B` / frame / FB).
