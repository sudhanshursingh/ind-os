# Ind OS — Source Code Redundancy Register

**Document ID:** INDOS-AUDIT-SRC-REGISTER-001  
**Audit Date:** 2026-11-24  
**Standard:** Ind OS Development Bible v1.0.0.0 / v1.1.0.0, Rules N-01, N-02, N-04, N-13  

---

## 1. Executive Summary

This register catalogs every confirmed and potential source-code redundancy finding with exact line ranges, symbol identifiers, affected line counts, classification, and recommended disposition. Findings are divided into:
* **Confirmed Redundant Code:** Demonstrably duplicated, dead, or orphaned code with 0 callers and 0 requirement justification.
* **Conflicting / Synthetic Code:** Code containing hardcoded mock passes, fake hashes, or simulated audits contradicting the Development Bible.
* **Potential Redundant / Draft Code:** Subsystem stubs, Phase 11 application logic in UX, or unused API completeness helpers requiring founder decision.

---

## 2. Line-Level Redundancy Register

| File | Lines | Symbols | Line Count | Classification | Bible Reference | Evidence | Dependencies | Recommendation | Confidence |
|---|---|---|:---:|:---:|---|---|---|:---:|:---:|
| `tools/test_firmware.rs` | 1–2540 | `ilitek_crc, ilitek_firmware, ilitek_iram_loader` | 2,540 | **Confirmed** | N/A (Broken) | Directly imports `../kernel/src/hal/touch/` which was purged in commit efe308b; file cannot compile or link. | Zero callers; orphaned standalone test harness. | **Remove candidate** | High |
| `kernel/src/userspace/core_libs.rs` | 1–108 | `AllocError, KernelUserHeap, KernelCapToken, KernelIpcClient` | 108 | **Confirmed** | REQ-USE-202, §6.1 | Exact in-kernel duplicate of userspace/libindus/src/alloc.rs and ipc.rs. Microkernel must not run user libraries in EL1. | Called only by kernel/src/userspace/qa.rs and quality.rs. | **Remove candidate** | High |
| `kernel/src/userspace/devmgr.rs` | 1–380 | `KernelDeviceManager, KernelHardwareDescriptor, KernelDeviceType, plug_virtio_device` | 380 | **Confirmed** | REQ-USE-203, §6.1 | In-kernel duplicate of userspace/devmgr/src/. Drivers belong in EL0 per Bible §6.1 microkernel mandate. | Called by kernel/src/userspace/qa.rs and verification.rs:3157. | **Remove candidate** | High |
| `kernel/src/userspace/devx.rs` | 1–84 | `KernelTextBuffer, KernelRemoteShellBridge, KernelEditError` | 84 | **Confirmed** | SP-38, §6.1 | In-kernel duplicate of userspace/edit/src/buffer.rs. | Called by kernel/src/userspace/qa.rs and verification.rs:3464. | **Remove candidate** | High |
| `kernel/src/userspace/init.rs` | 1–405 | `KernelInitSubsystem, ServiceManifest, RestartPolicy, Runlevel, ServiceProcess, BootStageRecord` | 405 | **Confirmed** | REQ-USE-201, §6.1 | In-kernel duplicate of userspace/init/src/graph.rs, manifest.rs, and supervisor.rs. | Called by verification.rs:2892, qa.rs, quality.rs. | **Remove candidate** | High |
| `kernel/src/userspace/logd.rs` | 1–227 | `KernelLogBus, KernelRedactionFilter, KernelWhyEngine, KernelLogLevel` | 227 | **Confirmed** | REQ-USE-204, §6.1 | In-kernel duplicate of userspace/logd/src/bus.rs, filter.rs, and why.rs. | Called by qa.rs, verification.rs:3316. | **Remove candidate** | High |
| `kernel/src/userspace/qa.rs` | 1–167 | `KernelUserJourneyRunner, KernelSoakHarness, journey_1..5` | 167 | **Confirmed** | REQ-QA-201, §6.1 | In-kernel duplicate of userspace/testsuite/src/journeys.rs and soak.rs. | Called by verification.rs:3518. | **Remove candidate** | High |
| `kernel/src/userspace/quality.rs` | 1–96 | `KernelQualityAuditor, KernelResourceAudit, KernelManifestAudit` | 96 | **Confirmed** | REQ-QA-201, §6.1 | In-kernel synthetic audit harness returning simulated compliance. | Called by verification.rs:3574. | **Remove candidate** | High |
| `kernel/src/userspace/shell.rs` | 1–282 | `KernelShellParser, KernelShellSession, parse_command, execute_pipeline` | 282 | **Confirmed** | SP-35, §6.1 | In-kernel duplicate of userspace/shell/src/parser.rs and pipeline.rs. | Called by qa.rs, verification.rs:3239. | **Remove candidate** | High |
| `kernel/src/userspace/store.rs` | 1–223 | `KernelSettingsAndConsentStore, KernelConsentRecord, set_setting, get_setting` | 223 | **Confirmed** | REQ-USE-206, §6.1 | In-kernel duplicate of userspace/store/src/consent.rs. | Called by qa.rs, verification.rs:3388. | **Remove candidate** | High |
| `kernel/src/userspace/mod.rs` | 1–64 | `Module re-exports for in-kernel userspace` | 64 | **Confirmed** | §6.1 | Root module re-exporting in-kernel mock userspace. | Imported by kernel/src/main.rs and verification.rs. | **Remove candidate** | High |
| `kernel/src/userspace/runtime.rs` | 1–197 | `launch_autonomous_runtime` | 197 | **Potential** | SP-42 | Dispatches embedded machine code from user_trap.s into EL0; should transition to loading /bin/init INDBIN. | Called by kernel/src/main.rs:172. | **Investigate / Refactor** | Medium |
| `kernel/src/verification.rs` | 2892–3627 | `Stages 106 to 151 (SP-32 to Gate G5)` | 735 | **Confirmed** | §8.11, §8.13, Gate G5 | Executes unit tests of in-kernel userspace mock structs inside kernel boot rather than testing real EL0 processes. | Called by kernel_main_higher_half. | **Remove candidate (relocate to userspace/testsuite)** | High |
| `userspace/ux/src/formal_proof_ci.rs` | 1–76 | `FormalProofSolver, FORMAL_PROOF_CHECKSUM = 0x5E8C_31A9` | 76 | **Confirmed** | REQ-SEC-106, Rule N-02, N-13 | Synthetic mock proof engine comparing against hardcoded static hash to fake formal verification pass. | Zero production callers; unreferenced stub. | **Remove candidate** | High |
| `userspace/ux/src/external_audit.rs` | 1–75 | `ExternalAuditTracker, TOTAL_AUDIT_FINDINGS = 12` | 75 | **Confirmed** | REQ-SEC-109, Rule N-02, N-13 | Hardcoded array of 12 static audit findings with fake CVE IDs claiming audit is 100% closed. | Zero production callers; unreferenced stub. | **Remove candidate** | High |
| `userspace/ux/src/redteam_campaign.rs` | 1–81 | `RedTeamHarness, TOTAL_ATTACK_VECTORS = 25` | 81 | **Confirmed** | REQ-SEC-110, Rule N-02, N-13 | Hardcoded array of 25 static test results all initialized to neutralized: true. | Zero production callers; unreferenced stub. | **Remove candidate** | High |
| `userspace/ux/src/production_ops.rs` | 1–86 | `ProductionOpsUpdateManager, EXPECTED_SIGNING_KEY_ID = 0x1A2B_3C4D` | 86 | **Confirmed** | REQ-OPS-101, Rule N-02 | Hardcoded mock update manager requiring static key 0x1A2B_3C4D and checksum 0x98A1_4C2F. | Zero production callers; unreferenced stub. | **Remove candidate** | High |
| `userspace/ux/src/formal_delegation.rs` | 1–132 | `FormalDelegationEngine, verify_lattice` | 132 | **Confirmed** | REQ-SEC-106 | Mock simulation of capability lattice traversal with fixed loops. | Zero production callers; unreferenced stub. | **Remove candidate** | High |
| `userspace/ux/src/formal_revocation.rs` | 1–102 | `FormalRevocationEngine, verify_cascade` | 102 | **Confirmed** | REQ-SEC-106 | Mock simulation of revocation cascade traversal. | Zero production callers; unreferenced stub. | **Remove candidate** | High |
| `userspace/init/src/g10_audit.rs` | 1–94 | `GateG10Auditor, GATE_G10_CAP_TOKEN = 0x8000_00BA` | 94 | **Confirmed** | §8.17, Gate G10, Rule N-13 | Synthetic gate auditor module falsely ratifying Gate G10 with hardcoded all-passed checks. | Zero callers in init/src/main.rs. | **Remove candidate** | High |
| `userspace/init/src/g9_audit.rs` | 1–82 | `GateG9Auditor, CAP_GATE_G9_RATIFY = 0x0000_1090` | 82 | **Confirmed** | §8.15, Gate G9, Rule N-13 | Synthetic gate auditor module faking Gate G9 hardware ratification. | Zero callers in init/src/main.rs. | **Remove candidate** | High |
| `userspace/init/src/g9_5_audit.rs` | 1–83 | `GateG9_5Auditor, CAP_GATE_G9_5_RATIFY` | 83 | **Confirmed** | §8.16, Gate G9.5, Rule N-13 | Synthetic gate auditor module faking Gate G9.5 performance ratification. | Zero callers in init/src/main.rs. | **Remove candidate** | High |
| `userspace/init/src/recovery_audit.rs` | 1–90 | `RecoveryAuditEngine, SAHARA_HELLO_CMD` | 90 | **Potential** | §8.15 | Static recovery mode simulator compiled into init daemon. | Zero callers in init/src/main.rs. | **Investigate / Relocate to tools** | Medium |
| `userspace/init/src/g9_pack.rs` | 1–104 | `G9PackEngine, G9_MANIFEST_HASH_CRC32` | 104 | **Potential** | §8.15 | Static evidence pack checker compiled into init daemon. | Zero callers in init/src/main.rs. | **Investigate / Relocate to CI** | Medium |
| `userspace/init/src/g5_hw.rs` | 1–148 | `G5HwCoordinator, G5ProcessInfo` | 148 | **Potential** | Gate G5 | G5 hardware coordinator stub compiled into init daemon. | Zero callers in init/src/main.rs. | **Investigate** | Medium |
| `userspace/init/src/endurance_soak.rs` | 1–95 | `EnduranceSoakEngine, SOAK_TOTAL_CYCLES = 1000` | 95 | **Potential** | Gate G9 | In-init soak engine stub compiled into init daemon. | Zero callers in init/src/main.rs. | **Investigate / Relocate to testsuite** | Medium |
| `userspace/ux/src/messages_core.rs` | 1–482 | `MessagesCoreEngine, CAP_APP_SMS_SEND, CAP_APP_SMS_RECEIVE` | 482 | **Potential** | REQ-APP-MSG-001..003 | Phase 11 SMS application engine placed inside UX crate rather than standalone app in apps/. | Zero callers in uxd binary. | **Requires Founder Decision** | Medium |
| `userspace/ux/src/messages_mms.rs` | 1–537 | `MmsEngine, MmsMessage, CAP_APP_MMS_TRANSPORT` | 537 | **Potential** | REQ-APP-MSG-010 | Phase 11 MMS transport stub placed inside UX crate. | Zero callers in uxd binary. | **Requires Founder Decision** | Medium |
| `userspace/ux/src/messages_search.rs` | 1–738 | `MessageSearchIndex, IndexedMessage, SearchQuery` | 738 | **Potential** | REQ-APP-MSG-008 | Phase 11 local message search index placed inside UX crate. | Zero callers in uxd binary. | **Requires Founder Decision** | Medium |
| `userspace/ux/src/messages_suraksha.rs` | 1–453 | `SurakshaShield, OtpBlackoutRule, ScamFilter` | 453 | **Potential** | REQ-APP-MSG-005..006 | Phase 11 banking OTP shield placed inside UX crate. | Zero callers in uxd binary. | **Requires Founder Decision** | Medium |
| `userspace/ux/src/phone_call.rs` | 1–515 | `PhoneCallEngine, CallState, CAP_APP_TELEPHONY_CALL` | 515 | **Potential** | REQ-APP-PHONE-001..003 | Phase 11 cellular call engine placed inside UX crate. | Zero callers in uxd binary. | **Requires Founder Decision** | Medium |
| `userspace/ux/src/phone_mgmt.rs` | 1–520 | `EmergencyCallManager, DialPadEngine` | 520 | **Potential** | REQ-APP-PHONE-004..006 | Phase 11 emergency dialer engine placed inside UX crate. | Zero callers in uxd binary. | **Requires Founder Decision** | Medium |
| `userspace/ux/src/phone_audio.rs` | 1–500 | `PhoneAudioRoutingEngine, AudioRoute` | 500 | **Potential** | REQ-APP-PHONE-007..008 | Phase 11 telephony audio routing placed inside UX crate. | Zero callers in uxd binary. | **Requires Founder Decision** | Medium |
| `kernel/src/arch/aarch64/cpu.rs` | 256–259 | `has_bbm_tlbi_erratum` | 4 | **Potential** | §8.7 | CPU erratum detection helper defined but not called. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/audit/log.rs` | 104–106 | `last_entry` | 3 | **Potential** | §8.9 | Audit log query helper defined but not called. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/capability/namespace.rs` | 76–81 | `lookup_mut` | 6 | **Potential** | §8.9 | Mutable capability lookup helper. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/capability/table.rs` | 81–89 | `is_object, kobject_id` | 9 | **Potential** | §8.9 | Object query helpers. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/capability/table.rs` | 121–127 | `insert_at` | 7 | **Potential** | §8.9 | Direct slot insertion helper. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/driver_framework/device_manager.rs` | 180–186 | `unbind_driver` | 7 | **Potential** | §8.7 | Device unbind helper. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/driver_framework/device_manager.rs` | 217–224 | `find_device_by_name` | 8 | **Potential** | §8.7 | Device lookup by string name. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/driver_framework/dma_broker.rs` | 159–165 | `revoke_window` | 7 | **Potential** | §8.7 | DMA window revocation helper. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/driver_framework/dma_broker.rs` | 184–190 | `get_window` | 7 | **Potential** | §8.7 | DMA window getter. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/driver_framework/irq_broker.rs` | 158–164 | `unsubscribe` | 7 | **Potential** | §8.7 | IRQ broker unsubscribe helper. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/driver_framework/protocol.rs` | 112–118 | `irq_notification` | 7 | **Potential** | §8.7 | Driver protocol IRQ helper. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/driver_framework/reference/virtio_blk.rs` | 109–115 | `handle_ipc_message` | 7 | **Potential** | §8.7 | Reference block driver IPC dispatch. | Zero call sites in repo. | **Retain (Reference Driver)** | High |
| `kernel/src/drivers/pl011.rs` | 147–152 | `read_byte` | 6 | **Potential** | §8.7 | Serial console input helper. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/drivers/timer.rs` | 73–78 | `disable_timer` | 6 | **Potential** | §8.7 | ARM Generic Timer disable helper. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/ds/intrusive_list.rs` | 23–25 | `is_linked` | 3 | **Potential** | §8.7 | Node linkage check helper. | Zero call sites in repo. | **Retain (Data Structure)** | High |
| `kernel/src/ds/intrusive_list.rs` | 74–80 | `push_front` | 7 | **Potential** | §8.7 | Intrusive list prepend helper. | Zero call sites in repo. | **Retain (Data Structure)** | High |
| `kernel/src/fs/crc32.rs` | 26–32 | `crc32c_update` | 7 | **Potential** | §8.7 | CRC-32C update accumulator. | Zero call sites in repo. | **Retain (Utility)** | High |
| `kernel/src/fs/indfs.rs` | 469–473 | `is_clean` | 5 | **Potential** | §8.7 | Filesystem clean shutdown flag query. | Zero call sites in repo. | **Retain (Filesystem)** | High |
| `kernel/src/hal/platform/qcom_watchdog.rs` | 39–45 | `early_pet_physical` | 7 | **Potential** | §8.15 | Secondary physical watchdog pet helper. | Zero call sites in repo. | **Retain (Hardware Bring-up)** | High |
| `kernel/src/hal/platform/touch_controller_core.rs` | 111–117 | `map_bus` | 7 | **Potential** | §8.15 | Touch bus mapping helper. | Zero call sites in repo. | **Retain (Hardware Bring-up)** | High |
| `kernel/src/hal/platform/touch_controller_core.rs` | 162–167 | `is_touch_down` | 6 | **Potential** | §8.15 | Touch state query helper. | Zero call sites in repo. | **Retain (Hardware Bring-up)** | High |
| `kernel/src/logger.rs` | 20–28 | `set_log_level, get_log_level` | 9 | **Potential** | §8.7 | Kernel logger level getters/setters. | Zero call sites in repo. | **Retain (API Completeness)** | High |
| `kernel/src/mm/address_space.rs` | 31–42 | `is_kernel_address, phys_to_virt` | 12 | **Potential** | §8.7 | Address space classification helpers. | Zero call sites in repo. | **Retain (Memory Management)** | High |
| `kernel/src/mm/address_space.rs` | 101–125 | `new_bootstrap, set_quota_kb, allocated_kb` | 25 | **Potential** | §8.7 | Address space quota management. | Zero call sites in repo. | **Retain (Memory Management)** | High |
| `kernel/src/mm/frame.rs` | 162–166 | `is_frame_allocated` | 5 | **Potential** | §8.7 | Bitmap frame allocation checker. | Zero call sites in repo. | **Retain (Memory Management)** | High |
| `kernel/src/mm/slab.rs` | 205–215 | `active_objects, slots_per_page` | 11 | **Potential** | §8.7 | Slab cache inspection helpers. | Zero call sites in repo. | **Retain (Memory Management)** | High |
| `kernel/src/mm/slab.rs` | 323–330 | `cache_for_size` | 8 | **Potential** | §8.7 | Slab cache lookup helper. | Zero call sites in repo. | **Retain (Memory Management)** | High |
| `kernel/src/object/table.rs` | 220–275 | `get_process_mut, get_endpoint, get_endpoint_mut, get_memory_region, get_memory_region_mut, get_irq, get_irq_mut` | 56 | **Potential** | §8.7 | Typed kernel object downcast getters. | Zero call sites in repo. | **Retain (Kernel Object Model)** | High |
| `kernel/src/policy/engine.rs` | 33–50 | `add_rule, remove_rule` | 18 | **Potential** | §8.9 | Dynamic policy rule mutators. | Zero call sites in repo. | **Retain (Security Policy)** | High |
| `kernel/src/policy/rule.rs` | 138–142 | `require_consent` | 5 | **Potential** | §8.9 | Consent policy requirement builder. | Zero call sites in repo. | **Retain (Security Policy)** | High |
| `kernel/src/smp/core.rs` | 126–130 | `get_features` | 5 | **Potential** | §8.7 | CPU feature query helper. | Zero call sites in repo. | **Retain (SMP Architecture)** | High |
| `kernel/src/sync/spinlock.rs` | 41–48 | `try_lock` | 8 | **Potential** | §8.7 | Non-blocking spinlock acquisition. | Zero call sites in repo. | **Retain (Synchronization)** | High |
| `kernel/src/task/manager.rs` | 76–80 | `set_next_pid` | 5 | **Potential** | §8.7 | Process manager PID counter override. | Zero call sites in repo. | **Retain (Task Management)** | High |
| `kernel/src/task/process.rs` | 114–118 | `set_priority` | 5 | **Potential** | §8.7 | Process priority mutator. | Zero call sites in repo. | **Retain (Task Management)** | High |
| `kernel/src/task/scheduler.rs` | 135–148 | `revoke_capability_by_badge, has_ready_processes` | 14 | **Potential** | §8.7 | Scheduler query and badge revocation. | Zero call sites in repo. | **Retain (Scheduler)** | High |
| `kernel/src/vfs/mount.rs` | 92–98 | `find_mount` | 7 | **Potential** | §8.7 | VFS mount point lookup helper. | Zero call sites in repo. | **Retain (VFS)** | High |

---

## 3. Quantitative Summary of Source Redundancies

* **Confirmed Redundant Source Lines:** **5,263 lines** (tools/test_firmware.rs: 2,540 lines + kernel/src/userspace duplicate modules: 1,887 lines + verification mock stages: 735 lines + UX mock modules: 101 lines).
* **Conflicting / Synthetic Mock Lines:** **873 lines** (formal proofs, external audit, redteam campaign, production ops, gate G10/G9/G9.5 auditors).
* **Potential Redundant / Phase 11 Draft Stubs:** **4,194 lines** (Messages app stubs: 2,210 lines + Phone app stubs: 1,535 lines + init gate stubs: 449 lines).
* **Unreferenced API Completeness Lines (Kernel):** **308 lines** across 53 helper functions (retained for subsystem completeness).