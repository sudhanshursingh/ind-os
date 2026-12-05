# Ind OS Boot Animation Storyboard — Project: From Zero to Infinity

**Document ID:** `INDOS-BOOT-STORYBOARD-001`  
**Brand Statement:** *From Zero to Infinity.*  
**Target Panel:** `1080 × 2460` (`32 bpp` ARGB8888, Moto G60 `hanoip` DSI Video Mode)  
**Target Duration:** `4,800 ms` (`4.8 s`) at `~30 FPS` (`33 ms` frame pacing via `CNTPCT_EL0` / `CNTFRQ_EL0`)  
**Canvas Background:** `#080D1A` (`0xFF08_0D1A`)  
**Wordmark:** `Ind OS` in `#FFFFFF` (`0xFFFF_FFFF`)

---

## Visual & Philosophical Arc

> **The dot is the beginning. The symbol is the journey. Infinity is the possibility. Ind OS is the platform.**

The sequence communicates pure mathematical progression from a single origin point ("zero") into an unbroken ribbon uniting the letterforms of `Ind OS` with infinite continuity. It avoids national flags, maps, religious emblems, generic AI brains/robots, particle bursts, bright flashes, and marketing taglines.

---

## Five-Act Timeline

| Act | Name | Time Window | Duration | Keyframe Motion & Color Progression | Kernel / Hardware State |
|---|---|---:|---:|---|---|
| **Act 1** | **ZERO: The Beginning** | `0 – 700 ms` | `700 ms` | Pure `#080D1A` canvas. At `t = 0`, a perfectly circular luminous dot (`r = 12 px`, subtle cyan-blue `#22D3EE` -> `#2563EB` halo out to `r = 24 px`) fades smoothly in at screen center `(540, 1230)` over `220 ms` (`ease-out-expo`), then holds quietly. | Immediate early-boot splash paints `#080D1A` + center Zero dot before MMU activation; higher-half timer (`CNTPCT_EL0`) paces frames while petting APCS WDT. |
| **Act 2** | **THE AWAKENING** | `700 – 1,450 ms` | `750 ms` | Dot travels smoothly upward along a slight cubic-eased arc from `(540, 1230)` to its resting `'i'`-dot coordinates `(400, 1058)` (`t = 700..1,250 ms`), expanding gracefully from `r = 13 px` to `r = 46.5 px` while shedding a restrained fading cyan-blue trail (`6` soft trail echoes). Pauses intentionally at `(400, 1058)` during `1,250..1,450 ms`. | Non-blocking hardware bring-up runs immediately after the cold-boot sequence completes (`hw_initialized`), preserving existing WDT petting and init order without stalling kernel progression. |
| **Act 3** | **THE CREATION** | `1,450 – 3,050 ms` | `1,600 ms` | From the crown point directly beneath the `'i'` dot, the unified ribbon emerges in one continuous parametric stroke (`u ∈ 0..1`):<br>1. `u = 0.00..0.30`: Luminous cyan-blue `'i'` pillar unfurls downward as the `'n'` crest forms.<br>2. `u = 0.08..0.62`: Ribbon sweeps rightward over the `'n'` arch and down the electric-blue diagonal (`#38BDF8 -> #22D3EE -> #2563EB`) into the teal/emerald bottom turn (`#06B6D4 -> #10B981`).<br>3. `u = 0.52..1.00`: Turn wraps seamlessly through lime-gold (`#84CC16 -> #FBBF24`) up the right infinity curve and arches over in warm amber-orange (`#F59E0B -> #F97316 -> #EA580C`) behind the crossover. | Bounded dirty-rect scanline rendering (`x = 300..780, y = 985..1365`) over `NORMAL_NC` framebuffer DRAM; zero heap allocations (`INV-COMP-002`). |
| **Act 4** | **INFINITY: The Expansion** | `3,050 – 3,900 ms` | `850 ms` | The complete silhouette remains rock-steady while a soft traveling highlight pulse along `arc_t` glides smoothly from the `'i'` crown along the diagonal, around the emerald turn, and through the gold/orange loop, conveying continuity without distorting geometry or flashing. | Active frame pacing continues at `~30 FPS` (`33 ms` via `CNTPCT_EL0`); `pet_watchdog()` invoked every frame and delay slice. |
| **Act 5** | **THE ARRIVAL** | `3,900 – 4,800 ms` | `900 ms` | The symbol settles calmly into its final hero position (`y = 985..1365`). Beneath it (`y = 1393..1457`), the clean geometric wordmark **`Ind OS`** (`#FFFFFF`) fades smoothly in (`3,900..4,278 ms`), holds cleanly (`4,278..4,800 ms`), and transitions directly into the Ind OS Shell (`ShellScreen::Home`). | Boot animation exits cleanly at `4,800 ms`; Shell takes ownership of `1080 × 2460` scanout, probes hardware, and begins live `ILI7807S` touch dispatch. |

---

## Coordinate Map on `1080 × 2460` Portrait Panel

- **Screen Center:** `(540, 1230)` (Act 1 origin)
- **Logo Viewport Origin (`480 × 380` asset at `1×`):** `(300, 985)` to `(780, 1365)` (centered horizontally: `(1080 - 480) / 2 = 300`, vertically via `logo_origin_y(2460) = 985`)
- **Final `'i'` Dot Center:** `(400, 1058)`, radius `46.5 px` (diameter `93 px`)
- **Wordmark Box (`Ind OS`, `280 × 64`):** `x = 400..680` (centered at `x = 540`), `y = 1393..1457`
- **Camera Punch-Hole Clearance:** Moto G60 top punch-hole occupies `x = 460..620, y = 0..64`; all boot animation elements remain strictly below `y = 980` (completely clear of status bar / punch hole).
