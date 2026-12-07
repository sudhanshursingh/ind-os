# Ind OS

A sovereign, pure-Rust microkernel operating system built from scratch (`IndK` ARM64 dual-granule microkernel: 16 KB `TTBR1_EL1` kernel / 4 KB `TTBR0_EL1` userspace, zero external crates in TCB).

## Verified Current Baseline (`2026-11-28`)

- **Target Hardware:** Motorola Moto G60 (`hanoip`, Qualcomm SM7150 / Snapdragon 732G) booted non-destructively via `fastboot boot` (RAM-only, `Rule N-06`).
- **Physical Touch & Display Milestone (`indos-touchscreen-operational-2026-11-28` / `29e34ad`):** `1080x2460` `simplefb` scanout and `Ilitek ILI7807S` TDDI capacitive touch (`90,624B` 3-block IRAM download + DMA1 CRC-32 + Tag `0xB0` relocation + QUPv3 SE6 SPI + GPIO9 dual-edge) are verified working on hardware.
- **Experience Foundation (`UX-01..UX-05`):**
  - `UX-01`..`UX-05` (`Warm Ivory` system shell, notifications/DND/AIS kill-switch, FNV-1a settings/2-tap consent, 6-state app slots + Recents/Notes/Why, and SemanticTree/`100–400%` Magnifier/Switch parity) are implemented inside EL1 `kernel/src/ui/` (`#![forbid(unsafe_code)]`, zero heap), host-tested (`41/41` emulator UI + `130/130` `userspace/ux`), and **Founder-confirmed physically exercised on Moto G60 (`2026-11-28`)**.
  - Underlying gaps remain open: hardware perf benchmarks (`G9.5`), kernel `AUDIT_LOG`/`CONSENT_BROKER` UI wiring, real EL0 `uxd` syscalls (`DEF-001`), live EL0 `aisd`, and QEMU CI (`SP-01/SP-03`).
- **Unimplemented Hardware on `hanoip`:** UFS NAND write (RO guard `INV-UFS-JRN-003` active), PMIC/battery gauge, USB data, Wi-Fi, Bluetooth, cellular, audio, camera, sensors, and biometrics remain `UNAVAILABLE`.

## Authoritative Documents

- **Engineering Knowledge Entry Point (`EAO-02`):** [AGENTS.md](AGENTS.md) -> [docs/engineering/INDEX.md](docs/engineering/INDEX.md) -> [docs/engineering/ACTIVE_WORK.md](docs/engineering/ACTIVE_WORK.md)
- **Constitution & Requirements:** [Ind_OS_Development_Bible_v1.0.0.0.md](file:///Users/dhan/IndOS/Ind_OS_Development_Bible_v1.0.0.0.md) (reconciled via [docs/engineering/bible/CURRENT_DIRECTION.md](docs/engineering/bible/CURRENT_DIRECTION.md))
- **Master Phase, Gate & Sprint Ledger (`SP-00..SP-184`):** [docs/audits/UPDATED_SPRINT_STATUS.md](file:///Users/dhan/IndOS/docs/audits/UPDATED_SPRINT_STATUS.md)
- **Authorizations & Priority Reset:** [docs/audits/UPDATED_SPRINT_AUTHORIZATION_STATUS.md](file:///Users/dhan/IndOS/docs/audits/UPDATED_SPRINT_AUTHORIZATION_STATUS.md)
- **Debt & Improvement Action Register:** [docs/audits/IMPROVEMENT_AND_DEBT_REGISTER.md](file:///Users/dhan/IndOS/docs/audits/IMPROVEMENT_AND_DEBT_REGISTER.md)
- **Hardware Compatibility Matrix:** [docs/architecture/hardware-compatibility-matrix.md](file:///Users/dhan/IndOS/docs/architecture/hardware-compatibility-matrix.md)
- **Experience Architecture, Design System & Roadmap:** [INDOS_EXPERIENCE_ARCHITECTURE.md](file:///Users/dhan/IndOS/INDOS_EXPERIENCE_ARCHITECTURE.md), [INDOS_UX_DESIGN_SYSTEM.md](file:///Users/dhan/IndOS/INDOS_UX_DESIGN_SYSTEM.md), [INDOS_UX_ROADMAP.md](file:///Users/dhan/IndOS/INDOS_UX_ROADMAP.md)
- **Frozen Touch Milestone Anchor:** [INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md](file:///Users/dhan/IndOS/INDOS_TOUCHSCREEN_MILESTONE_ACCEPTANCE.md)

## Build & Validation Commands

```bash
make check                                                           # Cross-check kernel & core userspace crates
make kernel                                                          # Build QEMU virt ARM64 kernel ELF/BIN
make kernel-hanoip                                                   # Build & package Moto G60 RAM-boot image
make kernel-hanoip-mmudiag                                           # Build & package Moto G60 MMU diagnostic image
make perf-check                                                      # Static zero-heap/unsafe UX check + perf_budget tests
make test-harness                                                    # QEMU test harness self-test
cargo test --lib --manifest-path userspace/ux/Cargo.toml             # Host userspace/ux unit suite (130 tests)
rustc --edition 2021 --test tools/emulator_ui_test.rs -o target/emulator_ui_test && ./target/emulator_ui_test
```
