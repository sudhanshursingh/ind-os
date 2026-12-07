# Ind OS Task Context Router & Workflow Template

- **Purpose:** Standard repeatable workflow ensuring Antigravity and engineers identify the exact affected subsystem, dependencies, hardware constraints, source files, and verification harnesses before writing code — avoiding redundant full-repo file sweeps.
- **Scope:** All feature, bugfix, driver, UI/app, security, and validation tasks across `/Users/dhan/IndOS`.
- **Last Updated:** `2026-12-06`
- **Status:** `ACTIVE — MANDATORY PRE-TASK WORKFLOW`
- **Relevant References:**
  - [INDEX.md](file:///Users/dhan/IndOS/docs/engineering/INDEX.md) (Three-Level Context Loading rules)
  - [MODULE_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/MODULE_REGISTRY.md)
  - [DEPENDENCY_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/DEPENDENCY_MAP.md)
  - [HARDWARE_MAP.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/HARDWARE_MAP.md)
  - [TEST_REGISTRY.md](file:///Users/dhan/IndOS/docs/engineering/knowledge-map/TEST_REGISTRY.md)

---

## 1. Standard 7-Step Task Context Workflow

Before implementing any change:

0. **Route Deterministically:** Run `python3 tools/engineering/context_router.py <subsystem-or-file>` to collect the exact Level 1–3 context packet, dependencies, reverse consumers, tests, and hardware constraints.
1. **Classify via Level 1:** Check [INDEX.md](INDEX.md), [SYSTEM_OVERVIEW.md](knowledge-map/SYSTEM_OVERVIEW.md), [ACTIVE_WORK.md](ACTIVE_WORK.md), and [CURRENT_DIRECTION.md](bible/CURRENT_DIRECTION.md) to classify the affected layer(s) and check active governance/hardware boundaries (e.g., `DEBT-01` EL0 vs EL1 UI, `PEN-004` CPU SW display, `Rule N-01/04/05/06`).
2. **Locate Modules & Subsystem Guide:** Read the single relevant guide in `docs/engineering/subsystems/*.md` and look up owning files/symbols in [MODULE_REGISTRY.md](knowledge-map/MODULE_REGISTRY.md).
3. **Inspect Architecture & Blast Radius:** Read *only* the matching subsystem section in [ARCHITECTURE_MAP.md](knowledge-map/ARCHITECTURE_MAP.md) and its direct edges/consumers in [DEPENDENCY_MAP.md](knowledge-map/DEPENDENCY_MAP.md) (or `python3 tools/engineering/architecture_inventory.py --module <name>`).
4. **Check Hardware Truthfulness *(if HW/platform-adjacent)*:** Read the relevant row in [HARDWARE_MAP.md](knowledge-map/HARDWARE_MAP.md) and linked physical acceptance/spec docs so initialized vs unverified registers are never confused.
5. **Inspect Targeted Source Files (Level 3):** Open only the identified primary files around the relevant symbols. **Expand further only if** an interface is unclear, a cross-subsystem regression risk appears, a lock edge / capability invariant is affected, or a failing test points elsewhere.
6. **Plan Verification First:** Select exact Tier 1–4 checks from [VERIFICATION_TIERS.md](VERIFICATION_TIERS.md) and [TEST_REGISTRY.md](knowledge-map/TEST_REGISTRY.md).
7. **Execute & Maintain Incrementally:** Implement the fix, run verification, update only affected rows in `knowledge-map/` / `subsystems/` / `ACTIVE_WORK.md`, and run `python3 tools/engineering/validate_doc_links.py`.

---

## 2. Reusable Task Context Packet Template

Copy or mentally populate this structured packet at the start of non-trivial tasks:

```markdown
### Task Context Packet: <Short Task Title>
- **SP / REQ / DEBT IDs:** <e.g., SP-76 / REQ-UX-301 / REQ-APP-COMMON-014>
- **Primary Subsystem:** <e.g., Display & Backlight / HAL>
- **Target Environments Affected:** [ ] Host Tests  [ ] QEMU virt (`EL0`/`EL1`)  [ ] Moto G60 `hanoip`
- **Level 2 Docs Read:**
  - `MODULE_REGISTRY.md`: <module rows>
  - `ARCHITECTURE_MAP.md`: <section>
  - `DEPENDENCY_MAP.md`: <edges / lock boundaries>
  - `HARDWARE_MAP.md`: <row if applicable>
  - `REQUIREMENTS_TRACEABILITY.md` / `ARCHITECTURAL_DECISIONS.md`: <rules/DECs>
- **Primary Source Files (Level 3 Start Set):**
  - `<path>` :: `<symbol / line range>`
- **Expansion Triggered?** No | Yes (<reason: interface ambiguity / lock boundary / failing test>)
- **Boundary & Invariant Checks:**
  - `Rule N-01` (Zero TCB crates) / `Rule N-04` (No ambient authority) / `Rule N-05` (Consent)
  - Lock hierarchy (`formal_models::KERNEL_LOCK_EDGES`)
  - MMU `16K`/`4K` & DTB `no-map` safety
  - Hardware safety (`hanoip`: WDT, frozen `29e34ad` touch, partition-scoped UFS write allowlist)
- **Verification Plan (`TEST_REGISTRY.md`):**
  - <exact commands/tests>
- **Documentation Impact Assessment (`INDEX.md §3`):**
  - [ ] `MODULE_REGISTRY.md`  [ ] `HARDWARE_MAP.md`  [ ] `FEATURE_REGISTRY.md`
  - [ ] `TEST_REGISTRY.md`    [ ] `bible/*`         [ ] None (internal refactor/bugfix only)
```

---

## 3. Worked Task Routing Examples

### Example 1 — Brightness / Backlight Control Task
- **What NOT to read:** UFS drivers (`ufshci.rs`, `ufs_hanoip.rs`), Wi-Fi/BT (`wcn3990_*`, `qcom_ipc.rs`), Calendar/Contacts, `userspace/ais/`.
- **Level 2 Lookup (`MODULE_REGISTRY.md` + `HARDWARE_MAP.md` + `DEPENDENCY_MAP.md`):**
  - Hardware truth: Panel uses Tianma `ILI7807S` DSI0 Video Mode (`0x0AE9_4000`); physical PM6150L WLED (`0x05D8`) vs DSI DCS `0x51` DTBO disambiguation & live write are **not yet physically validated** (`MOTO_G60_BACKLIGHT_SPEC.md`); SPMI arbiter now exists (`drivers/spmi.rs` / `hanoip_probes.rs`), but `display_panel.rs` still documents unverified DCS/WLED path vs UI software dimming fallback.
  - UI vs HAL boundary: Note `DEBT-01` (`DEBT-03`) separation — `kernel/src/ui/settings_store.rs` holds persistent brightness state (`SettingsStore`), `kernel/src/ui/shell/actions.rs` + `render_settings.rs` / `render_system.rs` drive the Control Center slider, `kernel/src/consent/ui_bridge.rs` gates security-sensitive settings, and `kernel/src/hal/platform/display_panel.rs` + `hanoip_display.rs` own `BacklightControlMode` / DCS packet encoding / `hanoip` scanout.
- **Level 3 Start Set (4 files, not 50):**
  1. [MOTO_G60_BACKLIGHT_SPEC.md](file:///Users/dhan/IndOS/docs/architecture/MOTO_G60_BACKLIGHT_SPEC.md)
  2. [kernel/src/hal/platform/display_panel.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/display_panel.rs) (`classify_backlight_from_dtb`, `build_dsi_dcs_51_packet`)
  3. [kernel/src/ui/settings_store.rs](file:///Users/dhan/IndOS/kernel/src/ui/settings_store.rs) (brightness state & `SETTINGS_BLOCK_BYTES` serialization)
  4. [kernel/src/hal/platform/hanoip_display.rs](file:///Users/dhan/IndOS/kernel/src/hal/platform/hanoip_display.rs) (software dimming / brightness hook) + [kernel/src/drivers/spmi.rs](file:///Users/dhan/IndOS/kernel/src/drivers/spmi.rs) *(only if implementing PM6150L WLED EE writes under capability)*
- **Verification:** `display_panel` unit tests, `settings_store` unit tests, `tools/emulator_ui_test.rs`, `ci/verify_g8.py` / `make check`. Do NOT claim physical backlight pass without logged Moto G60 confirmation.

### Example 2 — WCN3990 Wi-Fi Discovery / Association Change (`SP-86`/`SP-88`)
- **Level 2 Lookup:** `HARDWARE_MAP.md` clarifies `WCN3990` on SM7150 uses **ICNSS / SNOC (`0x1880_0000`, CE `0x18A4_0000`) + RPMh (`0x1822_0000` + `cmd_db`) + QCOM IPC (`SMEM 0x8600_0000`, `GLINK`, `QRTR`, `QMI WLFW`, TZ PAS PIL) + RO firmware loader (`vfat_ro.rs` / `ext4_ro.rs`)** — **NOT** PCIe (`ath10k_pci`)!
- **Level 3 Start Set:**
  - `kernel/src/drivers/wcn3990_wifi.rs` (CE rings, ICNSS, QMI WLFW)
  - `kernel/src/drivers/wifi_net.rs` (WPA2-PSK, EAPOL, DHCP, DNS, ARP)
  - `kernel/src/hal/platform/hanoip_wireless.rs` (async coordinator)
  - `kernel/src/drivers/qcom_ipc.rs` & `rpmh.rs` *(expand only if PIL/QRTR/power rails change)*
  - `kernel/src/ui/connectivity.rs` *(if UI/netcfg state changes)*
- **Verification:** Standalone host `rustc --edition 2021 --test` on leaf kernel modules (e.g., `wcn3990_wifi.rs`), host CI script `ci/check_zero_ambient_authority.py`, and cross-compile `make kernel-hanoip`. Label hardware status strictly `Driver Implemented / Host Verified` until real Moto G60 trace confirms MSA/QMI/association.

### Example 3 — Persistent App Storage Change (`IndFS` on `hanoip` & QEMU)
- **Level 2 Lookup:** `DEPENDENCY_MAP.md` highlights dual backend dispatch in `kernel/src/fs/persist.rs` (`VIRTIO_BLK_DEVICE` on QEMU vs `UFS_HANOIP_PERSIST_DEVICE` GPT partition-scoped RW on `hanoip`).
- **Level 3 Start Set:**
  - `kernel/src/fs/persist.rs` (`boot_init_and_load_on`, `flush_state_on`)
  - App serializer (`ui/settings_store.rs`, `ui/calendar.rs`, `ui/contacts.rs`, `ui/connectivity.rs`, or `ui/app_runtime.rs`)
  - **Do NOT modify** `drivers/ufshci.rs` or `hal/platform/ufs_hanoip.rs` partition allowlist (`indos_persist`, `kpan`, `last_parti*`) unless explicitly changing storage targets (`Rule N-06`).
- **Verification:** `ci/verify_persistent_qemu.py` (`boot1 -> shutdown -> boot2` cycle) + `ufs_hanoip` 4 tests + `ufshci` 9 tests.

### Example 4 — Native Shell UI Layout or Theme Token Change (`SP-61`/`CR-UX-002`)
- **Level 2 Lookup:** `kernel/src/ui/shell.rs` was split into modular submodules under `kernel/src/ui/shell/` (uncommitted Dec 5). Must check zero-heap fast-path (`INV-COMP-002` via `ci/check_perf_budget.py`) and zero `unsafe` in `kernel/src/ui/` (`Rule N-04`). Note also mirror relationship with `userspace/ux/`.
- **Level 3 Start Set:** `kernel/src/ui/tokens.rs`, `kernel/src/ui/shell/{types,layout,render_*}.rs` (only the affected renderer!), `tools/emulator_ui_test.rs`.
- **Verification:** `ci/check_perf_budget.py`, `rustc --edition 2021 --test tools/emulator_ui_test.rs`, `ci/verify_g8.py`, `cargo test --manifest-path userspace/ux/Cargo.toml --lib` (`indus-ux`).

---

## 4. Documentation Impact Assessment Checklist *(Complete Before Closing Every Task)*

Before finishing any code or build-system change, verify:
- [ ] **New file / split module?** -> Registered in `MODULE_REGISTRY.md` and `DEPENDENCY_MAP.md`.
- [ ] **New/modified syscall, IPC, capability, lock, or MMU mapping?** -> Updated `ARCHITECTURE_MAP.md` + `DEPENDENCY_MAP.md`.
- [ ] **Hardware driver / MMIO / DTB change?** -> Updated `HARDWARE_MAP.md` without conflating driver code with physical Moto G60 validation.
- [ ] **Feature / `SP-*` / `REQ-*` milestone completed or deferred?** -> Updated `FEATURE_REGISTRY.md`, `REQUIREMENTS_TRACEABILITY.md`, and `ROADMAP.md`.
- [ ] **New test / CI harness / hardware log captured?** -> Added to `TEST_REGISTRY.md` (and `HARDWARE_MAP.md` if physical device test).
- [ ] **No unverified claims:** All paths, symbol names, test counts, and commit hashes verified from actual tool output after final edit.
