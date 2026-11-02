# Ind OS Architecture Specification: Trusted Consent Broker Subsystem v1

**Document Identifier:** `INDOS-SPEC-CON-01`  
**Classification:** Core Kernel Architecture / Security Spine Specification  
**Status:** Approved & Implemented (Sprint SP-21)  
**Governing Standard:** Ind OS Development Bible v1.0.0.0 (§8.9, §10, §14)  
**Invariants Enforced:** `INV-CON-001`  

---

## 1. Executive Summary

The Ind OS Trusted Consent Broker (`Consent Broker v1`) establishes an un-spoofable, kernel-mediated user consent pipeline within the IndK microkernel. Under the zero-ambient-authority architecture of Phase 3, high-privilege hardware operations (e.g., camera, microphone, secure element, sensitive AIS services) cannot be accessed purely by capability tokens without standing policy and explicit user authorization.

To eliminate vulnerabilities such as overlay clickjacking, synthetic input injection, and window hijacking, the Consent Broker binds directly to a dedicated, hardware-isolated display plane and enforces kernel-exclusive input preemption whenever a security prompt is active. Furthermore, it supports scoped/one-time authorizations, timeout fail-closed enforcement, and automatic consent invalidation upon capability revocation.

---

## 2. Normative Invariants

### `INV-CON-001`: Unspoofable Consent Surface & Hardware Input Isolation
> **Invariant Statement:** When a consent evaluation is active, the consent dialog displays exclusively on a hardware-isolated display plane (`PlaneId::HardwareIsolated`) inaccessible to userspace compositors and untrusted tasks. User input (touch, key events) is exclusively routed to the kernel-mediated consent handler. Any attempt by an untrusted user process to draw on the display plane or inject synthetic input while a consent prompt is active must be deterministically rejected with `EPERM`. Any denial, timeout, or invalid consent grant must fail closed (`granted_rights = NONE`). When an underlying capability is revoked, all associated active consent grants must be immediately invalidated.

---

## 3. Subsystem Architecture

The Consent Broker architecture is organized into kernel components:

```
+-------------------------------------------------------------------+
|                        IndK Microkernel                           |
|                                                                   |
|   +---------------------+        +----------------------------+   |
|   |  Policy Engine v1   |        |   Cryptographic Audit Log  |   |
|   | (NeedsConsent rule) |        |       (INV-AUD-001)        |   |
|   +----------+----------+        +-------------+--------------+   |
|              |                                 ^                  |
|              v                                 | (Audit Linkage)  |
|   +--------------------------------------------+--------------+   |
|   |             Consent Broker (ConsentBroker)                |   |
|   |  - request_consent() / request_consent_scoped()           |   |
|   |  - submit_decision()                                      |   |
|   |  - handle_timeout()                                       |   |
|   |  - consume_consent()                                      |   |
|   |  - revoke_consent_for_resource()                          |   |
|   +---------------------+-------------------------------------+   |
|                         |                                         |
|                         v                                         |
|   +-----------------------------------------------------------+   |
|   |             IsolatedSurface (INV-CON-001)                 |   |
|   |  - Hardware Display Plane: PlaneId::HardwareIsolated      |   |
|   |  - Hardware Input Preemption: input_exclusive = true      |   |
|   |  - Overlay / Injection Defense: 100% EPERM Rejection      |   |
|   +-----------------------------------------------------------+   |
+-------------------------------------------------------------------+
```

### 3.1 Components
1. **[`IsolatedSurface`](file:///Users/dhan/IndOS/kernel/src/consent/surface.rs):** Manages hardware-isolated display planes and input preemption.
2. **[`ConsentRecord`](file:///Users/dhan/IndOS/kernel/src/consent/record.rs):** Bounded data structure recording request metadata, rights requested, granted rights, decision, expiration, and audit sequence numbers.
3. **[`ConsentBroker`](file:///Users/dhan/IndOS/kernel/src/consent/broker.rs):** State machine managing the lifecycle of consent prompts, timeouts, consumption, revocation, and audit chaining.
4. **[`tests.rs`](file:///Users/dhan/IndOS/kernel/src/consent/tests.rs):** 6 in-kernel invariant test suites validating end-to-end consent security.

---

## 4. Consent Record Schema & Lifecycle States

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ConsentDecision {
    Pending = 0,
    Granted = 1,
    Denied = 2,
    TimedOut = 3,
    Revoked = 4,
}

pub struct ConsentRecord {
    pub consent_id: u64,
    pub requesting_pid: ProcessId,
    pub resource_id: u32,
    pub requested_rights: CapRights,
    pub granted_rights: CapRights,
    pub decision: ConsentDecision,
    pub timestamp: u64,
    pub expiration: u64,
    pub audit_seq: u64,
    pub is_one_time: bool,
    pub use_count: u32,
    pub max_uses: u32,
}
```

### 4.1 Scoped & One-Time Authorizations
- **`request_consent_scoped`:** Allows callers to bound consent by a time deadline (`timeout_duration`) and consumption limit (`max_uses`).
- **`consume_consent`:** Atomically checks validity (`is_valid_at(current_time)`) and increments `use_count`. If `use_count >= max_uses`, subsequent attempts fail closed (`Err`).
- **`revoke_consent_for_resource`:** Triggered during capability revocation to transition grants to `ConsentDecision::Revoked` with `granted_rights = CapRights::NONE`.

---

## 5. Defense Against Overlay & Input Injection (`INV-CON-001`)

During an active prompt:
1. **Overlay Rejection:** Any process with `caller_pid != 0` attempting to modify the surface or allocate framebuffers is rejected with `Err("EPERM: Access denied to isolated consent display surface (INV-CON-001)")`.
2. **Synthetic Input Rejection:** Any process with `caller_pid != 0` attempting to deliver synthetic touch or key events is rejected with `Err("EPERM: Synthetic input injection rejected during active consent prompt (INV-CON-001)")`.
3. **Audit Proof:** All consent lifecycle transitions are permanently recorded in the SHA-256 hash-chained audit log with sequence tags.

---

## 6. In-Kernel Invariant Test Suite (`kernel/src/consent/tests.rs`)

1. `test_con_001_consent_request_grant_lifecycle`: Request, prompt activation, grant, prompt deactivation, audit sequence linkage.
2. `test_con_002_consent_denial_fail_closed`: User denial sets rights to NONE and fails closed.
3. `test_con_003_consent_expiration_timeout`: Deadline expiration triggers TimedOut decision and fails closed.
4. `test_con_004_one_time_scoped_authorization`: One-time authorization allows exactly 1 consumption before exhausting.
5. `test_con_005_isolated_surface_anti_spoofing`: Untrusted overlay and synthetic input rejected during active prompt.
6. `test_con_006_revocation_invalidates_outstanding_consent`: Capability revocation transitions consent to Revoked.
