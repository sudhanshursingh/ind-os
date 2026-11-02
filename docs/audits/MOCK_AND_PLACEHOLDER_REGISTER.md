# Mock and Placeholder Implementation Register

**Document ID:** INDOS-AUDIT-003  
**Date:** 2026-11-01  
**Author:** Principal Operating System Engineer & Repository Integrity Auditor  
**Audit Scope:** `kernel/src/hal/platform/`, `kernel/src/hal/touch/`, `kernel/src/drivers/`, `userspace/`, `ci/`, `apps/`, `ais/`

---

## 1. Executive Summary

This register catalogs all subsystem modules, device drivers, and verification scripts in the repository, categorizing each into:
* **Genuine:** Functional implementation directly interacting with hardware registers, processor state, or verified data structures.
* **Partial:** Functional implementation under active bring-up, but incomplete or failing certain Definition of Done criteria.
* **Mock:** Implementation returning simulated, hardcoded, or synthetic states with no genuine underlying hardware, proof, or network execution.
* **Placeholder:** Empty scaffold or unstarted directory reserved for future phases.

---

## 2. Comprehensive Component Register

| File Path | Purpose | Classification | Production Usage | Evidence | Risk | Action | Dependencies |
|---|---|:---:|:---:|---|---|:---:|---|
| `kernel/src/hal/platform/hanoip_display.rs` | Moto G60 1080x2460 simplefb rasterization & HUD | **Genuine** | **Yes** | Displays boot animation and multi-card HUD on phone display | Low | **Retain** | `hanoip.rs`, `interactive_shell_core.rs` |
| `kernel/src/hal/platform/interactive_shell_core.rs` | Multi-card shell state machine & button events | **Genuine** | **Yes** | Switches cards on Assistant key and Volume button presses | Low | **Retain** | `hanoip_display.rs`, `touch_controller_core.rs` |
| `kernel/src/hal/platform/touch_controller_core.rs` | Moto G60 Ilitek touch controller driver | **Partial** | **Yes** | Configures TLMM GPIOs, reads telemetry HUD; digitizer touches = 0 | High (claiming working touch) | **Retain & Develop** | `hanoip_display.rs`, `kernel/src/hal/touch/` |
| `kernel/src/hal/touch/ilitek_iram_loader.rs` | Native Rust Ilitek IRAM firmware bootloader | **Partial** | **Unverified** | 56 KB native protocol implementation; SPI transfer unconfirmed | Medium | **Retain & Develop** | `ilitek_crc.rs`, `firmware_asset.rs` |
| `kernel/src/hal/touch/ilitek_crc.rs` | MPEG-2 CRC-32 calculator for Ilitek firmware blocks | **Genuine** | **Yes** | Verified against stock Intel HEX firmware CRC hashes | Low | **Retain** | `ilitek_iram_loader.rs`, `tools/test_firmware.rs` |
| `kernel/src/hal/platform/qemu_virt.rs` | QEMU ARM64 virt platform HAL backend | **Genuine** | **Yes** | Drives PL011 UART and GICv2 on QEMU | Low | **Retain** | `kernel/src/hal/mod.rs` |
| `kernel/src/hal/platform/hanoip.rs` | Moto G60 Snapdragon 732G memory map & MMIO bases | **Genuine** | **Yes** | Supplies physical bases for display, TLMM, and timer | Low | **Retain** | `hanoip_display.rs`, `touch_controller_core.rs` |
| `kernel/src/hal/platform/formal_delegation_core.rs` | Capability delegation monotonicity simulation | **Mock** | **No** | 64-element array simulating formal capability proofs | Critical (false claim of formal proof) | **Isolate** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/formal_revocation_core.rs` | Capability revocation cascade simulation | **Mock** | **No** | Fixed tree array simulating revocation proofs | Critical (false claim of formal proof) | **Isolate** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/formal_proof_ci_core.rs` | Formal solver hash validator simulation | **Mock** | **No** | Compares against static hash `0x5E8C_31A9` | Critical (false claim of formal verification) | **Isolate** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/external_audit_core.rs` | External security audit triage simulation | **Mock** | **No** | Hardcoded `closed_count = 12` | Critical (false claim of closed external audit) | **Isolate** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/redteam_campaign_core.rs` | Red-team penetration campaign simulation | **Mock** | **No** | Hardcoded `neutralized_count = 25` | Critical (false claim of adversarial immunity) | **Isolate** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/ufs_core.rs` | Qualcomm UFS 2.2 storage controller driver | **Mock** | **No** | In-memory dummy struct without SCSI/UFS HCI MMIO | High (false claim of device storage) | **Isolate & Replace** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/ufs_resilience_core.rs` | UFS power-loss resilience simulation | **Mock** | **No** | In-memory dummy journal array | High (false claim of crash consistency on device) | **Isolate** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/pmic_spmi_core.rs` | Qualcomm PM7150 PMIC & SPMI bus driver | **Mock** | **No** | Returns static ACK without SPMI bus register writes | High (false claim of PMIC control) | **Isolate & Replace** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/battery_gauge_core.rs` | Fuel gauge and battery charging driver | **Mock** | **No** | Returns static 3950 mV without PMIC ADC readout | High (false claim of battery accounting) | **Isolate & Replace** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/thermal_mgmt_core.rs` | Thermal sensor & throttling driver | **Mock** | **No** | Returns static 42,000 mC without TSENS MMIO | High (false claim of thermal protection) | **Isolate & Replace** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/usb_dwc3_core.rs` | Qualcomm USB 3.0 / DWC3 controller driver | **Mock** | **No** | State flags without DWC3 MMIO or endpoint rings | High (false claim of USB communication) | **Isolate & Replace** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/wifi_wcn3990_core.rs` | Qualcomm WCN3990 Wi-Fi driver | **Mock** | **No** | State machine enum with zero SMD or radio interaction | Critical (false claim of 802.11 connectivity) | **Isolate & Replace** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/bluetooth_hci_core.rs` | Qualcomm Bluetooth HCI driver | **Mock** | **No** | State machine enum with zero UART HCI transport | Critical (false claim of Bluetooth) | **Isolate & Replace** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/audio_codec_core.rs` | Qualcomm WCD9385 audio codec driver | **Mock** | **No** | Returns fixed constants `0x42`, `0x85` without SLIMbus MMIO | High (false claim of sound driver) | **Isolate & Replace** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/audio_pcm_core.rs` | Audio PCM stream buffer driver | **Mock** | **No** | Dummy memory buffer without DMA audio ring | High (false claim of audio playback) | **Isolate & Replace** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/sensor_imu_core.rs` | Bosch BMI260 IMU accelerometer/gyroscope driver | **Mock** | **No** | Returns static values without I2C/SPI sensor reads | High (false claim of IMU data) | **Isolate & Replace** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/sensor_als_prox_core.rs` | Ambient light & proximity sensor driver | **Mock** | **No** | Returns static constants without I2C sensor reads | High (false claim of ALS/proximity) | **Isolate & Replace** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/sensor_mag_core.rs` | Magnetometer compass driver | **Mock** | **No** | Returns static magnetic headings | High (false claim of compass) | **Isolate & Replace** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/sensor_hub_core.rs` | Unified sensor event hub | **Mock** | **No** | In-memory event array without physical interrupt wiring | High (false claim of sensor pipeline) | **Isolate** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/g9_audit_core.rs` | Gate G9 Hard-Stop auditor | **Mock** | **No** | Returns hardcoded all-criteria pass | Critical (false ratification of Gate G9) | **Isolate** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/g9_5_audit_core.rs` | Gate G9.5 Hard-Stop auditor | **Mock** | **No** | Returns hardcoded all-criteria pass | Critical (false ratification of Gate G9.5) | **Isolate** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/g10_audit_core.rs` | Gate G10 Hard-Stop auditor | **Mock** | **No** | Returns hardcoded all-criteria pass | Critical (false ratification of Gate G10) | **Isolate** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/production_ops_core.rs` | Production signing & dual-slot rollback rehearsal | **Mock** | **No** | Dummy CRC comparison | High (false claim of update ceremony) | **Isolate** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/hal/platform/beta_telemetry_core.rs` | Beta cohort planning & telemetry harness | **Mock** | **No** | In-memory packet flags | High (false claim of beta readiness) | **Isolate** | `kernel/src/hal/platform/mod.rs` |
| `kernel/src/drivers/gicv2.rs` | ARM GICv2 interrupt controller driver | **Genuine** | **Yes** | Programs real GICD and GICC MMIO registers | Low | **Retain** | `kernel/src/interrupts/mod.rs` |
| `kernel/src/drivers/timer.rs` | ARM Generic Timer physical timer driver | **Genuine** | **Yes** | Programs `CNTP_TVAL_EL0`, `CNTP_CTL_EL0` | Low | **Retain** | `kernel/src/interrupts/mod.rs` |
| `kernel/src/drivers/virtio.rs` | VirtIO block and network device driver | **Partial** | **Yes** | Parses VirtIO MMIO registers on QEMU | Low | **Retain** | `kernel/src/vfs/mod.rs` |
| `userspace/init/` | PID 1 init process with dependency graph | **Partial** | **Unverified** | Compiles; runs in spin loop; EL0 supervision pending | Medium | **Retain & Develop** | Workspace root |
| `userspace/libindus/` | Core user runtime library (`StaticVec`, `RingBuffer`) | **Genuine** | **Unverified** | Standalone zero-dependency no_std collection library | Low | **Retain** | Workspace root |
| `userspace/devmgr/` | Device manager userspace daemon | **Placeholder** | **No** | Skeleton structs compiling without hardware events | Medium | **Retain & Develop** | Workspace root |
| `userspace/shell/` | Command parser userspace shell | **Placeholder** | **No** | Token parser compiling without terminal I/O | Medium | **Retain & Develop** | Workspace root |
| `userspace/logd/` | Structured logging daemon | **Placeholder** | **No** | Ring buffer scaffold compiling without IPC client | Low | **Retain** | Workspace root |
| `userspace/store/` | Settings and consent store | **Placeholder** | **No** | Key-value store scaffold compiling without IPC | Low | **Retain** | Workspace root |
| `userspace/edit/` | Text editor spike | **Placeholder** | **No** | Text buffer scaffold compiling without screen I/O | Low | **Retain** | Workspace root |
| `userspace/testsuite/` | Integration test harness | **Placeholder** | **No** | Scripted journey scaffolds | Low | **Retain** | Workspace root |
| `userspace/ais/` | AIS model runtime sandbox | **Placeholder** | **No** | Tiny CPU tensor stub | Medium | **Retain & Develop** | Workspace root |
| `userspace/net/` | Network stack daemon | **Placeholder** | **No** | Packet header definitions | Medium | **Retain & Develop** | Workspace root |
| `userspace/ux/` | Surface compositing client | **Placeholder** | **No** | Drawing token types | Medium | **Retain & Develop** | Workspace root |
| `apps/` | Tier 1/2 Native mobile applications | **Placeholder** | **No** | Empty directory (`0 bytes`); 0% implemented | Critical (if claimed complete) | **Retain** | Workspace root |
| `ais/` | Standalone AIS subsystem | **Placeholder** | **No** | Empty directory (`0 bytes`); 0% implemented | Critical (if claimed complete) | **Retain** | Workspace root |

---

## 3. Recommended Architectural Isolation Strategy

1. **Keep Mock Files Decoupled From Kernel Main:**
   Now that `kernel/src/main.rs` lines 2851–8228 have been eliminated, none of the 23 mock modules in `kernel/src/hal/platform/` are executed during kernel boot.
2. **Prevent False Claims in CI:**
   The mock modules must not be imported into production binaries under the pretense that they represent functional hardware drivers.
3. **Future Real Implementation Path:**
   When true Qualcomm SM7150 UFS, SPMI PMIC, and WCN3990 drivers are authored in Phase 9, they will replace these mock stubs behind the uniform `KernelHal` trait interface.

