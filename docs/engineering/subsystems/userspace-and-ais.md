# Subsystem Guide: EL0 Userspace Daemons & Advisory AIS (`userspace-ais`)

- **Purpose:** Concise Level-2 reference for Ind OS's `11` standalone `no_std` EL0 workspace crates (`libindus`, `init`, `devmgr`, `logd`, `store`, `shell`, `edit`, `testsuite`, `ais`, `net`, `ux`) and the `AIS-ENF` architectural firewall.
- **Scope:** `userspace/*` (`130` `.rs` files across `11` crates) and [Cargo.toml](../../../Cargo.toml).
- **Last Updated:** `2026-12-07`
- **Status:** `ACTIVE — HOST & QEMU EL0 VERIFIED (hanoip EL0 Pending)`

## Authoritative Source Files & Key Symbols
- [userspace/libindus/src/lib.rs](../../../userspace/libindus/src/lib.rs) & [el0_abi.rs](../../../userspace/libindus/src/el0_abi.rs): `El0Req`, `El0Resp`, `IpcChannel`, `CapabilityToken`, `StaticVec`.
- [userspace/init/src/lib.rs](../../../userspace/init/src/lib.rs): `DependencyGraph`, `ServiceSupervisor`, `ColdBootEngine`, `EnduranceSoakEngine`.
- [userspace/devmgr/src/lib.rs](../../../userspace/devmgr/src/lib.rs), [logd/src/lib.rs](../../../userspace/logd/src/lib.rs), [store/src/lib.rs](../../../userspace/store/src/lib.rs), [shell/src/lib.rs](../../../userspace/shell/src/lib.rs), [edit/src/lib.rs](../../../userspace/edit/src/lib.rs), [testsuite/src/lib.rs](../../../userspace/testsuite/src/lib.rs): Core EL0 system daemons and acceptance suite.
- [userspace/ais/src/lib.rs](../../../userspace/ais/src/lib.rs) & [arm64_runtime.rs](../../../userspace/ais/src/arm64_runtime.rs): `ModelRuntimeSandbox`, `IntentBroker::process_intent_guarded`, `PolicyRegistry`, `PersonalMemoryStore`, `ExplanationEngineV1`, `AnomalySentinelV1`, `IndHardwareProfile`, `quantized_dot_i8_blocked` (`SP-96`).
- [userspace/net/src/lib.rs](../../../userspace/net/src/lib.rs) & [tls.rs](../../../userspace/net/src/tls.rs): IPv4/TCP/UDP/DHCP/DNS, `Firewall`, `Ceremony`, `DEF-004` TLS model.
- [userspace/ux/src/lib.rs](../../../userspace/ux/src/lib.rs) & [main.rs](../../../userspace/ux/src/main.rs): `uxd` EL0 daemon, `Compositor`, `ShellV2Engine`, `PerfBudgetAuditor`, plus `7` unlinked Phase 11 drafts (`messages_*`, `phone_*`).

## Dependencies & Invariants
- **Syscall Contract (`B-02`):** Every `userspace/*` binary builds to ELF64 -> `INDBIN` via [tools/build_el0_userspace.py](../../../tools/build_el0_userspace.py) and talks to IndK strictly via `SYS_YIELD=0..SYS_TIME_GET=15`.
- **Advisory AI (`DEC-002` / `Rule N-04`):** `indus-ais` has zero ambient authority; proposals pass through `IntentBroker`, `PolicyRegistry`, and kernel `ConsentBroker`/`AuditLog`.

## Tests & Verification
- **Tier 1:** `for c in init libindus devmgr shell logd store edit testsuite ais net ux; do cargo test --lib --manifest-path userspace/$c/Cargo.toml; done` (`153` host tests pass).
- **Tier 2:** `make el0-userspace`, `make perf-check`.
- **Tier 4:** `python3 ci/verify_g5.py`, `python3 ci/verify_g6.py`, `python3 ci/verify_g7.py`, QEMU `Stages 152 & 155`.

## Hardware Status & Known Limitations
- **Verified:** Host (`153/153`) + live multi-daemon EL0 execution on QEMU `Stage 155` (`DEBT-05` closed on QEMU).
- **Known Limitations:** EL0 daemons are not yet launched on physical Moto G60 (`DEBT-05` HW side); `ais/models/` carries no signed LLM weights (`PEN-008`); `userspace/net` has not yet linked external `rustls` (`DEC-004`); `7` `messages_*`/`phone_*` modules in `userspace/ux` are unlinked drafts.

## Related Documents
- [ARCHITECTURE_MAP.md](../knowledge-map/ARCHITECTURE_MAP.md)
- [DEPENDENCY_MAP.md](../knowledge-map/DEPENDENCY_MAP.md)
- [ARCHITECTURAL_DECISIONS.md](../bible/ARCHITECTURAL_DECISIONS.md)
