# Change Request `[CR-UX-002]` — Official Ind OS Boot Identity & Visual Signature ("From Zero to Infinity")

**CR Type:** `CR-SEMANTIC` (Bible §21.1 / §21.3 — Approved by Founder as Final Ind OS Boot Loader Identity)  
**Date:** 2026-12-05  
**Affected Sections of `Ind_OS_Development_Bible_v1.0.0.0.md`:**  
- §7.3 (`PEN-UX-002` — Mascot final name & art direction)  
- §8.14 (`SP-61` Status Bar / Shell visual identity indicators)  
- §8.15 (`SP-77` Cold Boot Animation)  
- Appendix A (`INV-TOK-001` — Addition of official boot identity tokens)  
- `docs/architecture/cold-boot-animation-spec.md` (`INV-ANIM-001`)

---

## 1. Summary of Proposed Change

Establishes the permanent official Ind OS visual identity and Five-Act cold-boot animation (**Project: From Zero to Infinity**) per the Founder's Design & Implementation Brief:

1. **Supersedes Gaja Elephant / Circuit / Map / Flag Visuals (`PEN-UX-002`):**
   - Replaces the provisional Gaja elephant mascot (`userspace/ux/src/boot_animation.rs`, `simulator/`), India-map stock image (`wTe_...jpeg`), and Indian flag icon (`🇮🇳` in `simulator/index.html`) with the continuous, internationally neutral Ind OS ribbon lettermark derived from the Zero dot (`assets/branding/indos-logo.svg`, `assets/branding/indos-logo-monochrome.svg`, `assets/branding/indos-logo-transparent.png`).
   - Preserves the attached reference color progression: bright cyan/electric blue at the Zero dot and `'i'` stem, transitioning through teal/emerald at the lower turn into warm gold/orange across the infinity loop.
2. **Updates `INV-ANIM-001` Timing Envelope:**
   - Amends `docs/architecture/cold-boot-animation-spec.md` from `<= 2800 ms` (4-stage Gaja sequence) to **`4,800 ms`** (`4–6 s` Five-Act sequence: Zero -> Awakening -> Creation -> Infinity -> Arrival) paced at `~30 FPS` (`33 ms`), subject to hardware boot timing.
3. **Establishes Zero Midnight (`MidnightZero`) as Official Default System Theme & Extends Appendix A (`INV-TOK-001`):**
   - Promotes the boot theme palette as the system-wide default (`ThemeId::MidnightZero`):
     - `TOK-COLOR-BASE-0` / `TOK-BOOT-BG`: `#080D1A` (root canvas & chrome)
     - `TOK-COLOR-BASE-1`: `#0F172A` (elevated surface / cards / dock)
     - `TOK-COLOR-SURFACE-ALT`: `#162038` (secondary containers & keycaps)
     - `TOK-COLOR-BORDER-SUBTLE`: `#1E2D4A` (`1–2 px` tonal hairline dividers)
     - `TOK-COLOR-BORDER-FOCUS` / `TOK-BRAND-CYAN`: `#22D3EE` (Zero origin cyan & focus halo)
     - `TOK-COLOR-ACCENT` / `TOK-BRAND-BLUE`: `#2563EB` (Electric Blue primary actions)
     - `TOK-COLOR-OK` / `TOK-BRAND-EMERALD`: `#10B981` (verified / grant / emerald curve)
     - `TOK-COLOR-WARN` / `TOK-BRAND-GOLD`: `#FBBF24` (gold highlights & advisories)
     - `TOK-COLOR-SAFFRON` / `TOK-BRAND-ORANGE`: `#F97316` (warm infinity orange accents)
     - `TOK-COLOR-ALERT`: `#F43F5E` (deny / AIS kill switch)
     - `TOK-COLOR-TEXT-0` / `TOK-BOOT-WORDMARK`: `#FFFFFF`
     - `TOK-COLOR-TEXT-1`: `#94A3B8`
   - Secondary alternate themes updated cleanly: **Crisp Daylight (`DaylightCrisp`, `#F4F7FB`)**, **OLED Obsidian (`OledObsidian`, `#000000`)**, and **Amber Night (`AmberNight`, `#120F0A`)**.
   - **Typography (`PEN-UX-007`):** Upgrades ASCII body, heading, and hero numeral rendering from `8×16` 1-bit bitmap scaling to packed **4-bpp geometric grotesque anti-aliased tables** matching the `"Ind OS"` boot wordmark.

---

## 2. Compliance & Non-Regression Notes

- **Rule N-01 / N-04:** Zero external crates; zero `unsafe` code in `kernel/src/ui/` and `userspace/ux/`.
- **Rule N-06 / Frozen Touch Boundary:** Zero edits to `geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`, and `tools/convert_fw.rs`.
- **Rule N-11:** Physical Moto G60 validation uses RAM-only `fastboot boot` with zero persistent partition flashing.
