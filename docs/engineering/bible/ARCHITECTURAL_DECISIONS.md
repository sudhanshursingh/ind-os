# Ind OS Architectural & Governance Decisions Register (Living Edition)

- **Purpose:** Reconciles all resolved directives (`DEC-*`), ADRs, Change Requests (`CR-*`), RFCs, provisional defaults (`DEF-*`), pending questions (`PEN-*`), and Gate DEC-001 re-examination records across Ind OS.
- **Scope:** Consolidates [docs/DECISIONS/](file:///Users/dhan/IndOS/docs/DECISIONS/register.md), [Ind_OS_Development_Bible_v1.0.0.0.md](file:///Users/dhan/IndOS/Ind_OS_Development_Bible_v1.0.0.0.md) `§7`, and post-Bible updates through `2026-12-06`.
- **Last Updated:** `2026-12-06`
- **Status:** `ACTIVE — LIVING DECISION REGISTER`
- **Relevant References:**
  - [register.md](file:///Users/dhan/IndOS/docs/DECISIONS/register.md)
  - [BIBLE_RECONCILIATION.md](file:///Users/dhan/IndOS/docs/engineering/bible/BIBLE_RECONCILIATION.md)
  - [CURRENT_DIRECTION.md](file:///Users/dhan/IndOS/docs/engineering/bible/CURRENT_DIRECTION.md)

---

## 1. Binding Resolved Founder Directives & ADRs

| ID | Title | Status | Summary & Codebase Anchors | Reference |
|---|---|---|---|---|
| **`DEC-001`** | From-Scratch Kernel & OS (`Option C`) | **RATIFIED & LOCKED** | Write IndK kernel and IndUS userspace from scratch in pure `no_std` Rust (`Rule N-01`); zero Linux/AOSP code. Re-affirmed at Gates G0–G3, G8, G9. | [DEC-001-founder-reasoning.md](file:///Users/dhan/IndOS/docs/DECISIONS/DEC-001-founder-reasoning.md) |
| **`DEC-002`** | Core Advisory AI (`AIS–ENF` Separation) | **RATIFIED & LOCKED** | AIS runs unprivileged in `userspace/ais/`, proposes typed actions only, cannot hold ambient authority or bypass ENF/Consent. | [register.md](file:///Users/dhan/IndOS/docs/DECISIONS/register.md) |
| **`DEC-003`** | Quality-Gated Multi-Year Horizon | **RATIFIED & LOCKED** | Empirical gates (`G0..G12`) govern pace; no synthetic calendar promises (`Rule N-13`). | [register.md](file:///Users/dhan/IndOS/docs/DECISIONS/register.md) |
| **`DEC-004` / `ADR-004`** | External Audited TLS Library | **APPROVED** *(Bin Link Pending)* | Permits vetted external TLS 1.3 (`rustls` or equivalent) **outside the TCB** (`userspace/net`) to prevent custom-crypto flaws (`R-05`). Policy adopted; `userspace/net/src/tls.rs` currently models framing/pinning without linking external `rustls` crate yet. | [ADR-004-tls-crypto-posture.md](file:///Users/dhan/IndOS/docs/DECISIONS/ADR-004-tls-crypto-posture.md) |
| **`PEN-013`** | App Compatibility Strategy (`Option c`) | **FINAL / BINDING (`2026-11-01`)** | **Zero Compatibility — Pure Ind Native.** Bans Android ART/Dalvik, Linux ABI, or POSIX shims; apps use native `libindus` & Ind IPC. Clean-room hardware bus protocols & stock firmware blobs (`Rule N-01` §14.3) permitted for Moto G60 hardware bring-up. | [PEN-013-android-app-compatibility.md](file:///Users/dhan/IndOS/docs/DECISIONS/PEN-013-android-app-compatibility.md), [Reconciliation](file:///Users/dhan/IndOS/docs/audits/BIBLE_PEN013_RECONCILIATION_RECORD.md) |
| **`ADR-001`** | `INDBIN` Native Executable & ELF64 Subset | **APPROVED (`2026-10-26`)** | Compact `INDBIN` container format parsed in TCB (`kernel/src/loader/indbin.rs`) packed from ELF64 binaries via `tools/build_el0_userspace.py`. | [ADR-001-binary-format.md](file:///Users/dhan/IndOS/docs/DECISIONS/ADR-001-binary-format.md) |
| **`PEN-APP-008`** | Browser Engine & Media Pipeline | **RESOLVED IN BIBLE** *(Impl Not Started)* | Selects WebKit-class vendored engine + ARM64 NEON software media decoders (`dav1d`/`libvpx`) in isolated non-TCB sandbox (`SP-154..157`); no Chromium/Blink bloat. Not yet implemented in code. | [Bible §7.3](file:///Users/dhan/IndOS/Ind_OS_Development_Bible_v1.0.0.0.md#L459-L466) |
| **`CR-UX-002`** | Official Boot Identity (`From Zero to Infinity`) & `MidnightZero` | **PROPOSED / IMPLEMENTED (Uncommitted Dec 5)** | **Revises `PEN-UX-002`, `DEF-UX-002`, `INV-ANIM-001`, `INV-TOK-001`:** Supersedes Gaja mascot & indigo `#7C6CFF`/`#0E0F14` tokens with `MidnightZero` (`#080D1A`/`#2563EB`/`#22D3EE`) + 5-Act `4,800 ms` sparse-RLE boot logo (`logo.rs`/`boot_animation.rs`/`tokens.rs`) + `font_data.rs`. Awaiting clean commit & physical flash verification. | [CR-UX-002-boot-identity.md](file:///Users/dhan/IndOS/docs/DECISIONS/CR-UX-002-boot-identity.md), [INDOS_UX_DESIGN_SYSTEM.md](file:///Users/dhan/IndOS/INDOS_UX_DESIGN_SYSTEM.md) |
| **`CR-EXEC-001`** | `IND OS DEVELOPMENT EXECUTION AUTHORIZATION` (`2026-12-06`) | **ACTIVE / BINDING** | Waives obsolete procedural/gate lockstep (`Rule N-07`, sequential `G0`–`G12` blocking `Phase 11` apps/drivers, `G10` external/formal prereqs, `Rule N-14` multi-signer pause) while preserving all Class A/C engineering safeguards (memory safety, `0`-heap UI, `INV-SEC-001`, `ConsentBroker`, frozen touch, `INV-UFS-JRN-003` Slot A/IndFS integrity, honest `Rule N-02` status). | [CURRENT_DIRECTION.md §0](file:///Users/dhan/IndOS/docs/engineering/bible/CURRENT_DIRECTION.md), [BIBLE_RECONCILIATION.md §4](file:///Users/dhan/IndOS/docs/engineering/bible/BIBLE_RECONCILIATION.md) |
| **`RFC-INDOS-2026-001`** | `REQ-AI-112` Profile Mgr & `REQ-ARCH-101` `indk-core` | **PROPOSED / PARTIAL** | `REQ-HAL` traits (`hal/traits.rs`) establish the boundary, while standalone `indk-core` crate separation and dynamic `IndHardwareProfile` daemon remain uncompleted. | [RFC-INDOS-2026-001.md](file:///Users/dhan/IndOS/docs/RFC/RFC-INDOS-2026-001.md) |

---

## 2. Provisional Defaults (`DEF-*`) & Current Status

| ID | Provisional Rule | Review Gate | Current Disposition |
|---|---|---|---|
| **`DEF-001`** | Hybrid microkernel architecture | G3 | **Validated on QEMU** (`Stage 103`, `gate-G2`, `gate-G3`); `hanoip` still runs UI in EL1h (`DEBT-01`/`DEBT-05` HW delta). |
| **`DEF-002`** | Rust for TCB; asm strictly at arch boundary | G2 | **Affirmed** at `gate-G2-def002-review.md`; tracked by `ci/check_unsafe_budget.py` (`DEBT-07` flags missing safety comments). |
| **`DEF-003`** | 2-of-3 threshold release signing | G7 | Modeled in `userspace/net/src/ceremony.rs` & [key-compromise-playbook.md](file:///Users/dhan/IndOS/docs/engineering/key-compromise-playbook.md); physical HSM (`PEN-007`) pending. |
| **`DEF-004`** | Vetted external TLS (`rustls` equivalent) | G7 | Adopted as `DEC-004` / `ADR-004`; actual crate linkage pending. |
| **`DEF-UX-001`** | `220 ms` ease-out-expo motion curve | G8 | Implemented in UI animation/UX tokens; G8 Founder review recorded in `gate-G8-dec001-review.md`. |
| **`DEF-UX-002`** | Indigo `#7C6CFF` on `#0E0F14` palette | G8 | **Superseded Dec 5 by `CR-UX-002`** (`MidnightZero`: `#080D1A` base, `#2563EB` Electric Blue, `#22D3EE` cyan). |
| **`DEF-UX-003`** | `260 px` grid / `12 px` gutters / `24 px` margins | G8 | Implemented across `1080×2460` layout (`ui/shell/layout.rs`, `userspace/ux`); physical ergonomics study (`SP-68`) pending. |
| **`DEF-APP-001..008`** | Notification grouping (`app`), Share sheet MRU, Camera JPEG, WebKit+NEON, Weather API/coarse fallback, Clipboard `60s` OTP timeout, Gallery 30-day trash, Music root `/user/media/music/` | G11 | Clipboard `60s` & Notification grouping modeled in `userspace/ux/`; Camera, Gallery, Browser, Weather, Music remain unimplemented (`SP-144..165`). |

---

## 3. Open Pending Questions (`PEN-*` Reconciled)

| PEN ID(s) | Open Question | Current Engineering Reality | Needed to Close |
|---|---|---|---|
| **`PEN-001`, `PEN-002`** | Clean-room spec/header boundary & Rust toolchain license | Operated safely in practice under `DEC-001` (clean-room SM7150 specs + standard Rust Apache-2.0/MIT). | Formal Founder written closure if desired. |
| **`PEN-003`** | Public OS/kernel branding beyond internal `IndK`/`IndUS` | Official branding now uses **"Ind OS"** (`CR-UX-002` wordmark). | Final legal/trademark clearance before G12. |
| **`PEN-004`** | Moto G60 GPU strategy (SW render vs Adreno 618 driver) | `simplefb` `NORMAL_NC` CPU SW scanout is fast enough for UI/splash; zero Adreno driver exists. | Founder decision on CPU-only through G9 vs GPU track (`SP-76..77`). |
| **`PEN-005`, `PEN-010`, `PEN-011`, `PEN-012`** | Secure-boot fallback (`hanoip`), reference dev board budget, team sizing, repo visibility | Moto G60 unlocked bootloader boots IndK natively (`SP-72`, Slot A closed `c98fa6d`); repo visibility addressed in `gate-G0` notes. | Close residual governance entries in `register.md`. |
| **`PEN-007`** | Signing-key HSM hardware & custodians | Playbook documented (`SP-55`); real physical HSMs not provisioned. | Provision before `G10` (`SP-121`) prod-ops. |
| **`PEN-008a/b/c`, `PEN-009`** | AIS model training vs open-weights adaptation + hybrid inference policy | `userspace/ais/` provides runtime/NEON scaffolding (`SP-96`), but carries **no shipped LLM/ASR weights**. | Select open-weights model & `1.5B Q4_K_M` benchmark (`REQ-AI-112`). |
| **`PEN-UX-001`** | Physical haptic driver path on `hanoip` | `hanoip_pmic.rs` (`PID_VIB_LDO=0x53`, uncommitted Dec 5) & `settings_store.rs` `SP-91` gate implemented; physical vibration unverified. | Hardware pulse test on Moto G60 (`ZD2225QGHM`). |
| **`PEN-UX-002`, `PEN-UX-007`** | Mascot identity & Indic font licensing | Addressed cleanly by `CR-UX-002` (*"From Zero to Infinity"*) and in-repo 4-bpp bitmap tables (`d074049`, `font_data.rs`). | Founder ratification of `CR-UX-002` PR. |
| **`PEN-UX-003..006`** | Launch themes (`MidnightZero`/`DaylightCrisp`/`OledObsidian`), wallpapers, PTT voice, app chrome | 3 themes + PTT model live in `ui/tokens.rs` & `shell/`; third-party app rules active at G11+. | Confirm launch defaults at G8/G11 review. |
| **`PEN-APP-001..007`, `009..015`** | Deferred Tier 3 apps (`Maps`, `Weather` API, `Music` streaming, `Email`, `App Store`), `AIS default-on`, `Face Unlock`, `RCS`, `AR`, `Graphing`, `Extensions`, `Cloud Calendar`, `Recorder legal notice`, `Face clustering` | Explicitly deferred to `G11`/`G12`/v1.1 per Bible `§7.3` & Appendix `D`. | Keep deferred per `Rule N-07` until Tier 1/2 & hardware stabilize. |

---

## 4. Gate `DEC-001` Re-Examination Records (`docs/DECISIONS/`)

| Gate Record | Document ID & Date | Recorded Verdict & Notes | Link |
|---|---|---|---|
| **Gate G0** | `INDOS-DEC-G0-001` (`2026-11-28`) | **CONTINUE** *(Docker `indos-qemu:latest` operational; `SP-00..03` verified)* | [gate-G0](file:///Users/dhan/IndOS/docs/DECISIONS/gate-G0-dec001-review.md) |
| **Gate G1** | `INDOS-DEC-G1-001` (`2026-10-26`) | **CONTINUE** *(20/20 QEMU cold boots, 0 external TCB crates)* | [gate-G1](file:///Users/dhan/IndOS/docs/DECISIONS/gate-G1-dec001-review.md) |
| **Gate G2 (`DEC-001` & `DEF-002`)** | `DEC-001-G2-REVIEW`, `DEF-002-G2-REVIEW` (`2026-10-26`) | **CONTINUE** *(Isolation & memory-safe Rust affirmed)* | [gate-G2](file:///Users/dhan/IndOS/docs/DECISIONS/gate-G2-dec001-review.md), [gate-G2-def002](file:///Users/dhan/IndOS/docs/DECISIONS/gate-G2-def002-review.md) |
| **Gate G3** | `GATE-G3` (`2026-10-27`) | **CONTINUE** *(IPC/Caps/ENF spine complete; no ambient authority)* | [gate-G3](file:///Users/dhan/IndOS/docs/DECISIONS/gate-G3-dec001-review.md) |
| **Gate G8** | `Gate G8 Review` (`2026-11-27`) | **READY FOR FOUNDER REVIEW** *(Pre-Dec 5 checklist; live QEMU later verified in `G8-live`, human usability study still pending)* | [gate-G8](file:///Users/dhan/IndOS/docs/DECISIONS/gate-G8-dec001-review.md) |
| **Gate G9** | `DEC-001 G9 Review` (`2026-10-27`) | **HISTORICAL ANOMALY (`CONTINUE` text vs `UPDATED_SPRINT_STATUS.md`):** Document minuted `CONTINUE`, but November audit reconciliation classifies G9 **`PARTIAL / NOT RATIFIED`** until wireless/PMIC/10x physical soak complete. | [gate-G9](file:///Users/dhan/IndOS/docs/DECISIONS/gate-G9-dec001-review.md) |
