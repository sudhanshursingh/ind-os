# IND OS — M0-B Telephony Service Fix Report

- **Date:** `2026-12-12 05:50 IST`
- **Task:** `M0-B` — `services::telephony` State Machine, Hangup vs. Mute Semantics, & Test Serialization Fix
- **Scope:** Strictly scoped to [`kernel/src/services/telephony.rs`](file:///Users/dhan/IndOS/kernel/src/services/telephony.rs) (`0` other source/build/driver files touched)

---

## 1. Root Cause Analysis

Direct code inspection and host execution of `tools/services_host_test.rs` established **two independent causes** behind the `telephony.rs:347` failure (`Err(TelephonyError::NoActiveCall)`) and call-lifecycle gaps:

1. **Confounded Global State Race When Run Without `--test-threads=1`:**
   - `TELEPHONY_SVC` (`telephony.rs:165`) is a process-wide global `Spinlock<TelephonyHardwareStatus>`.
   - Integration tests in [`tools/services_host_test.rs`](file:///Users/dhan/IndOS/tools/services_host_test.rs) serialize via `GLOBAL_SVC_GUARD`, whereas `services::telephony::tests` held no lock at all. Under default parallel `rustc --test` execution, `telephony_fails_honestly_when_qmi_voice_or_sim_offline` and `comms_net_telephony_and_messaging_services_integration` (`tools/services_host_test.rs:307`) overwrote `TELEPHONY_SVC.active_phase` to `FailedHardware` or `Ended` between `dial_call` (`line 345`) and `toggle_mute` (`line 347`), triggering `Err(TelephonyError::NoActiveCall)` (`86/87` or `84/87` vs `87/87` with `--test-threads=1`, which is why [`tools/engineering/context_router.py:174`](file:///Users/dhan/IndOS/tools/engineering/context_router.py#L174) and [`docs/engineering/VERIFICATION_TIERS.md:29`](file:///Users/dhan/IndOS/docs/engineering/VERIFICATION_TIERS.md#L29) mandate `--test-threads=1`).
2. **Conflated Hangup vs. Mute Semantics & Missing State Transitions Inside [`telephony.rs`](file:///Users/dhan/IndOS/kernel/src/services/telephony.rs):**
   - `end_active_call()` (`line 304`) and `toggle_mute()` (`line 321`) both checked identical `!g.active_phase.is_in_call()` (`Dialing | Alerting | Incoming | Active | Holding`), failing to distinguish call **cancellation/hangup** from voice-path **mute**.
   - `telephony.rs` exposed no transitions from `Dialing` to `Alerting`/`Active`/`Holding` or `Incoming`, making `CallPhase::Active` unreachable via public API and causing the unit test `telephony_validates_digits_and_tracks_call_lifecycle_when_ready` (`line 347`) to assume `toggle_mute()` succeeds immediately after `dial_call()` while still in `CallPhase::Dialing`.
   - `end_active_call()` did not clear `active_call_id = 0`, and `dial_call()` did not reset `muted = false` on fresh call entry or error cleanup.

---

## 2. Original vs. Corrected Behaviour

| Aspect | Original Behaviour | Corrected Behaviour |
| :--- | :--- | :--- |
| **Hangup (`end_active_call`)** | Allowed for `Dialing \| Alerting \| Incoming \| Active \| Holding`; cleared `muted`, left `active_call_id` stale | Uses `CallPhase::can_hangup()` (`Dialing \| Alerting \| Incoming \| Active \| Holding`); transitions cleanly to `Ended`, resets `active_call_id = 0` and `muted = false`; repeated hangup returns `Err(NoActiveCall)`. |
| **Mute (`toggle_mute`)** | Identical to `can_hangup` (`is_in_call()`): permitted muting in `Dialing`/`Alerting`/`Incoming` | Uses `CallPhase::can_mute()` (`Active \| Holding` only); returns `Err(TelephonyError::NoActiveCall)` in `Idle`, `Dialing`, `Alerting`, `Incoming`, `Ended`, and `FailedHardware` without modifying `muted`. |
| **Lifecycle Transitions** | Only `Idle -> Dialing -> Ended/FailedHardware` existed; `Active`, `Alerting`, `Incoming`, `Holding` unreachable | Added validated transitions: `receive_incoming_call()`, `mark_call_alerting()` (`Dialing -> Alerting`), `mark_call_active()` (`Dialing \| Alerting \| Incoming \| Holding -> Active`), `toggle_hold()` (`Active <-> Holding`). Invalid source states fail closed with `Err(NoActiveCall)`. |
| **Error / Dial Hygiene** | `dial_call()` left prior `muted` state intact on new dial and left stale `active_call_id` on failure | Clears `muted = false` on dial start and clears `active_call_id = 0` + `muted = false` on `FailedHardware`. |
| **Unit Test Serialization** | `telephony::tests` mutated global `TELEPHONY_SVC` concurrently without synchronization | Added static `TEST_SVC_GUARD: Spinlock<()>` serializing `telephony::tests::*` cleanly under `#![forbid(unsafe_code)]`. Note: full `services_host_test` integration binary still requires `--test-threads=1` because sibling modules (`audio`, `camera`, `location`) also share global statics. |

---

## 3. Files Modified & Diff Summary

- **Modified Source File (1):** [`kernel/src/services/telephony.rs`](file:///Users/dhan/IndOS/kernel/src/services/telephony.rs) (`+139 / -4` relative to `M0-A` working-tree baseline):
  - Added `CallPhase::can_hangup()` and `CallPhase::can_mute()`.
  - Hardened `dial_call()` and `end_active_call()` state cleanup (`active_call_id = 0`, `muted = false`).
  - Added `receive_incoming_call()`, `mark_call_alerting()`, `mark_call_active()`, `toggle_hold()`.
  - Updated `toggle_mute()` to enforce `can_mute()`.
  - Serialized `mod tests` via `TEST_SVC_GUARD`, updated `telephony_validates_digits_and_tracks_call_lifecycle_when_ready` (advancing `Dialing -> Alerting -> Active -> Holding -> Ended` cleanly with pre-connect mute rejection and active/held mute toggling), and added `telephony_distinguishes_dialing_hangup_from_mute_and_rejects_invalid_transitions`.
- **Preserved / Untouched:**
  - `git diff --stat 29e34ad -- kernel/src/hal/platform/{geni_spi,ilitek_tddi,touch_controller_core}.rs`: `0 B`.
  - `git diff --stat -- kernel/src/hal/platform/ufs_hanoip.rs userspace/`: `0 B` relative to `M0-A` baseline.

---

## 4. Verification Results

| Check / Command | Before `M0-B` | After `M0-B` |
| :--- | :--- | :--- |
| `rustc --edition 2021 --test tools/services_host_test.rs -o /tmp/indos_svc_fixed && /tmp/indos_svc_fixed --test-threads=1` | `87 passed; 0 failed` (when serialized); `84 passed; 3 failed` (`telephony.rs:347` etc. in unserialized multi-thread run) | **`88 passed; 0 failed`** (`0.08 s`) — includes all `87` existing tests + new transition/hangup-vs-mute suite |
| `/tmp/indos_svc_fixed services::telephony::tests` (parallel unit tests) | Unsynchronized race on global state | **`3 passed; 0 failed`** (`0.00 s`) |
| `make check` | `PASS` (`0` errors) | **`PASS` (`0` errors)** (`1.80 s` QEMU, `2.09 s` `hanoip_hw`, `devmgr`, `testsuite`) |
| `make perf-check` | `PASS` (`3/3`) | **`PASS` (`3/3` + `userspace/ux` `aarch64` check)** |

---

## 5. Remaining Limitations / Non-Scope Defects

1. Multi-service integration harnesses (`tools/services_host_test.rs` across `audio`, `camera`, `location`, `telephony`) still share process-global `static Spinlock` instances and must continue to be invoked with `--test-threads=1` per `VERIFICATION_TIERS.md:29`.
2. Physical modem QMI (`modem_voice_dial` / `modem_voice_end` / `modem_comms_snapshot`) integration on `ZD2225QGHM` remains **UNVERIFIED** pending `M8-B` MPSS PIL / QRTR bring-up (`DEF-P0-19`).
3. Ready to proceed to **`M0-C`** (physical Moto G60 display/touch/brightness verification) next.
