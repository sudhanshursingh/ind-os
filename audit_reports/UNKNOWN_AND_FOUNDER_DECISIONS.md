# Ind OS — Unknowns and Founder Decisions Register

**Document ID:** INDOS-AUDIT-FOUNDER-DECISIONS-001  
**Audit Date:** 2026-11-24  
**Governing Authority:** Ind OS Founder & Chief Architect  

---

## 1. Preamble & Governance Standard

In accordance with Section 0.2 and Section 7.3 of the Development Bible (`Ind_OS_Development_Bible_v1.0.0.0.md`):
> *"Never assume. Never hallucinate. Every undecided item is marked [PEN-NNN] with the exact question. When an executing agent reaches a [PEN-NNN] item, it MUST stop and ask the founder. It MUST NOT pick an answer silently. Silence is not approval."*

This document aggregates all repository anomalies, architectural ambiguities, and cleanup dispositions where automated classification is insufficient and an explicit Founder Decision is mandatory before proceeding with any repository changes.

---

## 2. Explicit Founder Decision Requests

### DECISION 1: In-Kernel Userspace Duplication Disposition (`kernel/src/userspace/`)
* **Context:** `kernel/src/userspace/` contains 10 files (~2,084 lines) implementing `KernelInitSubsystem`, `KernelDeviceManager`, `KernelShellParser`, `KernelLogBus`, etc. These exactly duplicate the standalone crates in `userspace/` (`init`, `devmgr`, `shell`, `logd`, etc.).
* **Architectural Conflict:** Running userspace service code inside the microkernel (EL1) violates Bible §6.1 ("TCB strictly minimal; drivers and servers in EL0"). In commit `efe308b`, 29 similar modules were purged, but these 10 were retained because `kernel/src/verification.rs` (Lines 2892–3627) runs boot-time unit tests against them.
* **Options:**
  - **Option (a) [Recommended]:** Purge `kernel/src/userspace/` and remove stages 106–151 from `verification.rs`. Re-implement these tests as true EL0 integration tests in `userspace/testsuite/` running on top of INDBIN binaries.
  - **Option (b):** Retain `kernel/src/userspace/` strictly as an in-kernel self-test suite, renaming the module to `kernel/src/selftest/` to avoid architectural confusion.
  - **Option (c):** Retain as-is until hardware touch bring-up is completed.

### DECISION 2: Removal of Remaining Synthetic Gate Auditor Modules
* **Context:** The repository still contains synthetic gate auditor modules that fake milestone passes:
  - `userspace/ux/src/formal_proof_ci.rs` (checks hardcoded hash `0x5E8C_31A9`)
  - `userspace/ux/src/external_audit.rs` (hardcoded 12 fixed CVE findings)
  - `userspace/ux/src/redteam_campaign.rs` (hardcoded 25 neutralized attacks)
  - `userspace/ux/src/production_ops.rs` (hardcoded signing key `0x1A2B_3C4D`)
  - `userspace/init/src/g10_audit.rs` (falsely ratifies Gate G10)
  - `userspace/init/src/g9_audit.rs` and `g9_5_audit.rs` (falsely ratify G9 and G9.5)
* **Conflict:** Direct violation of Constitutional Rule N-02 ("Evidence or it didn't happen") and Rule N-13 ("No fake progress").
* **Options:**
  - **Option (a) [Recommended]:** Unconditionally delete these 8 synthetic files and excise their exports from `userspace/ux/src/lib.rs` and `userspace/init/src/lib.rs`.
  - **Option (b):** Retain under an `unratified/` or `mocks/` quarantine directory until genuine implementations are written.

### DECISION 3: Architectural Disposition of Phase 11 Application Stubs
* **Context:** `userspace/ux/src/` contains 7 large application stubs totaling **3,745 lines**:
  - Messages App: `messages_core.rs` (482 lines), `messages_mms.rs` (537 lines), `messages_search.rs` (738 lines), `messages_suraksha.rs` (453 lines)
  - Phone App: `phone_call.rs` (515 lines), `phone_mgmt.rs` (520 lines), `phone_audio.rs` (500 lines)
* **Architectural Issue:** Bible §8.1.1 and §8.18 define applications as standalone EL0 packages under `apps/` (e.g. `apps/messages/`, `apps/phone/`). Currently, these application engines are bundled directly into the UX shell/compositor library (`indus-ux`).
* **Options:**
  - **Option (a) [Recommended]:** Carve out these application engines into dedicated application crates under `apps/` (e.g. `apps/messages`, `apps/phone`) compiling as independent INDBIN executables.
  - **Option (b):** Retain within `userspace/ux/` as internal shell-integrated core app services.
  - **Option (c):** Purge as premature pre-G10 draft stubs and re-implement cleanly when Phase 11 is formally scheduled.

### DECISION 4: Virtual Device Simulator Disposition (`simulator/`)
* **Context:** `simulator/` contains a web-based Moto G60 emulator (`index.html`, `app.js`, `boot_data.js`, `boot_stages.json`, launched via `tools/launch_simulator.sh`). `boot_data.js` (234 KB) and `boot_stages.json` (258 KB) contain 561 pre-recorded synthetic log stages from the pre-purge "fake UI theater" (claiming fake Gate G10 passes, fake timings like 412ms HW, etc.).
* **Options:**
  - **Option (a) [Recommended]:** Retain the web simulator UI (`index.html`, `app.js`, `style.css`), but regenerate `boot_stages.json` and `boot_data.js` using genuine QEMU and hardware boot logs from the verified Gate G5 baseline.
  - **Option (b):** Purge the entire `simulator/` directory and `tools/launch_simulator.sh` as obsolete synthetic theater.
  - **Option (c):** Retain as-is as a legacy demonstration mockup.

### DECISION 5: Untracked Tool `tools/kernel_inventory.rs`
* **Context:** `tools/kernel_inventory.rs` (1,811 bytes, 60 lines) is an untracked scratch script in the git working tree scanning kernel source for hardware keywords (`VBAR_EL1`, `DAIF`, `GICv2`, `GENI`, `ILI7807S`).
* **Options:**
  - **Option (a) [Recommended]:** Commit the script to Git tracking as an authorized audit tool in `tools/`.
  - **Option (b):** Discard the untracked file to maintain a clean git working tree.

### DECISION 6: Root Binary Image `wTe_Zgv5XZb_...jpeg`
* **Context:** A 25 KB JPEG file with an alphanumeric hash name is tracked at repository root. It was committed on Nov 2 with message `feat(sp20): complete Audit v1...`. It is not referenced in any documentation, markdown, or code.
* **Options:**
  - **Option (a):** Delete from repository root.
  - **Option (b):** Relocate to `docs/evidence/` or `evidence/` if identified as hardware photographic evidence.

### DECISION 7: Harmonization of Evidence Directories
* **Context:** The repository has two evidence directories: root `evidence/` (sprint/gate folders) and `docs/evidence/` (loose files, historical logs).
* **Options:**
  - **Option (a) [Recommended]:** Move all files from `docs/evidence/` into `evidence/historical/` to comply strictly with Bible §8.1.1.
  - **Option (b):** Maintain dual directory structure.

### DECISION 8: Touch Firmware Test Suite `tools/test_firmware.rs`
* **Context:** `tools/test_firmware.rs` (121 KB, 2,540 lines) imports deleted touch driver files (`kernel/src/hal/touch/`) and does not compile.
* **Options:**
  - **Option (a) [Recommended]:** Remove from `tools/` as broken leftover code.
  - **Option (b):** Quarantine in `tools/quarantine/` until physical touch upload is re-engineered.
