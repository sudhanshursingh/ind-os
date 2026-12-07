# Subsystem Guide: Security Spine, IPC, Task & Syscalls (`security`)

- **Purpose:** Concise Level-2 reference for IndK's Trusted Computing Base (`REQ-SEC-001`), capability tokens & attenuation, default-deny ENF policy engine, SHA-256 hash-chained audit log, ConsentBroker & UI bridge (`DEBT-03`), IPC, scheduling/SMP, `INDBIN` loader, and frozen EL0 syscall ABI (`0..15`).
- **Scope:** `kernel/src/{capability,object,policy,audit,consent,ipc,task,smp,loader,syscall,redteam,formal_models,userspace}/`.
- **Last Updated:** `2026-12-07`
- **Status:** `ACTIVE — HOST + QEMU VERIFIED (G10 External Audit Blocked)`

## Authoritative Source Files & Key Symbols
- [capability/table.rs](../../../kernel/src/capability/table.rs), [rights.rs](../../../kernel/src/capability/rights.rs), [namespace.rs](../../../kernel/src/capability/namespace.rs): `CapTable`, `CapRights::can_attenuate_to`, `CapNamespace`.
- [object/table.rs](../../../kernel/src/object/table.rs): `KObjectTable`, generation-checked handles.
- [policy/engine.rs](../../../kernel/src/policy/engine.rs), [rule.rs](../../../kernel/src/policy/rule.rs): `PolicyEngine::evaluate_at_version`, default-deny rules.
- [audit/log.rs](../../../kernel/src/audit/log.rs), [sha256.rs](../../../kernel/src/audit/sha256.rs): `AuditLog::record`, `AUDIT_EMERGENCY_RESERVE`, `Sha256::digest`.
- [consent/broker.rs](../../../kernel/src/consent/broker.rs), [surface.rs](../../../kernel/src/consent/surface.rs), [ui_bridge.rs](../../../kernel/src/consent/ui_bridge.rs): `ConsentBroker`, `IsolatedSurface`, `KERNEL_UI_SECURITY_HOOKS` (`DEBT-03`).
- [ipc/endpoint.rs](../../../kernel/src/ipc/endpoint.rs), [notification.rs](../../../kernel/src/ipc/notification.rs): `IpcEndpoint`, `CapFastCache`, `NotificationRegistry`.
- [syscall/mod.rs](../../../kernel/src/syscall/mod.rs): `handle_syscall` (`0..15`), `validate_user_buffer`, `UX_INPUT_QUEUE`.
- [task/scheduler.rs](../../../kernel/src/task/scheduler.rs), [smp/core.rs](../../../kernel/src/smp/core.rs), [loader/indbin.rs](../../../kernel/src/loader/indbin.rs), [userspace/runtime.rs](../../../kernel/src/userspace/runtime.rs): `Scheduler`, `CpuManager`, `load_indbin`, `launch_autonomous_runtime`.
- [formal_models.rs](../../../kernel/src/formal_models.rs): `SP-116..118` (`KERNEL_LOCK_EDGES` 14-lock DAG).

## Dependencies & Blast Radius
- **Security Inversion (`B-03`):** `consent/ui_bridge.rs` injects `UiSecurityHooks` into `kernel/src/ui/` so UI contains zero direct imports of TCB globals.
- **Lock Ordering (`B-04`):** Must preserve `CONSENT_BROKER (6) -> POLICY_ENGINE (7) -> AUDIT_LOG (8)`.
- **EL0 ABI (`B-02`):** `syscall/mod.rs` <-> `userspace/libindus/src/el0_abi.rs` is frozen across all `11` userspace crates.

## Tests & Verification
- **Tier 1:** `python3 ci/check_zero_ambient_authority.py`, `rustc --edition 2021 --test tools/verify_g10_models.rs -o /tmp/t_g10 && /tmp/t_g10` (`4` tests).
- **Tier 2:** `rustc --edition 2021 --test tools/security_spine_ui_test.rs -o /tmp/t_sec && /tmp/t_sec` (`53` tests).
- **Tier 4:** `python3 ci/verify_g3.py`, `python3 ci/verify_g5.py`, `python3 ci/verify_g10_internal.py`, QEMU `Stages 25..61, 152..156`.

## Hardware Status & Known Limitations
- **Verified:** Host + Docker QEMU `Stages 16C..156` (`DEBT-03` & `DEBT-05` closed on QEMU).
- **Known Limitations:** `hanoip` still executes UI in `EL1h` without `EL0` `uxd`/`initd` (`DEBT-05` HW side) and lacks physical `DEBT-03` device re-exercise (`DEBT-02`); external `G10` audit & theorem proofs (`SP-119..126`) remain blocked.

## Related Documents
- [DEPENDENCY_MAP.md](../knowledge-map/DEPENDENCY_MAP.md)
- [IMPROVEMENT_AND_DEBT_REGISTER.md](../../audits/IMPROVEMENT_AND_DEBT_REGISTER.md)
- [G10_EVIDENCE_MATRIX.md](../../audits/G10_EVIDENCE_MATRIX.md)
