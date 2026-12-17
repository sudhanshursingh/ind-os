# IND OS — Visual & Interaction Design System (`INDOS-UX-001`)

**Document ID:** `INDOS-UX-DESIGN-SYS-001`  
**Target Panel:** `1080 × 2460` IPS LCD (`6.8"` class, ~`395 ppi` / `~2.5×` density scale), CPU Software Rendered (`PEN-004`)  
**Governing Standards:** [Ind_OS_Development_Bible_v1.0.0.0.md](file:///Users/dhan/IndOS/Ind_OS_Development_Bible_v1.0.0.0.md) Appendix A (`INV-TOK-001`), §8.14–8.20 (`Ind Surface v2`), [userspace/ux/src/polish.rs](file:///Users/dhan/IndOS/userspace/ux/src/polish.rs), [userspace/ux/src/shell_hw.rs](file:///Users/dhan/IndOS/userspace/ux/src/shell_hw.rs)

---

## 1. Design Philosophy

Ind OS is a **sovereign, calm, tactile, truthful** mobile operating system:
1. **Intentional hierarchy:** Every screen answers *"Where am I?", "What can I do here?", and "What is real right now?"* in one glance.
2. **Clarity over decoration:** Because Moto G60 currently renders via CPU onto Normal Non-Cacheable DRAM, depth is expressed through crisp tonal elevation, `1–2 px` structural borders, restrained accent emphasis, and generous spacing rather than blurry drop shadows or heavy transparency passes.
3. **Honest hardware state:** Controls communicate real device/OS state (`ACTIVE`, `OFF`, `RAM-ONLY`, or `UNAVAILABLE`) — never decorative sliders or simulated toggles.

---

## 2. Normative Design Tokens (`INV-TOK-001`)

All rendered UI colors MUST originate from a `ThemePalette` implementing these semantic roles. Ad-hoc literal hex values inside screen code violate `INV-TOK-001`.

### 2.1 Color Palettes (`MidnightZero` Official Default, `DaylightCrisp`, `OledObsidian`, `AmberNight`)

> **Bible Reconciliation Note ([CR-UX-002](file:///Users/dhan/IndOS/docs/DECISIONS/CR-UX-002-boot-identity.md)):** Following ratification of Ind OS's permanent **"From Zero to Infinity"** boot identity, **`MidnightZero` (`Zero Midnight`, `#080D1A`)** is the official default Ind OS presentation for seamless boot-to-shell continuity, paired with `DaylightCrisp`, `OledObsidian`, and `AmberNight` in [tokens.rs](file:///Users/dhan/IndOS/kernel/src/ui/tokens.rs).

| Semantic Token | `MidnightZero` (Official Default) | `DaylightCrisp` (Light) | `OledObsidian` (OLED) | Role & Contrast Target |
|---|---|---|---|---|
| `base0` | `#080D1A` | `#F4F7FB` | `#000000` | Root canvas & Boot Act 5 continuity |
| `base1` | `#0F172A` | `#FFFFFF` | `#0A0F1D` | Primary card / system bar / dock surface |
| `surface_alt` | `#162038` | `#E6EEF8` | `#111A30` | Secondary / keycap / pressed base surface |
| `border_subtle` | `#1E2D4A` | `#CBD8E8` | `#1C2A45` | `1–2 px` crisp architectural borders |
| `border_focus` | `#22D3EE` | `#2563EB` | `#22D3EE` | Origin Cyan / Electric Blue focus ring |
| `accent` | `#2563EB` | `#2563EB` | `#2563EB` | Primary CTA, active indicator, launcher highlight |
| `accent_soft` | `#15284D` | `#DBEAFE` | `#122347` | Selected / pressed tint |
| `cyan` | `#22D3EE` | `#0891B2` | `#22D3EE` | Live sensor/boot origin accent |
| `saffron` | `#F97316` | `#EA580C` | `#F97316` | Warm infinity orange secondary highlight |
| `gold` | `#FBBF24` | `#D97706` | `#FBBF24` | Warm gold badge & advisory highlight |
| `text0` | `#FFFFFF` | `#080D1A` | `#FFFFFF` | Primary text (`>= 16:1` contrast vs `base0`/`base1`) |
| `text1` | `#94A3B8` | `#475569` | `#A1AFC4` | Secondary labels / captions (`>= 6.0:1` vs `base1`) |
| `ok` | `#10B981` | `#059669` | `#34D399` | Emerald turn: verified / operational / confirm |
| `warn` | `#FBBF24` | `#D97706` | `#FBBF24` | Caution / RAM-session notice / pending |
| `alert` | `#F43F5E` | `#E11D48` | `#FB7185` | Error / destructive / AIS kill switch |
| `disabled_fg` | `#475569` | `#94A3B8` | `#526075` | Unavailable hardware control label |

*Note on Elevation (`Appendix A.2`):*  
Depth is expressed through layered midnight surfaces (`#080D1A` → `#0F172A` → `#162038`), `1 px` `border_subtle` hairlines, and crisp `#22D3EE`/`#2563EB` focus rings — eliminating offset drop shadows.

---

## 3. Layout Grid & Hardware Screen Zones

The `1080 × 2460` display uses a strict 3-zone structure ([shell_hw.rs](file:///Users/dhan/IndOS/userspace/ux/src/shell_hw.rs), Bible §8.15 `INV-SHELL-HW-003`):

```
y = 0     .. 63    [  64 px]  ZONE 1: SYSTEM STATUS BAR (Clock/Uptime, Touch State, Theme/Locale badge, Guard pill)
y = 64    .. 2331  [2268 px]  ZONE 2: MAIN CONTENT CANVAS (Scroll/Paged App/Shell Surface + Header Strip)
y = 2332  .. 2459  [ 128 px]  ZONE 3: PERSISTENT NAVIGATION BAR (Back < , Home Pill, Launcher / Switcher Grid)
```

### 3.1 Spacing & Radii (`TOK-SPACE-U = 4 px`)
- **Base grid step:** `4 px` (`8, 12, 16, 20, 24, 32, 48, 64 px` multiples)
- **Horizontal outer margin:** `24 px` left & right (`content_width = 1032 px`)
- **Card / grid gutter:** `12 px` or `16 px` (`2-column width = (1032 - 16) / 2 = 508 px`)
- **Bento grid module (`DEF-UX-003`):** `260 px` vertical modular rhythm
- **Corner treatment (`TOK-RADIUS-*`):** `8 px` badges/chips, `16 px` standard cards/buttons, `24 px` Bento hero tiles & sheets (rendered cleanly via pixel-clipped corners on CPU SW rasterizer without jaggies).

---

## 4. Typography Hierarchy

On `1080 × 2460` (~`2.5×` density factor), the CPU SW bitmap font engine renders crisp integer-scaled glyphs with `>= 4 px` tracking and generous line height (`1.4×` glyph height):

| Token | Bible Ref | Physical Pixel Box (`Scale × 8×16`) | Visual Use |
|---|---|---|---|
| `H1` / Hero | `TOK-TYPE-H1 (36sp)` | `Scale 4` (`32 × 64 px`) or `Scale 5` (`40 × 80 px`) | Brand header / lock or hero focal metric |
| `H2` / Screen Title | `TOK-TYPE-H2 (28sp)` | `Scale 3` (`24 × 48 px`) | Screen header title, prominent tile headers |
| `H3` / Section | `TOK-TYPE-H3 (22sp)` | `Scale 3` (`24 × 48 px`) bold-weight or `Scale 2` (`16 × 32 px`) accent | Section headers, primary card titles |
| `B1 / B2` Body | `TOK-TYPE-B1/B2 (16–18sp)` | `Scale 2` (`16 × 32 px`) with `+1x` scaling option for Large Text mode | Interactive labels, settings rows, descriptions |
| `S1 / S2` Caption | `TOK-TYPE-S1/S2 (12–14sp)` | `Scale 2` (`16 × 32 px`) muted (`text1`) or `Scale 1` (`8 × 16 px`) only for ultra-dense raw hex telemetry | Status bar metadata, secondary subtitles, diagnostics |

*Accessibility Scale Rule:* Minimum readable interactive button label on `hanoip` MUST be `Scale 2` (`16 × 32 px`) or larger; `Scale 1` (`8 × 16 px`) is restricted strictly to high-density diagnostic dump tables so physical finger users never strain to read primary controls.

---

## 5. Iconography & Primitive Library

Because kernel binaries contain zero external assets (`Rule N-01`), UI icons are rendered from deterministic **pixel vector primitives** (`draw_icon_*`) inside `kernel/src/ui/components.rs`:
- **Navigation icons (`36×36 px` crisp stroke in `64+ px` hit target):** Left Chevron (`Back`), Rounded Home House/Pill (`Home`), `3×3` Dot Grid (`App Launcher`), Close `X` (`Dismiss`), Gear/Sliders (`Settings`).
- **System / Status icons (`24×24 px` in `64 px` Status Bar):** Touch Shield/Finger status dot, Theme Sun/Moon, Hardware Lock/Read-Only UFS shield (`RO`).
- **App Launcher glyphs (`48×48 px` inside `220+ px` tiles):** Sliders (`Quick Settings`), Gear (`Settings`), Info `i` (`About IndOS`), Pulse/Chip (`HW Diagnostics`), Color Bars (`Display Test`), Crosshair/Wave (`Touch Test`).

---

## 6. Component Specifications

### 6.1 Buttons & Interactive Roles
| Role | Fill / Surface | Border | Label Color | Touch Target Min |
|---|---|---|---|---|
| `Primary` | `accent` | `2 px` `accent` | High-contrast white / `base0` | `>= 96 px` H (`>= 180 px` W) |
| `Secondary` | `base1` (`surface_alt` on press) | `2 px` `border_subtle` (`border_focus` on press) | `text0` | `>= 88 px` H |
| `Chip / Segmented` | `base1` (`accent_soft` active) | `2 px` `border_subtle` (`accent` active) | `text0` / `accent` | `>= 72 px` H |
| `Destructive` | `base1` (`surface_alt` on press) | `2 px` `alert` | `alert` | `>= 88 px` H |
| `Unavailable` | `base0` / `base1` muted | `1 px` `border_subtle` | `disabled_fg` + `UNAVAILABLE` tag | Non-triggering (shows honest reason toast on tap) |

### 6.2 Cards & Surfaces
- Standard Card: `base1` fill, `2 px` `border_subtle` (or `border_focus` on press), `24 px` internal horizontal/vertical padding, optional `6 px` left status accent stripe (`ok`, `warn`, `accent`, or `alert`).
- List / Settings Row: Full-width `1032 × 112 px` (`>= 96 px` min height), left primary title (`B1`) + optional single-line factual subtitle (`S2` `text1`), right value pill or chevron `>`.

### 6.3 Dialogs, Modals & Consent Overlay (`INV-COMP-003`)
- Modal/Consent dialogs render above Zone 2 & Zone 3 with dim backdrop (`#050608` / darkened mask), centered card (`960 px` max width), explicit `border_focus` or `alert` top bar (`PlaneId::HardwareIsolated` visual parity), non-bypassable hit interception (taps outside cannot click underlying tiles), and dual equal-prominence explicit actions (`Cancel/Deny` `#FF6B6B` vs `Confirm` `#4CD9A6`).

### 6.4 Status Bar (`y = 0..64`) & Persistent Navigation Bar (`y = 2332..2460`)
- **Status Bar (`64 px`):** Left = IndOS badge + Uptime (`MM:SS`); Center = current screen breadcrumb pill (subtle); Right = Active pointer source (`TOUCH`/`SIM`), Locale pill (`EN`/`HI`/`TA`), Quick-Drawer hint chevron. Tapping the Status Bar opens `QuickSettings` drawer/screen directly.
- **Persistent Navigation Bar (`128 px`, three symmetric `320+ px` wide hit zones across `1080 px`):**
  1. **Left (`x = 24..360`):** `BACK` (`< Back` — pops `nav_stack` to parent, or disabled/subtle on root Home).
  2. **Center (`x = 368..712`):** `HOME` (pill + `Home` label — clears sub-stack cleanly to Home, also doubles as swipe-up target).
  3. **Right (`x = 720..1056`):** `APPS` (`All Apps` / `Launcher` — opens App Launcher directly from anywhere!).

---

## 7. Gestures, Transitions & Touch Feedback

### 7.1 Pointer Capture & Press Feedback (`UX-01` Immediate)
- **Down:** Hits top-most interactive `UiTarget` matching `(x, y)` -> records `captured_target_id`, draws immediate **pressed surface (`accent_soft` + `3 px` `border_focus` outline)** + pointer touch ring (`28 px` halo in `accent` / `ok`), triggers dirty-region redraw (`target rect` + previous/new cursor rect) so physical response occurs within 1 frame.
- **Move inside target:** Keeps capture and pressed visual state active.
- **Move outside target (beyond `16 px` slop) / Drag gesture:** Cancels button tap capture cleanly (`DRAG CANCELLED`) OR recognizes directional swipe:
  - **Bottom Nav Zone / Lower Edge Swipe-Up (`dy < -90 px`):** Navigates to `AppLauncher` (when on `Home`) or `Home` (when inside a sub-screen).
  - **Top Status Zone Swipe-Down (`y_start < 120`, `dy > 90 px`):** Opens `QuickSettings`.
  - **Left Screen Edge Swipe-Right (`x_start < 56`, `dx > 90 px`):** Triggers `NavBack` (`AppBackStack` pop) with immediate status indicator!
- **Up inside captured target:** Executes target action and renders concise transition pulse / visual tick (`220 ms` / brief status banner update).

### 7.2 Fixed-Timestep Spring Motion Engine (`kernel/src/ui/motion.rs`)
Living Interface 2026 replaces discrete snap cuts with a **zero-heap, fixed-timestep Q8 fixed-point spring solver** (`MotionState` in [motion.rs](file:///Users/dhan/IndOS/kernel/src/ui/motion.rs)):
- **32 static spring slots (`Q8` fixed point):** Screen enter/exit translation & scale (`screen_x`, `screen_y`, `screen_scale`, `screen_fade`), scrim/backdrop dim, Quick Panel drag offset, toggle thumb progress, slider track progress, staggered card entrance, active-touch press scale (`0.96x` via `apply_press_scale`), and Camera viewfinder optical focus reticle (`reticle_pos_px`).
- **Velocity Continuity:** Active pointer drags (`input.rs`, `state.rs`) feed release velocity into the spring solver on finger up; interrupting an ongoing animation retargets in-flight without snapping back.
- **Reduce Motion Parity:** When Accessibility -> Reduce Motion is enabled, spatial translations/scales swap cleanly to a deterministic `120 ms` cross-fade.

---

## 8. Accessibility & Safety Standards

- **Minimum Touch Target Size:** Every interactive element MUST be at least `64 × 64 px` (Status Bar tap zone) and primary buttons/tiles `>= 88 px` high × `>= 180 px` wide (`>= 12 mm × 24 mm` physically on 6.8" panel) with `>= 12 px` non-overlapping gutters.
- **Contrast Minimums:** Integer WCAG 2.1 contrast calculation (`contrast_ratio_x100` in [surfaces.rs](file:///Users/dhan/IndOS/kernel/src/ui/surfaces.rs)): primary text `text0` on `base0`/`base1` exceeds `10:1` (`21.00:1` white-on-black); secondary text `text1` exceeds `4.5:1` across built-in themes.
- **Switch / Hardware Key Parity:** Preserves `K58` short-press focus stepping (`FocusRing` rendered clearly around focused `UiTarget` index) and `K58` long-press activation.
- **Safety:** Zero ambient overlays may obscure Consent/Security actions (`INV-COMP-003`). Hardware-critical diagnostics and touch test remain 1-tap accessible from Home and App Launcher.

---

## 9. Living Interface 2026 Architecture (ILE-01 / Phases A–D)

### 9.1 Liquid Glass Surfaces (`kernel/src/ui/surfaces.rs`)
- **Static Quarter-Resolution Backdrop (`BACKDROP_SLAB`):** Zero-heap quarter-res backdrop buffer (`WIDTH/4 × HEIGHT/4`) captured and box-blurred behind translucent chrome, using `4 px` horizontal block sampling in interior card fills for predictable CPU SW frame times. Skipped cleanly when `surf.is_clipped()` is active so partial dirty-region redraws remain pixel-identical to full frames.
- **Materials (`GlassMaterial`):** `bar` (frosted status & nav bars), `card` (app tiles, Glance, Settings groups), `sheet` (edge-back pills & motion overlays), and `overlay` (Quick Panel & modal scrims), each rendered with `1 px` top specular hairline and optional drag refraction shift.
- **Edge-to-Edge Under-Chrome Scrolling:** Settings scrolls vertically (`-ui.settings_scroll_y`) across `y = 2..HANOIP_HEIGHT` underneath translucent Status and Nav bars using `TransitionSurface` clipping and `layout_targets_unscrolled` separation, preventing scrolled content from double-shifting.

### 9.2 Home Declutter & Search-First Launcher
- **Home Canvas (`kernel/src/ui/shell/layout_core.rs`, `render_home_living.rs`):** Strictly **6 interactive targets** in Zone 2 — 1 adaptive **Live Glance** card (priority: Now Playing → Today Schedule → Notifications → Upcoming Alarm → Companion), a **2×2 Quick Action** grid (`Phone`, `Messages`, `Camera`, `Settings`), and 1 bottom **Search & App Library** capsule — anchored around the Hero clock/day-part animated sky gradient and the unaltered canonical Ind OS infinity emblem (`logo.rs`).
- **Search-First Launcher:** Navigating to `ShellScreen::AppLauncher` opens with `launcher_search_open = true`, immediate search focus, category chips (`All`, `Everyday`, `System`, `Utilities`), 19 crisp app tiles, and non-overlapping docked keyboard tray.

### 9.3 Screen-by-Screen Living Contracts & Hardware Honesty
- **Rule:** Static "Standby / Unavailable" text dumps are forbidden as terminal UI. Missing sensors or unprobed radios render purposeful visual geometry plus an explicit single-tap probe/recovery control, without misreporting offline hardware as live:
  - **Music (`render_apps_media.rs`):** Spinning orbital vinyl ring + real mixed-PCM stereo spectrum bars (`draw_waveform_bars`) + `draw_liquid_slider` scrub bar.
  - **Camera (`render_apps_media.rs`):** Touch-following optical focus reticle (`reticle_pos_px`), shutter pulse ring, and gentle optical scan beam paired with honest `"Optical Pipeline Ready"` / `"Sensor Hardware Not Connected"` copy + `Refresh` probe.
  - **Phone & Messages:** Signal strength indicator, active-call waveform (`in_call`), press-scaled keypad (`0.96×`), and clean offline dialer/draft messaging.
  - **Ind Store:** Procedural package artwork (`draw_store_package_artwork`), loading skeleton shimmer, and install progress arc tied to `pending_store_install`.
  - **Lock Screen & Companion (`render_system.rs`, `render_companion.rs`):** Drag-linked lock clock parallax, unaltered canonical brand logo, rule-based intent execution pill + response typing indicator, and explicit opt-in privacy/AIS kill-switch controls.

### 9.4 Physical Bring-Up & Realtime Status Integration (`P0–P5`, `hanoip_hw`)
- **Double-Buffered VSync Scanout (`display_panel.rs`, `hanoip_display/*`):** Cached composition shadow buffer (coherent DMA or upper `cont_splash` slice strictly below `ramoops`) with bounded MDSS VBlank synchronization, `12`-spring cap + `60 fps` motion throttling (`motion.rs`), and diffed `DirtyRect::STATUS_BAR` updates (no `1 Hz` unconditional full-screen redraws).
- **Touch Precision & Debug Overlay (`input.rs`, `shell.rs`, `render_system.rs`):** `CURVED_EDGE_DEADBAND_PX = 12` prevents palm/edge taps from capturing targets while preserving edge-back swipes; bounded 8-report SPI burst draining coalesces `Move` frames cleanly; `TouchTest` & USB `TOUCH_DBG` toggle target hit-box & crosshair overlays (`touch_debug_overlay`).
- **Realtime Constant Status Bar (`components.rs`, `shell.rs`):** Deterministic right-to-left wing outside punch-hole cutout `460..620` renders `AIS`/`LOC` pills, Wi-Fi, Bluetooth, static SIM outline + `0..=4` signal bars + `"4G"`, and static battery `%` pill with charging bolt (`StatusBarData`), while `render_phone_app` (`render_apps_media.rs`) drops the duplicated SIM/bars card.
- **Diagnostics & Cross-Cutting Telemetry (`ramoops.rs`, `render_diagnostics.rs`, `render_system.rs`):** Persistent `ramoops` DRAM carveout + lock-free `ProcPerfCounters` surface frame timing, touch Hz, warm-reboot `last_kmsg` tail, and QMI DMS IMEI in Diagnostics / About Device.

