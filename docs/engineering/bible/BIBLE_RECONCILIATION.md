# Ind OS Living Development Bible — Reconciliation Ledger

- **Purpose:** Reconciles every major section of the original [Ind_OS_Development_Bible_v1.0.0.0.md](file:///Users/dhan/IndOS/Ind_OS_Development_Bible_v1.0.0.0.md) (`v1.1.1.1`) against actual implemented code, verified hardware acceptance records, audits, Decision Records (`docs/DECISIONS/`), and Dec 5–6 uncommitted working-tree changes — **without erasing or mutating Ind OS's core philosophy or principles**.
- **Scope:** Whole-Bible reconciliation (`§0`–`§27` + Appendices `A`–`F`). The original Bible file remains untouched as the historical normative baseline; active truth lives here and in `CURRENT_DIRECTION.md`.
- **Last Updated:** `2026-12-06` (`HEAD` `72d24a6` + Dec 5–6 working tree)
- **Status:** `ACTIVE — CANONICAL BIBLE RECONCILIATION`
- **Relevant References:**
  - [Ind_OS_Development_Bible_v1.0.0.0.md](file:///Users/dhan/IndOS/Ind_OS_Development_Bible_v1.0.0.0.md)
  - [CURRENT_DIRECTION.md](file:///Users/dhan/IndOS/docs/engineering/bible/CURRENT_DIRECTION.md)
  - [UPDATED_SPRINT_STATUS.md](file:///Users/dhan/IndOS/docs/audits/UPDATED_SPRINT_STATUS.md)
  - [IMPROVEMENT_AND_DEBT_REGISTER.md](file:///Users/dhan/IndOS/docs/audits/IMPROVEMENT_AND_DEBT_REGISTER.md)

---

## Reconciliation Status Taxonomy
Every Bible section carries one or more explicit classifications:
- **`PRESERVED`** — Foundational ideology, rule, or architectural contract remains active without change.
- **`IMPLEMENTED`** — Specified capability is built in repository code (host/QEMU/`hanoip` distinctions noted).
- **`EVOLVED`** — Objective is preserved, while concrete technical implementation or file layout evolved during real bring-up.
- **`SUPERSEDED`** — Specific detail, token, asset, or status claim has been formally replaced by a newer ADR/CR or empirical audit.
- **`DEFERRED`** — Explicitly postponed per decision or dependency order.
- **`NEW`** — Implemented or approved capability absent from or postdating original Bible text.
- **`REQUIRES REVIEW`** — Uncommitted work, textual inconsistency (`DEBT-12`), or hardware/formal gap needing Founder / Gate review.

---

## 1. Non-Negotiable Core Principles Preserved (`100% Intact`)

Across every evolution in implementation detail, all 10 Ind OS founding principles and Constitution Rules `N-01..N-14` are **`PRESERVED`**:
1. Privacy-first; default-deny capabilities & ENF enforcement (`Rule N-04`).
2. Security-focused; explicit user consent (`Rule N-05`) and tamper-evident audit logging.
3. Ad-free experience.
4. Offline-first local execution and persistence (`IndFS`), with internet access explicitly authorized.
5. Native-app-first; **zero Android/Linux/POSIX compatibility layers** (`PEN-013 Option (c)`).
6. Globally accessible and internationally relevant (multi-locale + native Indic fonts/input).
7. Smooth, responsive, zero-bloat (`INV-COMP-002` zero-heap render paths, `16 KiB` kernel pages).
8. Local-first advisory AI (`AIS–ENF` separation, `DEC-002`, zero ambient authority).
9. Architectural integrity, traceability (`Rule N-08..N-10`), and recovery-before-risk (`Rule N-06`).
10. Independent OS built from scratch (`DEC-001`, `Rule N-01`, Rust-first `DEF-002` + `AArch64` assembly boundary).

---

## 2. Section-by-Section Bible Reconciliation Table

| Bible Section | Title / Topic | Status | Observed Reality & Concrete Reconciliation Notes |
|---|---|---|---|
| **Header & `§0`** | Document versioning, status & rules of use | **`EVOLVED` / `REQUIRES REVIEW`** (`DEBT-12`) | Bible updated to `v1.1.1.1` on `2026-11-28`, flagging Oct-27 premature `G6/G7/G9/G9.5/G10` ratification assertions as disputed. `§21.5` internal header/body version mismatch noted in `DEBT-12`. Living truth now anchored via [CURRENT_DIRECTION.md](file:///Users/dhan/IndOS/docs/engineering/bible/CURRENT_DIRECTION.md). |
| **`§1` – `§4`** | Lineage, Product Thesis, Definitions & Status Legend | **`PRESERVED`** | Divergences documented cleanly; `pen-013` Option (c) pure Ind-native thesis preserved. |
| **`§5`** | Constitution Rules `N-01`..`N-14` | **`PRESERVED`** | All 14 rules remain binding (zero external TCB crates `N-01`, evidence discipline `N-02`, explicit PENs `N-03`, zero ambient authority `N-04`, consent `N-05`, recovery `N-06`, two-person constitutional rule `N-14`). |
| **`§6`** | Architecture Vision (`DEF-001` Hybrid Microkernel, `AIS–ENF`, Layer AI table) | **`PRESERVED` / `EVOLVED`** | Core architecture & `AIS–ENF` law preserved. Implementation evolved into a **dual execution topology**: `qemu-virt` executes `EL0` daemons (`userspace/`), whereas physical Moto G60 `hanoip` executes interactive UI in `EL1h` (`hanoip_display.rs`) with HW `EL0` migration deferred (`DEBT-05`). |
| **`§7.1`** | Resolved Directives (`DEC-001`..`DEC-004`) | **`PRESERVED` (`DEC-004` `REQUIRES REVIEW`)** | `DEC-001`..`003` active and verified. `DEC-004` (`ADR-004`, vetted external TLS `rustls` outside TCB) is accepted in policy and modeled in `userspace/net/src/tls.rs`, but no external TLS library crate is currently linked yet. |
| **`§7.2`** | Provisional Defaults (`DEF-001..004`, `DEF-UX-001..003`, `DEF-APP-001..008`) | **`EVOLVED` / `SUPERSEDED` (UX)** | `DEF-001`/`002` reviewed positively at G2/G3 on QEMU (`Stage 103`, `gate-G2-def002-review.md`). **`DEF-UX-002` (`#7C6CFF` indigo on `#0E0F14`) is `SUPERSEDED` by [`CR-UX-002`](file:///Users/dhan/IndOS/docs/DECISIONS/CR-UX-002-boot-identity.md)** (`MidnightZero` `#080D1A` base / `#2563EB` Electric Blue / `#22D3EE` cyan) *(uncommitted Dec 5)*. `DEF-APP-001..008` remain largely unimplemented placeholders except local trash/notes concepts. |
| **`§7.3`** | Pending Questions (`PEN-*`, `PEN-013`, `PEN-APP-008`, `PEN-UX-*`) | **`EVOLVED` / `PARTIALLY RESOLVED`** | `PEN-013` (**Option c**), `PEN-012`, and `PEN-APP-008` (WebKit+NEON, unimplemented) resolved in Bible. `CR-UX-002` resolves `PEN-UX-002` (superseding Gaja with *"From Zero to Infinity"* logo) & `PEN-UX-007` (proportional 4-bpp Indic/Latin fonts via `d074049` + `font_data.rs`). `PEN-004` (Adreno GPU vs SW), `PEN-007` (HSM), `PEN-008a/b/c` (AI model weights), `PEN-UX-001` (PM6150L haptics HW vs LDO `0x53`), `PEN-APP-001..015` remain open. |
| **`§8.1` – `§8.5`** | Honest Timeline, Phase Map & QEMU->Hardware Cliff | **`PRESERVED`** | Timeline honesty (`N-13`) and hardware-cliff realism validated directly by SM7150 bring-up complexity. |
| **`§8.6` – `§8.10`** | Phases 0–4 (`SP-00`–`SP-31`, `G0`–`G4`) | **`IMPLEMENTED` (Host + QEMU)** | Dual-granule `16K`/`4K` MMU evolved (`16KB_MEMORY_ARCHITECTURE.md`, `MMIO_16KB_COMPATIBILITY_AUDIT.md`) beyond simple `4K` bootstrap text in `SP-06`/`SP-10`. Verified via `ci/verify_g2.py`, `ci/verify_g4.py`, `Stage 16..104`. |
| **`§8.11` – `§8.13`** | Phases 5–7 (`SP-32`–`SP-59`, `G5`–`G7`) | **`IMPLEMENTED` (Host + QEMU) / `EVOLVED`** | `userspace/{init,libindus,devmgr,logd,store,shell,edit,testsuite,ais,net}` implemented and run in QEMU `Stage 152..155`. Physical hardware EL0 run (`SP-40`/`SP-59`), physical HSM key ceremony, and live `rustls` binary integration remain incomplete (`DEBT-05`). |
| **`§8.14`** | Phase 8 (`SP-60`–`SP-69`, `G8`: Ind Surface v2 & Design Tokens) | **`EVOLVED` (`CR-UX-002` & `DEBT-01`/`03`)** | Implemented across both `userspace/ux/` (EL0 QEMU) and `kernel/src/ui/` (`hanoip` EL1 + `59` host emulator tests). Status bar & shell chrome evolved beyond static Gaja mockups into `MidnightZero` theme + modular `ui/shell/` (10 submodules, uncommitted). Real human study (`SP-68` 15+ users) remains `NOT STARTED`. |
| **`§8.15`** | Phase 9 (`SP-70`–`SP-109`, `G9`: Moto G60 Bring-up) | **`EVOLVED` (`SP-70..79` Core Closed; `SP-80..95` Drivers Implemented / HW Unvalidated)** | **Major progression past stale docs:** (1) `SP-70..73` Core/GICv3 `PPI=18`/WDT & `SP-78/79` `ILI7807S` touch (`29e34ad` **FROZEN**) physically validated; (2) **`SP-74/75` Slot A Persistent UFS Boot CLOSED (`c98fa6d`, `2026-11-30`)**; (3) `SP-80..89` drivers (`spmi`, `rpmh`, `qcom_ipc` SMEM/GLINK/QRTR/QMI/PIL, `wcn3990_wifi` **ICNSS/SNOC**, `wifi_net` WPA2/DHCP, `wcn3990_bt` SE3 HSUART, `hanoip_wireless`, plus uncommitted `hanoip_pmic`, `usb_dwc3`, `geni_i2c`, `sdhci_hanoip`) are **implemented & host-tested**, awaiting on-device silicon validation; (4) `SP-96` NEON verified on host/QEMU (`arm64_runtime.rs`), physical 10x soak incomplete. |
| **`§8.16`** | Phase 9.5 (`SP-110`–`SP-115`, `G9.5`: Perf & Usability) | **`PARTIAL` (Host/QEMU Verified; HW Pending)** | Statistical `CNTPCT_EL0` profiler (`Stage 154`), Indic fonts (`d074049`), zero-heap UI gate, and `bench_g9_5_compositor.rs` complete; physical Moto G60 timings pending. |
| **`§8.17`** | Phase 10 (`SP-116`–`SP-126`, `G10`) | **`EVOLVED` (`DISPUTED` -> `PARTIAL` Prep / `BLOCKED`)** | Correctly marked `[DISPUTED — UNVERIFIED]` in `v1.1.1.1`. `SP-116..118` now have internal bounded executable models (`formal_models.rs`, `Stage 156`); external security audit & red-team (`SP-119..126`) are **NOT STARTED / BLOCKED**. |
| **`§8.18`** | Phase 11 (`SP-127`–`SP-170`, `G11`: 12 Apps + 5 System Surfaces) | **`EVOLVED` (Phase A Acceleration + Isolated Drafts)** | Native functional apps implemented ahead of Phase 11 sequence via **Phase A / Sprint 4–12**: `Clock (SP-119)`, `Calculator (SP-143)`, `Calendar (SP-158)`, `Contacts (SP-139)`, `Notes`, `Connectivity UI`, `Notification Center`, `Quick Settings`, `Recents`, `Lock Screen` (`kernel/src/ui/` + `userspace/ux/`). Seven Phone/Messages modules exist as unlinked drafts in `userspace/ux/`; Camera, Gallery, Browser, Music, Weather, Recorder remain `NOT STARTED`. |
| **`§8.19`** | Phase 12 (`SP-171`–`SP-184`, `G12`: Beta & v1.0 Stable) | **`DEFERRED` / `NOT STARTED`** | Awaits `G9`, `G10`, `G11`. |
| **`§8.20`** | Universal App Charter & `userspace/lib/ind-ui` | **`EVOLVED`** | Charter principles (`0`-heap/offline/semantic tree) enforced in `kernel/src/ui/components.rs` & `userspace/ux/`, not at path `userspace/lib/ind-ui` (doesn't exist). |
| **`§9`** | Requirements (`REQ-*` Baseline & Deltas) | **`PRESERVED` / `PARTIAL`** | `REQ-KRN/SEC/USE/AI/UX/HAL/APP` preserved; `REQ-AI-112` & `REQ-ARCH-101` (`RFC-INDOS-2026-001`) remain partially/nominally tracked in HAL/AIS without full `indk-core` split or `IndHardwareProfile` binary. |
| **`§10`** | Repository Conventions | **`EVOLVED`** | Layout omits populated top-level `/apps/` and `/ais/` (`userspace/ux/` and `userspace/ais/` host code). Dec 5 working tree contains staged/uncommitted changes outside strict single-sprint branches — `REQUIRES REVIEW` before merge/flash. |
| **`§11` – `§13`** | Threat Model, AIS Charter, Privacy & Consent | **`PRESERVED` / `IMPLEMENTED`** | Enforced by Security Spine + `ui_bridge.rs` (`DEBT-03`); missing standalone `docs/architecture/attack-surface.md` (covered across `KERNEL_EXECUTION_INTEGRITY.md` & `adversarial-self-review-report.md`). |
| **`§14`** | Firmware & Hardware Enablement (`WCN3990`, RO blobs) | **`EVOLVED` (`IMPLEMENTED` Core)** | Firmware extraction implemented clean-room via `vfat_ro.rs` & `ext4_ro.rs` + `tools/convert_fw.rs` (for `ILI7807S`) preserving `Rule N-01`. `WCN3990` corrected to **ICNSS/SNOC + HSUART** (`wcn3990_wifi.rs`/`wcn3990_bt.rs`). |
| **`§15` – `§18`** | Licensing/SBOM, Perf Budgets, Evidence Packs, Release | **`PRESERVED` / `PARTIAL`** | [licensing-and-sbom.md](file:///Users/dhan/IndOS/docs/engineering/licensing-and-sbom.md) & `evidence/` active (`DEBT-10` notes pre-purge refs); SLA/fleet OTA ops (`§18`) deferred until `G10+`. |
| **`§19` – `§25`** | Consolidated Gates, Deviations, Change Control, Risk Register, Governance | **`PRESERVED` / `REQUIRES REVIEW`** | Governance rules intact. Historical discrepancy: `gate-G9-dec001-review.md` (`2026-10-27`) claimed G9 exit, whereas `UPDATED_SPRINT_STATUS.md` & empirical `G9` manifest keep `G9` **`PARTIAL / NOT RATIFIED`** pending HW wireless/10x soak validation. `docs/RISKS/` superseded by Bible `§23` + `DEBT-*` register. |
| **`§26`** | Post-G10 Roadmap Framework | **`SUPERSEDED` Status Label (`DEBT-12`)** | Heading still reads `ACTIVATED AT G10 RATIFICATION (SP-126)` (stayed from `v1.1.0.0`); corrected by `v1.1.1.1` & `UPDATED_SPRINT_STATUS.md` (`G10` is **NOT ratified**). |
| **`§27.1`** | Repository Layout (Final) | **`EVOLVED` / `SUPERSEDED` Paths** | Lists `tools/qemu-run.sh` (removed -> real script is [tools/run_qemu.sh](file:///Users/dhan/IndOS/tools/run_qemu.sh)), `apps/` / `ais/` (empty -> real code in `userspace/ux/`, `kernel/src/ui/`, `userspace/ais/`), `docs/architecture/threat-model.md` (absent). |
| **Appendices `A`–`F`** | Tokens (`A`), App Cap Matrix (`B`), Semantic Tree (`C`), Deferred Apps (`D`), Evidence (`E`), Launch (`F`) | **`EVOLVED` (Appendix `A` `SUPERSEDED` by `CR-UX-002`)** | Appendix `A` color palette (`#0E0F14`/`#7C6CFF`) & Gaja mascot (`§8.14.1`) superseded by `CR-UX-002` (`MidnightZero` + *"From Zero to Infinity"*, uncommitted Dec 5); semantic tree & deferred-app list preserved. |

---

## 3. Additions Since Original Bible (`NEW` Capabilities)

1. **`Dual-Granule MMU` (`16 KiB` `TTBR1_EL1` Kernel + `4 KiB` `TTBR0_EL1` User):** Proven on both QEMU (`Stage 17B`) and Moto G60 `mmudiag` (`16KB_MEMORY_ARCHITECTURE.md`, `DUAL_GRANULE_FEASIBILITY.md`).
2. **Closed Physical UFS `2.1` Persistent Boot on Moto G60 Slot A (`c98fa6d`):** GPT partition-scoped RW (`indos_persist`, `kpan`, `last_parti*`) surviving physical reboot (`Boot #1 -> Boot #2`).
3. **Frozen `ILI7807S` TDDI Operational Touch (`29e34ad`):** `90,624 B` 3-block IRAM load over SE6 SPI with DMA1 CRC32-MPEG2 & GPIO9 + K58 side buttons.
4. **SM7150 Silicon & Wireless Driver Suite (`deeaa60..72d24a6` + Dec 5 uncommitted):** `spmi.rs`, `rpmh.rs`, `qcom_ipc.rs` (`SMEM`/`SMP2P`/`GLINK`/`QRTR`/`QMI`/`PIL`), `wcn3990_wifi.rs` (ICNSS/SNOC), `wifi_net.rs` (WPA2-PSK/EAPOL/DHCP/DNS), `wcn3990_bt.rs` + `geni_uart.rs` (SE3 HSUART), `vfat_ro.rs`/`ext4_ro.rs` RO firmware loaders, `usb_dwc3.rs`, `hanoip_pmic.rs`, `geni_i2c.rs`, `sdhci_hanoip.rs`. *(Awaiting on-device silicon validation logs.)*
5. **Phase A Native Kernel-UI Apps & `MidnightZero` Identity (`SP-119`, `SP-143`, `SP-158`, `SP-139`, `CR-UX-002`):** Functional Clock, Calculator, Calendar, Contacts (with `.vcf` + IndFS persistence), and modular 10-file `ui/shell/` engine.
6. **Engineering Knowledge Map & Living Bible (`docs/engineering/INDEX.md`, `knowledge-map/`, `bible/`):** Structured 3-level context routing system preventing whole-repo scans (`R-25` mitigation).

---

## 4. `IND OS DEVELOPMENT EXECUTION AUTHORIZATION` — Blocker Inventory (`Classes A–D`, `2026-12-06`)

Reconciles every constitutional rule, gate, freeze, and pending item across [Ind_OS_Development_Bible_v1.0.0.0.md](file:///Users/dhan/IndOS/Ind_OS_Development_Bible_v1.0.0.0.md) (`v1.1.1.1`) and [UPDATED_SPRINT_STATUS.md](file:///Users/dhan/IndOS/docs/audits/UPDATED_SPRINT_STATUS.md). Historical Bible and `docs/DECISIONS/gate-*.md` artifacts remain untouched.

### Classification Legend
- **Class A — Preserved Engineering Invariants:** Safety, memory safety, security, storage integrity, frozen hardware baselines, and honest reporting. **KEPT ENFORCED.**
- **Class B — Obsolete / Over-Restrictive Procedural Blockers:** Paperwork gates, phase lockstep, ratification waits, and unrelated prerequisites blocking code/hardware bring-up. **WAIVED / REMOVED AS BLOCKERS.**
- **Class C — Technical / Architectural Guardrails Kept Enforced (Non-Blocking):** Driver/HAL/service layering, `fastboot boot` before flash, zero regression on frozen touch/display/Slot A UFS. **KEPT ENFORCED.**
- **Class D — Genuine External / Physical Hardware Dependencies:** Proprietary firmware blobs (`WCN3990`, `ADSP`, `MPSS`, `CAMERA_ICP`), physical SIM/RF/AP/GNSS sky visibility, physical sensor/codec responses, physical USB connection. **TRACKED HONESTLY AS EXTERNAL DEPENDENCIES.**

### Gate & Rule Reconciliation Matrix

| Rule / Gate | Original Purpose | What It Currently Blocks | Is It Technically Necessary? | Decision |
|---|---|---|---|---|
| **Class A: `Rule N-01` (From-Scratch + §14.3 Blobs)** | Prevent foreign OS/kernel code in IndK/IndUS while allowing stock HW FW blobs | Never blocks clean-room HW drivers or UI; only blocks copying Linux/AOSP source | **Yes** — core sovereignty & legal clean-room boundary | **Class A — KEEP ENFORCED** |
| **Class A: `Rule N-02` & `N-13` (Honesty & Evidence)** | Require empirical labels (`Implemented / Host / QEMU / Physically Verified`) | Blocks fake completion claims or sample/pattern masquerading as HW | **Yes** — prevents false HW readiness in UI & reports | **Class A — KEEP ENFORCED** |
| **Class A: `Rule N-04` (`INV-SEC-001`, `0 unsafe` UI/Services)** | Prevent ambient authority, AIS policy bypass, and unsafe Rust in UI/userspace | Never blocks compliant features; enforces capability checks & zero heap/unsafe in UI | **Yes** — core microkernel security & stability | **Class A — KEEP ENFORCED** |
| **Class A: `Rule N-05` (`ConsentBroker` & `ui_bridge.rs`)** | Guarantee user can inspect/deny sensitive capabilities (`Location`, `Cam`, `Mic`, `Net`) | None once routed cleanly through `ConsentBroker` & `settings_store` | **Yes** — privacy & explicit consent invariant | **Class A — KEEP ENFORCED** |
| **Class A: `Rule N-06` & `INV-UFS-JRN-003` (Recovery & Frozen Touch)** | Protect `ILI7807S` touch (`geni_spi.rs`, `ilitek_tddi.rs`, `touch_controller_core.rs`), Slot B recovery, GPT partition-scoped UFS RW, IndFS WAL/CRC32C | Only blocks unguarded raw block-0 / Slot B / frozen touch overwrites | **Yes** — prevents bricking physical Moto G60 & regressing validated touch | **Class A — KEEP ENFORCED** |
| **Class A: `INV-COMP-002` & Pkg Integrity** | Zero heap allocs in compositor/UI (`ci/check_perf_budget.py`), `.ipk` SHA-256 + HMAC & protected paths | None when using fixed stack/static state buffers | **Yes** — eliminates frame OOM/jitter & package tampering | **Class A — KEEP ENFORCED** |
| **Class A: `Rule N-08`, `N-09`, `N-10`** | Git versioning, SBOM ledger, tests with code & `REQ`/`SP` commit refs | Minimal hygiene only; tests & SBOM remain active | **Yes** — traceability & regression safety | **Class A — KEEP ENFORCED** |
| **Class B: Sequential Phase Lockstep (`G0`–`G12` & `Rule N-07`)** | Prevent Phase 11 apps or multi-track drivers until prior gate evidence packs are closed | Blocks concurrent NAE apps (`Music`, `Phone`, `Messages`, `Camera`, `Ind Store`) and hardware services behind unclosed `G8`/`G9`/`G9.5`/`G10` paperwork | **No** — parallel driver + service + app iteration accelerates convergence | **Class B — WAIVE BLOCK** *(IND OS DEVELOPMENT EXECUTION AUTHORIZATION)* |
| **Class B: `Gate G10` External Audit / Formal Proof / HSM (`SP-119..126`, `PEN-007`)** | Pre-release external TCB audit, Coq/Lean theorem proofs, physical HSM custody before `G11`/`G12` | Blocks `Phase 11` apps & physical bring-up behind third-party audit/formal-proof contracts | **No** — internal `formal_models.rs` + test suites suffice during bring-up | **Class B — WAIVE AS PREREQUISITE** *(track as release-only milestone)* |
| **Class B: `§21.2`/`§21.3` & `Rule N-14` Multi-Signer Pause** | Require second steering signer or human CR merge before fixing bugs/tokens/layouts | Blocks immediate fixes to viewport layout, Quick Panel status bugs, and driver bring-up | **No** — single-developer / agent-assisted completion needs continuous commits | **Class B — WAIVE PROCEDURAL PAUSE** *(this Authorization grants execution clearance)* |
| **Class B: `SP-68`/`SP-168` 15-User Study & Old `DEF-UX-002`/`PEN-UX-002` Gaja Tokens** | Gate G8/G11 UX on external human cohort & historical indigo/Gaja tokens | Would hold fullscreen UX & UI decluttering behind external user studies or superseded styling | **No** — `CR-UX-002` already established `MidnightZero`; layout bugs must fix now | **Class B — WAIVE GATE & SUPERSEDE** |
| **Class B: Unrelated Pending Items (`PEN-004` GPU, `PEN-008` LLM Weights, `DEC-004` `rustls` Link, `REQ-ARCH-101`)** | Defer/resolve GPU, AI weights, TLS crate, and `indk-core` workspace split | Blocks unrelated drivers/apps (`Audio`, `Battery`, `Alarm`, `Screenshot`, `Camera`, `Location`) | **No** — CPU `simplefb` and non-AIS services run independently | **Class B — DECOUPLE (NON-BLOCKING)** |
| **Class C: HAL/Service Isolation, `Rule N-11` Controlled RAM Boot & Non-Regression** | Keep MMIO in `hal/drivers` (not apps), test via `fastboot boot` before Slot A flash, protect frozen touch/display | Requires testing via safe `fastboot boot` first & keeping apps talking to `services/` | **Yes** — architectural cleanliness & physical device safety | **Class C — KEEP ENFORCED (NON-BLOCKING)** |
| **Class D: Stock FW Blobs, SIM/Carrier/RF, Live AP/BT Peer, GNSS Sky & Physical USB Cable** | Acknowledge real-world hardware prerequisites (`WCN3990`, `ADSP`, `MPSS`, `CAMERA_ICP`, SIM card, Wi-Fi AP, satellites) | Blocks *Physical Verified* status only when hardware/blobs/RF/device are absent | **Yes (physical truth)** — cannot fake physical radio/sensor/camera responses | **Class D — HONEST EXTERNAL DEPENDENCY** |
