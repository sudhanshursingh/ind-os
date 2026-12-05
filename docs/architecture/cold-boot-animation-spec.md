# Cold Boot Animation Architecture Specification — Project: From Zero to Infinity

**Document ID:** `INDOS-SPEC-BOOT-ANIM-02` (Supersedes `v1` Silicon/Gaja 2.8s specification)  
**Governing Change Request:** [CR-UX-002-boot-identity.md](file:///Users/dhan/IndOS/docs/DECISIONS/CR-UX-002-boot-identity.md)  
**Storyboard:** [boot-animation-storyboard.md](file:///Users/dhan/IndOS/docs/architecture/boot-animation-storyboard.md)  
**Target Hardware:** Motorola Moto G60 (`hanoip` / Qualcomm SM7150 Snapdragon 732G)  
**Target Panel:** Tianma `ILI7807S` FHD+ (`1080 × 2460`, DSI Video Mode)  
**Scanout Buffers:** ABL continuous splash (`0x9C00_0000` primary / `0x9D00_0000` mirror, mapped `PTE_ATTR_NORMAL_NC`)  
**Memory Constraint:** Zero dynamic heap allocation (`INV-COMP-002`); bounded static `.rodata` asset & stack scratch buffers  
**Target Duration:** `4,800 ms` (`4.8 s`, within the `4–6 s` design envelope) at `~30 FPS` (`33 ms` pacing via `CNTPCT_EL0`)

---

## 1. Chronological Five-Act Architecture

```text
0.00s ──────── 0.70s ──────── 1.45s ──────── 3.05s ──────── 3.90s ──────── 4.80s
 [Act 1: Zero]  [Act 2: Awaken] [Act 3: Creation] [Act 4: Infinity] [Act 5: Arrival -> Shell]
  #080D1A + dot   Upward arc +    Continuous      Traveling ribbon  "Ind OS" wordmark fade-in
  at (540,1230)   trail -> i-dot  stroke reveal    luminance wave   -> transition to Home
```

1. **Act 1 — Zero: The Beginning (`0..700 ms`):** Dark `#080D1A` field with a single circular luminous dot (`r = 12 px`) at screen center `(540, 1230)` with a subtle cyan-blue halo.
2. **Act 2 — The Awakening (`700..1,450 ms`):** Smooth upward cubic-eased arc to the `'i'`-dot anchor `(400, 1058)` with restrained fading light trail and intentional pause (`1,250..1,450 ms`).
3. **Act 3 — The Creation (`1,450..3,050 ms`):** Unified parametric stroke reveal (`arc_t ∈ 0..255`) forming the official Ind OS ribbon from the `'i'` origin through the cyan/electric-blue `'n'` arch and diagonal, emerald/teal lower turn, and warm gold/orange infinity loop.
4. **Act 4 — Infinity: The Expansion (`3,050..3,900 ms`):** Controlled traveling highlight along `arc_t` across the completed mark without distorting geometry.
5. **Act 5 — The Arrival (`3,900..4,800 ms`):** Crisp white (`#FFFFFF`) `"Ind OS"` wordmark fades in beneath the symbol and holds briefly before entering `IndosShellState` (`ShellScreen::Home`).

---

## 2. Kernel & Framebuffer Execution Rules

- **Early Splash Safety (`platform_early_init`):** `hanoip_display::paint_indos_hardware_splash()` retains a clean fallback path and immediately replaces ABL's splash on `#080D1A` with the Act 1 Zero dot (`legacy_paint_indos_hardware_splash` preserved until physical validation passes).
- **Non-Blocking Hardware Initialization:** `probe_display_panel()`, `init_finalized_touch_subsystem()`, `fs::mount_and_restore()`, and wireless probes are never skipped or weakened and run cleanly without exceeding the ~5s APCS hardware watchdog (`pet_watchdog()` invoked every frame and delay slice).
- **Zero-Heap & Zero-Unsafe UI Core (`kernel/src/ui/`):** All animation state machine logic (`BootAnimationEngine`), official logo geometry/palette (`logo.rs`), and pixel-surface rendering live inside `#![forbid(unsafe_code)]`, zero-`alloc` `kernel/src/ui/` and `userspace/ux/src/boot_animation.rs`.
- **Dirty-Rect Bandwidth Discipline:** Full `#080D1A` clear occurs once; Act 1–5 frames render strictly inside bounded dirty rects over `NORMAL_NC` DRAM using contiguous horizontal `u32` span writes.

---

## 3. Invariants

- `INV-ANIM-001`: Cold-boot animation duration targets `4,800 ms` (`4,000..6,000 ms` envelope), never blocking critical kernel initialization or watchdog petting.
- `INV-ANIM-002`: Zero dynamic heap allocation (`extern crate alloc` / `Vec` / `Box` forbidden) in animation state machine and render loop.
- `INV-ANIM-003`: Deterministic state and progress transitions across all 5 acts (`ZeroOrigin`, `Awakening`, `Creation`, `InfinityPulse`, `Arrival`, `Complete`).
- `INV-BRAND-001`: One unified Ind OS symbol (`kernel/src/ui/logo.rs`, `assets/branding/indos-logo.svg`) shared across Boot Screen, Status Bar, About Ind OS, Settings, Launcher, and Lock Screen.
