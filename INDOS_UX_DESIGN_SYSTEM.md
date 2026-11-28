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

### 2.1 Color Palettes (`LightCrisp` Default Warm Ivory, `IndigoDark` Bible App. A, `OledBlack`, `AmberNight`)

> **Bible Reconciliation Note:** While Bible Appendix A (`INV-TOK-001`) specified dark tokens (`#0E0F14` / `#16181F` / `#7C6CFF`), Founder visual refinement (`UX-01`, commit `f88cc90`) established **`LightCrisp` (`Warm Ivory Light`)** as the default IndOS presentation while retaining Appendix A exact values in `IndigoDark` (implemented in `kernel/src/ui/tokens.rs`).

| Semantic Token | `LightCrisp` (Warm Ivory Default) | `IndigoDark` (Bible App. A Dark) | `OledBlack` (Zero-Glow Dark) | Role & Contrast Target |
|---|---|---|---|---|
| `base0` | `#F7F5F0` | `#0E0F14` | `#000000` | Root canvas background |
| `base1` | `#FFFFFF` | `#16181F` | `#0C0E14` | Primary card / system bar surface |
| `surface_alt` | `#EFECE4` | `#1E212B` | `#151822` | Secondary / nested / pressed card surface |
| `border_subtle` | `#E5E1D8` | `#2E3342` | `#2A2F3D` | Unfocused hairline borders (`1–2 px`) |
| `border_focus` | `#3E34A8` | `#7C6CFF` | `#8F82FF` | Active/focused/switch-selected outline |
| `accent` | `#3B3299` | `#7C6CFF` | `#8F82FF` | Primary CTA, active indicator, launcher highlight |
| `accent_soft` | `#E9E6FC` | `#24213D` | `#1F1B3A` | Pressed / selected tint (`rgba(124,108,255,0.16)` opaque eq.) |
| `text0` | `#101218` | `#F2F3F7` | `#FFFFFF` | Primary text (`>= 11:1` contrast vs `base0`/`base1`) |
| `text1` | `#4B5263` | `#9BA0AE` | `#B0B6C6` | Secondary labels / captions (`>= 5.2:1` vs `base1`) |
| `ok` | `#0E7C56` | `#4CD9A6` | `#52E5B0` | Verified / operational / confirmation |
| `warn` | `#9C6200` | `#F2B84B` | `#FFC857` | Caution / RAM-session notice / advisory |
| `alert` | `#C62828` | `#FF6B6B` | `#FF7A7A` | Error / destructive / deny (`consent` negative) |
| `disabled_fg` | `#8C93A4` | `#5F6575` | `#585E6E` | Unavailable hardware control label |

*Note on Alpha / Blur Degradation (`Appendix A.2`):*  
Under `TOK-BLUR-1..3`, CPU software rendering substitutes pre-blended translucent-equivalent surface fills (`base1` / `surface_alt` / `accent_soft`) paired with `border_subtle` / `border_focus` (`1–2 px`). Drop shadows are prohibited in `Ind Surface v2`.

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

### 7.2 Motion Budget (`220 ms`, CPU SW-Feasible)
Per Bible Appendix A.5 (`TOK-MOTION-DURATION-MS = 220`, `cubic-bezier(0.16, 1, 0.3, 1)` ease-out-expo):
- Avoid per-frame full-screen bitmap slides that exceed `8.33 ms` over uncached DRAM. Instead use **lightweight compositor transition steps** (`4–6` discrete header/accent sweep & dirty-rect border/card highlight ticks over `<= 220 ms`, toggleable off under **Reduced Motion** accessibility mode).

---

## 8. Accessibility & Safety Standards

- **Minimum Touch Target Size:** Every interactive element MUST be at least `64 × 64 px` (Status Bar tap zone) and primary buttons/tiles `>= 88 px` high × `>= 180 px` wide (`>= 12 mm × 24 mm` physically on 6.8" panel) with `>= 12 px` non-overlapping gutters.
- **Contrast Minimums:** Primary text `text0` on `base0`/`base1` exceeds `10:1`; secondary text `text1` exceeds `4.5:1` in every built-in theme (`IndigoDark`, `LightCrisp`, `OledBlack`, `AmberNight`).
- **Switch / Hardware Key Parity:** Preserves `K58` short-press focus stepping (`FocusRing` rendered clearly around focused `UiTarget` index) and `K58` long-press activation.
- **Safety:** Zero ambient overlays may obscure Consent/Security actions (`INV-COMP-003`). Hardware-critical diagnostics and touch test remain 1-tap accessible from Home and App Launcher.
