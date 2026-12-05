# Ind OS Requirements & Invariants Traceability Matrix

- **Purpose:** End-to-end traceability from Ind OS Constitution rules (`N-01..N-14`), requirements (`REQ-*`), sprint milestones (`SP-*`), and invariants (`INV-*`) to implementing modules, tests, evidence, and honest status.
- **Scope:** All active requirements anchored across [Ind_OS_Development_Bible_v1.0.0.0.md](file:///Users/dhan/IndOS/Ind_OS_Development_Bible_v1.0.0.0.md) (`§5`, `§6`, `§9`), `DEC/ADR/CR` records, and hardware/app commits through `2026-12-06`.
- **Last Updated:** `2026-12-06`
- **Status:** `ACTIVE — LIVING TRACEABILITY MATRIX`
- **Relevant References:**
  - [MODULE_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/MODULE_REGISTRY.md)
  - [FEATURE_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/FEATURE_REGISTRY.md)
  - [TEST_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/TEST_REGISTRY.md)
  - [HARDWARE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/HARDWARE_MAP.md)

---

## 1. Constitutional Rules (`Rule N-01` – `Rule N-14`)

| Rule ID | Principle | Enforcement / Implementation | Verification Mechanism | Status |
|---|---|---|---|---|
| **`Rule N-01`** | From scratch means from scratch (0 external TCB crates; stock blobs permitted per §14.3) | `kernel/Cargo.toml`, `tools/convert_fw.rs`, `fs/{vfat_ro,ext4_ro}.rs` | [licensing-and-sbom.md](file:///Users/dhan/IndOS/docs/engineering/licensing-and-sbom.md), [gate-G3](file:///Users/dhan/IndOS/docs/DECISIONS/gate-G3-dec001-review.md) | **Enforced & Active** |
| **`Rule N-02`** | Evidence or it didn't happen | `evidence/G*/`, `docs/evidence/`, `HARDWARE_MAP.md` | CI gate scripts `ci/verify_g*.py`, `UPDATED_SPRINT_STATUS.md` | **Enforced & Active** |
| **`Rule N-03`** | No silent assumptions (`[PEN-NNN]` escalated) | `docs/DECISIONS/register.md`, `ARCHITECTURAL_DECISIONS.md` | Governance review | **Enforced** |
| **`Rule N-04`** | Zero ambient authority (`INV-SEC-001`) | `kernel/src/{capability,policy,consent/ui_bridge}.rs` | `ci/check_zero_ambient_authority.py`, `tools/security_spine_ui_test.rs` | **Enforced & Verified** |
| **`Rule N-05`** | User can always say no (`ConsentBroker`) | `consent/{broker,surface,ui_bridge}.rs`, `userspace/ux/src/clipboard.rs` | `consent/tests.rs`, `security_spine_ui_test.rs` (`5` tests) | **Enforced & Verified** |
| **`Rule N-06`** | Recovery before risk (`hanoip`) | GPT partition allowlist (`ufs_hanoip.rs`), `indos-recovery/`, Fastboot & EDL `9008` (`flash_moto_g60.sh`) | `ufs_hanoip` tests (`4`), Slot A close `c98fa6d` | **Enforced & Verified** |
| **`Rule N-07`** | One milestone at a time | Phase gates `G0..G12` (`ROADMAP.md`) | Sprint validation (`§8.4`) | **Active Policy** *(Dec 5 multi-track tree needs clean PR hygiene)* |
| **`Rule N-08`** | Everything is versioned | Git + [INDEX.md §3](file:///Users/dhan/IndOS/docs/engineering/INDEX.md) | Documentation parity & git history | **Active** (`DEBT-12` notes minor Bible version string mismatch) |
| **`Rule N-09`** | SBOM from day zero | [licensing-and-sbom.md](file:///Users/dhan/IndOS/docs/engineering/licensing-and-sbom.md), `docs/evidence/sbom-phase*.json` | Gate manifests | **Active** |
| **`Rule N-10`** | Tests exist with code; commit tag enforcement | `kernel/src/` (`181` unit tests) + `userspace/` (`153`) + `ci/check_commit_msg.py` | `cargo test`, `ci/check_commit_msg.py` | **Enforced** (`SP-*`/`REQ-*` tags live in recent log) |
| **`Rule N-11`** | No flashing without gate clearance | Explicit RAM-boot default in `tools/flash_moto_g60.sh`, controlled Slot A plan (`c98fa6d`) | Pre-flash checklist & recovery backup | **Enforced** |
| **`Rule N-12`** | Founder's word resolves `[PEN-NNN]` | `PEN-013`, `CR-UX-002`, `docs/DECISIONS/` | Signed decision docs | **Active** |
| **`Rule N-13`** | Honesty over momentum | `UPDATED_SPRINT_STATUS.md`, `MOCK_AND_PLACEHOLDER_REGISTER.md`, `HARDWARE_MAP.md` | Empirical revalidation reports `G2..G9.5` | **Enforced** |
| **`Rule N-14`** | Two-person rule for constitutional change (`REQ-GOV-101`) | Bible `§21.2` approval matrix, `§21.4` delegation protocol | Gate / CR dual signatures | **Governance Policy** *(pending G5+ multi-person team)* |

---

## 2. Core Microkernel, Security, HAL, Storage, Wireless & QA Requirements

| Req Family / ID | Requirement Summary | Primary Module(s) | Validation / Test(s) | Status |
|---|---|---|---|---|
| **`REQ-KRN-101..105`** | Dual-granule VMM (`16K`/`4K`), `INDBIN` loading (`ADR-001`), preemptive scheduler, frozen `syscall 0..15`, kernel objects (`SP-10..15`) | `mm/{page_table,address_space,asid}`, `loader/indbin`, `task/`, `syscall/`, `object/` | `ci/verify_g2.py`, `ci/verify_dual_granule_qemu.py`, QEMU `Stages 16C..33`, `mmudiag` | **`Emulator Verified`** *(MMU also `Physically Validated` via `mmudiag`)* |
| **`REQ-KRN-106..113`** | VFS/IndFS WAL, user-mode driver IPC protocol, SMP hard affinity, socket capability model, RO kernel telemetry (`SP-24..31`, `SP-51`) | `vfs/`, `fs/`, `driver_framework/`, `smp/`, `telemetry/`, `userspace/net/` | `ci/verify_g4.py`, `ci/verify_persistent_qemu.py`, `QEMU Stages 62..104, 154` | **`Emulator Verified`** *(IndFS + `persist.rs` also `Physically Validated` Slot A)* |
| **`REQ-SEC-001` & `101..105`** | Minimal TCB, capability attenuation & revocation, ENF default-deny, hash-chained SHA-256 audit log, isolated Consent surface (`SP-16..23`) | `capability/`, `policy/`, `audit/`, `consent/`, `redteam/` | `audit/tests`, `capability/tests`, `policy/tests`, `consent/tests`, `security_spine_ui_test`, `QEMU Stages 34..61` | **`Host + Emulator Verified`** *(`hanoip` UI bridge check pending)* |
| **`REQ-SEC-102` / `DEC-004`** | Vetted external TLS 1.3 (`rustls`) in non-TCB userspace (`SP-52`) | `userspace/net/src/tls.rs`, `ADR-004` | `indus-net` (`6` tests), `ci/verify_g7.py` | **`Partial` (Modeled; external `rustls` link pending)** |
| **`REQ-SEC-106`** | Machine-checkable / formal verification of cap lattice, lock DAG, audit seal (`SP-116..118`) | `kernel/src/formal_models.rs`, `tools/verify_g10_models.rs` | `verify_g10_models` (`4` tests), `ci/verify_g10_internal.py`, `Stage 156` | **`Partial` (Bounded/exhaustive internal models only)** |
| **`REQ-SEC-108`..`110`** | Key ceremony playbook (`SP-55`), external security audit (`SP-119`), red-team programme (`SP-120`) | `userspace/net/src/ceremony.rs`, `key-compromise-playbook.md` | `SP-55` host/QEMU checks (`108`) | **`SP-55` Modeled** / **`109..110` NOT STARTED / BLOCKED** |
| **`REQ-USE-201..207`** | `init` dependency graph, `libindus`, `devmgr`, `logd`, A/B OTA `store`, consent store, app manifests (`SP-32..40`, `54`, `63`) | `userspace/{init,libindus,devmgr,logd,store,shell,edit,ux}` | `ci/verify_g5.py`, `userspace/` tests, `QEMU Stage 155` | **`Host + Emulator Verified`** *(HW `EL0` on `hanoip` pending)* |
| **`REQ-HAL-101..105`** | Portable HAL traits (`RegisterAccess`, `IrqController`, `DmaAllocator`, `ClockReset`, `Power`), QEMU + `hanoip` backends, conformance suite (`SP-31`) | `kernel/src/hal/{traits,mod}.rs`, `hal/platform/{qemu_virt,hanoip*}.rs` | `Stage 100..104` conformance (`QEMU`) | **`Implemented` / `QEMU Verified`** *(SM7150 drivers bypass `driver_framework` IPC for EL1 bring-up)* |
| **`REQ-STR-101..104`** | SM7150 UFSHCI 2.1 transport, queue handoff & `UTRLCNR` gating, GPT partition-scoped RW & crash recovery (`SP-74..75`) | `drivers/{ufshci, ufs_queue_lifecycle}.rs`, `hal/platform/ufs_hanoip.rs`, `fs/persist.rs` | `ufshci` (`9`), `ufs_queue_lifecycle` (`12`), `ufs_hanoip` (`4`), `c98fa6d` | **`Physically Validated — CLOSED` (`2026-11-30` Slot A)** |
| **`REQ-HW-108`** | SM7150 SPMI PMIC Arbiter v5 & PM6150 discovery/access (`SP-80`) | `drivers/spmi.rs`, `hal/platform/{hanoip_probes, hanoip_pmic}.rs` | `spmi` (`7`), `hanoip_pmic` (`2`), `hanoip_probes` (`8`) | **`Implemented / Host Verified`** *(HW validation pending)* |
| **`REQ-WLS-IPC-01`, `REQ-NET-101/102`** | SMEM/GLINK/QRTR/QMI/PIL IPC, WCN3990 SNOC Wi-Fi + WPA2/DHCP, SE3 HSUART BT (`SP-86..89`) | `drivers/{qcom_ipc,rpmh,wcn3990_wifi,wifi_net,wcn3990_bt,geni_uart}.rs`, `hal/platform/hanoip_wireless.rs`, `ui/connectivity.rs` | `qcom_ipc` (`13`), `wifi_net` (`15`), `wcn3990_bt` (`10`), `wcn3990_wifi` (`4`), `connectivity` (`3`) | **`Implemented / Host Verified`** *(HW silicon validation pending)* |
| **`REQ-AUD-101`** | Audio sound modes, routes & haptics safety gate (`SP-91`) | `ui/settings_store.rs`, `hal/platform/{hanoip_probes, geni_i2c, hanoip_pmic}.rs` | `settings_store` (`3`), `geni_i2c` (`2`) | **`UI Gate + I2C Probes Host Verified`** *(LPASS/WCD PCM audio driver unimplemented)* |
| **`REQ-AI-001..005`, `101..110`, `112`** | `AIS–ENF` firewall, sandbox, intent/policy/consent/explain/memory/feedback/sentinels, `80%` 200-intent harness, dynamic HW profile (`SP-41..50`) | `userspace/ais/` (`19` files incl. `arm64_runtime.rs`), `consent/ui_bridge.rs` | `indus-ais` (`4` tests), `ci/verify_g6.py`, `Stage 155` | **`Host + Emulator Verified` (Scaffolding + `SP-96` NEON)** *(Live weights `PEN-008` & `IndHardwareProfile` pending)* |
| **`REQ-ARCH-101`** | Standalone `indk-core` Cargo workspace decoupling | `kernel/` (traits isolated) | — | **`Partial / Planned`** |
| **`REQ-UX-301..305`** | Plain-language UX (`<=3` taps), Indic scripts/locales, semantic-tree a11y + magnifier, zero-heap render perf (`SP-60..69`) | `kernel/src/ui/*`, `userspace/ux/*`, `ci/check_perf_budget.py` | `emulator_ui_test` (`59`), `indus-ux` (`132`), `ci/verify_g8.py`, `perf-check` | **`Host + Emulator Verified`** *(15+ human trial `SP-68` pending)* |
| **`REQ-PERF-101..107`** | Boot, launch, intent, frame (`<=16.6 ms` p95), RAM, thermal targets | `telemetry/profiler.rs` (`Stage 154`), `tools/bench_g9_5_compositor.rs` | `ci/verify_g9_5.py`, `G9.5-baseline-measurements.md` | **`QEMU / Host Baselines Measured`** *(Physical `hanoip` measurements pending)* |
| **`REQ-QA-201..203` & `REQ-GOV-101..107`** | Reproducible containers/builds, evidence packs, quarterly external check, governance SLAs & transitions | `tools/Containerfile`, `evidence/G*/`, `docs/DECISIONS/` | `ci/verify_g*.py`, `git log` | **`Active Infrastructure`** *(External reproduction & G10 transition pending)* |

---

## 3. Native Primary Applications (`REQ-APP-*`, `REQ-PERF-401..415`) & Core Invariants (`INV-*`)

| App / Surface / Invariant | Requirement ID(s) | Implementation Locations | Status |
|---|---|---|---|
| **Common App Architecture & System Surfaces** | `REQ-APP-COMMON-001..016`, `A11Y-001`, `I18N-001` | `kernel/src/ui/{shell/, a11y, notifications, settings_store, app_runtime, font_data}.rs` + `userspace/ux/src/{app_framework*, quick_settings, notification_center, lock_screen, recents, clipboard, share_sheet, intent_registry, global_search}.rs` | **`Implemented` in Host/QEMU (`EL1` + `EL0`); Dec 5 `ui/shell/` uncommitted; Human A11y Study Pending** |
| **Clock & Alarm** | `REQ-APP-CLK-001..008`, `REQ-PERF-406` | [clock.rs](file:///Users/dhan/IndOS/kernel/src/ui/clock.rs) (`SP-119`), `time.rs`, `SYS_TIME_GET=15` | **`Implemented \| Host + QEMU Verified \| Narrow RAM-Boot Exercised`** *(PM6150 RTC + Audio Wake pending `DEBT-13`)* |
| **Calculator** | `REQ-APP-CALC-001..005`, `REQ-PERF-407` | [calculator.rs](file:///Users/dhan/IndOS/kernel/src/ui/calculator.rs) (`SP-143`) | **`Implemented \| Host + QEMU Verified \| Narrow RAM-Boot Exercised`** *(Unit/currency & AIS math pending `DEBT-14`)* |
| **Calendar** | `REQ-APP-CAL-001..007`, `REQ-PERF-409` | [calendar.rs](file:///Users/dhan/IndOS/kernel/src/ui/calendar.rs) (`SP-158`), `fs/persist.rs` | **`Implemented \| Host + QEMU + Slot A Persist Verified`** *(`.ics` & background alarms pending `DEBT-15`)* |
| **Contacts** | `REQ-APP-CT-001..008`, `REQ-PERF-403` | [contacts.rs](file:///Users/dhan/IndOS/kernel/src/ui/contacts.rs) (`a879110`, `SP-139`), `fs/persist.rs` | **`Implemented \| Host Verified`** *(Dedicated QEMU/device E2E + Caller ID pending)* |
| **Notes** | Tier 1/UX App (`REQ-PERF-413`) | [app_runtime.rs](file:///Users/dhan/IndOS/kernel/src/ui/app_runtime.rs), `fs/persist.rs` | **`Implemented \| Host + QEMU/Slot A Persist Verified`** *(Dedicated FilesApp rich-editor expansion pending)* |
| **Phone & Messages** | `REQ-APP-PHONE-001..010`, `MSG-001..011`, `PERF-401..402` | `userspace/ux/src/{phone_call, phone_mgmt, phone_audio, messages_core, messages_mms, messages_search, messages_suraksha}.rs` *(7 unlinked drafts)* | **`Draft Model Code Only` — No SM7150 modem/telephony/SMS stack** |
| **Browser (`PEN-APP-008`), Camera, Gallery, Music, Weather, Recorder** | `REQ-APP-BRW/CAM/GAL/MUS/WTH/REC-*`, `REQ-PERF-404..412, 414` | Camera/Audio have probe stubs (`hanoip_subsystems_hw.rs`); FilesApp partial in `SP-66` models | **`NOT STARTED / DEFERRED`** |
| **Tier 3 Apps** | `PEN-APP-001..005` (`Maps`, `Banking/UPI`, `Email`, `Store`) | Browser fallback posture (`PEN-013`) | **`DEFERRED` to v1.1+** |
| **Critical Core Invariants** | `INV-TOK-001`, `INV-ANIM-001`, `INV-COMP-002`, `INV-A11Y-001..003`, `INV-UFS-JRN-003`, `INV-FS-001/002`, `INV-CAP/IPC/ENF/AUD/CON/SMP/DRV` | Enforced across `tokens.rs`, `boot_animation.rs`, `ui/components.rs`, `a11y.rs`, `ufs_hanoip.rs`, `indfs.rs`, `formal_models.rs` | **`Verified` (Host/QEMU)**; `INV-TOK-001` & `INV-ANIM-001` updated Dec 5 by `CR-UX-002` |
