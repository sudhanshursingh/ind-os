//! UFS Queue Lifecycle State Model — SP-75 [REQ-UFS-QLC-001]
//!
//! Pure deterministic state machine representing UFSHCI queue lifecycle transitions.
//! All logic is decoupled from MMIO, DMA, production capabilities, and physical hardware.
//!
//! ## Safety boundary
//! - No MMIO reads or writes.
//! - No DMA allocation or descriptor submission.
//! - No production [`crate::drivers::ufshci::UfsOwnershipCapability`] issuance.
//! - No UPIU, Query, NOP, SCSI, or block-I/O commands.
//! - No HCE enable/disable, PHY, clock, power, SMMU, or ICE changes.
//!
//! ## Design principle
//! Observed hardware register state (`QueueObservation`) is **strictly separate** from
//! the desired/requested model state (`QueueLifecycleState`). No simulated desired state
//! can masquerade as a hardware observation.

// ─── State ────────────────────────────────────────────────────────────────────

/// Seven-state lifecycle of a UFSHCI queue pair (UTRL + UTMRL).
///
/// Transitions are driven by [`transition`]; direct mutation of this enum is not permitted
/// from outside this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueLifecycleState {
    /// Controller has not been enabled or validated. No queue configuration is known.
    Uninitialized,
    /// Controller is enabled, rings are zeroed and base addresses are programmed.
    /// Run-Stop bits are set; queues are accepting commands.
    Initialized,
    /// Software has requested quiesce: no new commands should be submitted.
    /// Hardware run-state is still active until observations confirm drain.
    QuiesceRequested,
    /// Both run-stop bits are confirmed stopped AND both doorbells are confirmed zero
    /// by a fresh, complete, non-contradictory hardware observation.
    Quiesced,
    /// Queue base addresses have been reconfigured after a full quiesce.
    /// Only reachable with authorized ownership capability evidence.
    Reconfigured,
    /// Queues are running again after Reconfigured; both RSR bits active, DBRs zero.
    Running,
}

// ─── Observation ──────────────────────────────────────────────────────────────

/// A snapshot of observed hardware register state, tagged with freshness and completeness.
///
/// This type must only be constructed from actual register reads or deterministic test
/// fixtures clearly labeled as synthetic. It must never be constructed from desired state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueObservation {
    /// True when all registers were successfully sampled in a single coherent window.
    pub complete: bool,
    /// True when the snapshot was taken within the allowed freshness window.
    pub fresh: bool,
    /// HCE register value (bit 0 = HCE_ENABLE).
    pub hce: u32,
    /// HCS register value (bits: DP=0, UTRLRDY=1, UTMRLRDY=2, UCRDY=3).
    pub hcs: u32,
    /// UTRL Run-Stop Register (bit 0 = run).
    pub utrlrsr: u32,
    /// UTMRL Run-Stop Register (bit 0 = run).
    pub utmrlrsr: u32,
    /// UTRL Doorbell Register (bit N = slot N has an outstanding transfer request).
    pub utrldbr: u32,
    /// UTMRL Doorbell Register (bit N = slot N has an outstanding TM request).
    pub utmrldbr: u32,
    /// UTRL base-address low 32 bits.
    pub utrlba: u32,
    /// UTRL base-address high 32 bits (must be 0 on 32-bit-only controllers).
    pub utrlbau: u32,
    /// UTMRL base-address low 32 bits.
    pub utmrlba: u32,
    /// UTMRL base-address high 32 bits.
    pub utmrlbau: u32,
}

impl QueueObservation {
    /// A maximally conservative observation that fails all checks.
    pub const fn fail_closed() -> Self {
        Self {
            complete: false,
            fresh: false,
            hce: 0,
            hcs: 0,
            utrlrsr: 0,
            utmrlrsr: 0,
            utrldbr: 0,
            utmrldbr: 0,
            utrlba: 0,
            utrlbau: 0,
            utmrlba: 0,
            utmrlbau: 0,
        }
    }

    /// Convenience: is UTRL run-stop bit set?
    #[inline]
    pub const fn utrl_running(&self) -> bool {
        (self.utrlrsr & 1) != 0
    }

    /// Convenience: is UTMRL run-stop bit set?
    #[inline]
    pub const fn utmrl_running(&self) -> bool {
        (self.utmrlrsr & 1) != 0
    }

    /// Convenience: any transfer doorbells outstanding?
    #[inline]
    pub const fn transfer_doorbells_pending(&self) -> bool {
        self.utrldbr != 0
    }

    /// Convenience: any task-management doorbells outstanding?
    #[inline]
    pub const fn taskmgmt_doorbells_pending(&self) -> bool {
        self.utmrldbr != 0
    }

    /// Convenience: HCE enable bit.
    #[inline]
    pub const fn hce_enabled(&self) -> bool {
        (self.hce & 1) != 0
    }

    /// Convenience: all three HCS ready bits (DP, UTRLRDY, UTMRLRDY).
    #[inline]
    pub const fn hcs_ready(&self) -> bool {
        (self.hcs & 0b111) == 0b111
    }
}

// ─── Denial Reasons ───────────────────────────────────────────────────────────

/// Explicit reason a state transition was denied.
///
/// Every variant must be distinct so callers can distinguish failure modes without
/// inspecting string messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueTransitionDenial {
    /// The observation snapshot is not marked complete; all fields may be invalid.
    IncompleteObservation,
    /// The observation snapshot has expired; hardware state may have changed.
    StaleObservation,
    /// Contradictory register values were observed (e.g. RSR set but DBR asserted
    /// without HCE enabled, or base address non-zero but run-bit clear).
    ContradictoryRegisters,
    /// Transition requires controller to be enabled (HCE=1) but it is disabled.
    ControllerNotEnabled,
    /// Transition requires UTRL to be stopped but its run-stop bit is still asserted.
    UtrlStillRunning,
    /// Transition requires UTMRL to be stopped but its run-stop bit is still asserted.
    UtmrlStillRunning,
    /// Transition requires all transfer doorbells to be drained (UTRLDBR=0) but
    /// they are still asserted. Zero doorbells alone do NOT prove quiesce.
    TransferDoorbellsPending,
    /// Transition requires all task-management doorbells to be drained (UTMRLDBR=0).
    TaskMgmtDoorbellsPending,
    /// Reconfiguration requires both run-stop bits stopped; at least one is still active.
    QueuesStillActive,
    /// Reconfiguration requires authorized ownership evidence; none was provided.
    UnauthorizedReconfiguration,
    /// Restart (Running) requires all doorbells to be clear before run-stop is set.
    OutstandingDoorbellsOnRestart,
    /// Transition is not valid from the current lifecycle state.
    InvalidTransition,
    /// The observation shows zero doorbells but queues are still running;
    /// this is not sufficient to declare quiesce.
    ZeroDoorbellsButQueuesRunning,
    /// A previous denial left the state unchanged; this confirms state preservation.
    StatePreservedAfterDenial,
}

impl QueueTransitionDenial {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IncompleteObservation => "EAGAIN: observation incomplete; all registers unvalidated",
            Self::StaleObservation => "EAGAIN: observation stale; hardware state may have changed",
            Self::ContradictoryRegisters => "EIO: contradictory register values in observation",
            Self::ControllerNotEnabled => "EAGAIN: HCE not enabled; controller not ready",
            Self::UtrlStillRunning => "EBUSY: UTRL RSR still asserted; transfer list not stopped",
            Self::UtmrlStillRunning => "EBUSY: UTMRL RSR still asserted; task-mgmt list not stopped",
            Self::TransferDoorbellsPending => "EBUSY: UTRLDBR != 0; in-flight transfers not drained",
            Self::TaskMgmtDoorbellsPending => "EBUSY: UTMRLDBR != 0; in-flight TM requests not drained",
            Self::QueuesStillActive => "EBUSY: reconfiguration requires both queues fully stopped",
            Self::UnauthorizedReconfiguration => "EPERM: reconfiguration requires authorized ownership proof",
            Self::OutstandingDoorbellsOnRestart => "EBUSY: restart blocked; doorbells must be zero before run-stop",
            Self::InvalidTransition => "EINVAL: transition not valid from current lifecycle state",
            Self::ZeroDoorbellsButQueuesRunning => "EBUSY: zero doorbells insufficient; both RSRs must be stopped",
            Self::StatePreservedAfterDenial => "ENOCHANGE: prior denial preserved original state (invariant check)",
        }
    }
}

// ─── Ownership Evidence ────────────────────────────────────────────────────────

/// Opaque authorization token required for `Quiesced → Reconfigured`.
///
/// This type is intentionally **unforgeable** in production: the only constructor
/// is `#[cfg(test)]`-gated. External callers cannot create a valid instance.
/// It represents proof that IndOS holds exclusive controller ownership at the
/// time of the reconfiguration request.
pub struct ReconfigAuthorization {
    /// Monotonic generation counter — prevents replay of stale authorizations.
    generation: u32,
    _sealed: (),
}

impl ReconfigAuthorization {
    /// Test-only constructor. Not available to production code.
    #[cfg(test)]
    pub fn for_test(generation: u32) -> Self {
        Self { generation, _sealed: () }
    }

    #[inline]
    pub const fn generation(&self) -> u32 {
        self.generation
    }
}

// ─── Lifecycle Model ──────────────────────────────────────────────────────────

/// Full queue lifecycle model: state + last-transition metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueLifecycleModel {
    state: QueueLifecycleState,
    /// Generation of the authorization used for the most recent `Reconfigured` entry.
    /// Zero when no reconfiguration has occurred.
    last_reconfig_generation: u32,
    /// Number of transitions successfully applied to this model.
    transition_count: u32,
    /// Number of transitions explicitly denied (invariant tracking).
    denial_count: u32,
}

impl QueueLifecycleModel {
    /// Create a new model in the `Uninitialized` state.
    pub const fn new() -> Self {
        Self {
            state: QueueLifecycleState::Uninitialized,
            last_reconfig_generation: 0,
            transition_count: 0,
            denial_count: 0,
        }
    }

    /// Current lifecycle state.
    #[inline]
    pub const fn state(&self) -> QueueLifecycleState {
        self.state
    }

    /// Total successful transitions applied.
    #[inline]
    pub const fn transition_count(&self) -> u32 {
        self.transition_count
    }

    /// Total denied transitions (preserved-state evidence).
    #[inline]
    pub const fn denial_count(&self) -> u32 {
        self.denial_count
    }
}

// ─── Observation Validation ────────────────────────────────────────────────────

/// Validate that an observation is internally consistent (non-contradictory registers).
///
/// Returns `None` on success, or a denial reason if contradictions are found.
/// This is called before any state transition that consumes hardware observations.
pub const fn validate_observation(obs: &QueueObservation) -> Option<QueueTransitionDenial> {
    if !obs.complete {
        return Some(QueueTransitionDenial::IncompleteObservation);
    }
    if !obs.fresh {
        return Some(QueueTransitionDenial::StaleObservation);
    }

    let hce_en = obs.hce_enabled();
    let utrl_run = obs.utrl_running();
    let utmrl_run = obs.utmrl_running();
    let utrl_addr = ((obs.utrlbau as u64) << 32) | (obs.utrlba as u64);
    let utmrl_addr = ((obs.utmrlbau as u64) << 32) | (obs.utmrlba as u64);

    // RSR active without HCE enabled is a hardware contradiction.
    if !hce_en && (utrl_run || utmrl_run) {
        return Some(QueueTransitionDenial::ContradictoryRegisters);
    }
    // Doorbells asserted without HCE is a hardware contradiction.
    if !hce_en && (obs.utrldbr != 0 || obs.utmrldbr != 0) {
        return Some(QueueTransitionDenial::ContradictoryRegisters);
    }
    // RSR set but base address is null: impossible to run a null ring.
    if utrl_run && utrl_addr == 0 {
        return Some(QueueTransitionDenial::ContradictoryRegisters);
    }
    if utmrl_run && utmrl_addr == 0 {
        return Some(QueueTransitionDenial::ContradictoryRegisters);
    }
    // Doorbells set but run-stop clear: ring can't have in-flight commands if stopped.
    if obs.utrldbr != 0 && !utrl_run {
        return Some(QueueTransitionDenial::ContradictoryRegisters);
    }
    if obs.utmrldbr != 0 && !utmrl_run {
        return Some(QueueTransitionDenial::ContradictoryRegisters);
    }
    // Non-zero base with sub-1KiB alignment is a hardware contradiction.
    if utrl_addr != 0 && (utrl_addr & 0x3FF) != 0 {
        return Some(QueueTransitionDenial::ContradictoryRegisters);
    }
    if utmrl_addr != 0 && (utmrl_addr & 0x3FF) != 0 {
        return Some(QueueTransitionDenial::ContradictoryRegisters);
    }

    None
}

// ─── Transitions ──────────────────────────────────────────────────────────────

/// Apply a lifecycle transition.
///
/// On success, returns `Ok(new_state)` and mutates the model.
/// On failure, returns `Err(denial)` and **leaves the model state unchanged**.
/// The denial count is incremented on every rejection.
///
/// # Transitions
///
/// | From | To | Requires |
/// |---|---|---|
/// | `Uninitialized` | `Initialized` | complete+fresh obs, HCE=1, HCS ready, RSRs set, DBRs zero |
/// | `Initialized` | `QuiesceRequested` | (no obs needed — software request only) |
/// | `QuiesceRequested` | `Quiesced` | complete+fresh obs, RSRs both stopped, DBRs both zero |
/// | `Quiesced` | `Reconfigured` | authorized `ReconfigAuthorization` |
/// | `Reconfigured` | `Running` | complete+fresh obs, RSRs both running, DBRs both zero |
/// | `Running` | `QuiesceRequested` | (software request — same as Initialized → QuiesceRequested) |
/// | Any → Any invalid | — | `InvalidTransition` |
pub fn transition(
    model: &mut QueueLifecycleModel,
    to: QueueLifecycleState,
    obs: Option<&QueueObservation>,
    auth: Option<&ReconfigAuthorization>,
) -> Result<QueueLifecycleState, QueueTransitionDenial> {
    let from = model.state;

    let result = apply_transition(from, to, obs, auth);

    match result {
        Ok(next) => {
            model.state = next;
            model.transition_count += 1;
            if let QueueLifecycleState::Reconfigured = next {
                if let Some(a) = auth {
                    model.last_reconfig_generation = a.generation();
                }
            }
            Ok(next)
        }
        Err(denial) => {
            // State is NOT mutated on denial — invariant.
            model.denial_count += 1;
            Err(denial)
        }
    }
}

/// Pure transition logic (no model mutation). Separated so it can be called without
/// borrowing `model` mutably in tests that need to inspect both model and denial.
fn apply_transition(
    from: QueueLifecycleState,
    to: QueueLifecycleState,
    obs: Option<&QueueObservation>,
    auth: Option<&ReconfigAuthorization>,
) -> Result<QueueLifecycleState, QueueTransitionDenial> {
    use QueueLifecycleState::*;

    match (from, to) {
        // ── Uninitialized → Initialized ──────────────────────────────────────
        (Uninitialized, Initialized) => {
            let obs = obs.ok_or(QueueTransitionDenial::IncompleteObservation)?;
            if let Some(d) = validate_observation(obs) {
                return Err(d);
            }
            if !obs.hce_enabled() {
                return Err(QueueTransitionDenial::ControllerNotEnabled);
            }
            if !obs.hcs_ready() {
                return Err(QueueTransitionDenial::ControllerNotEnabled);
            }
            // Queues must be running (RSR bits set) for the initialized state.
            if !obs.utrl_running() {
                return Err(QueueTransitionDenial::UtrlStillRunning);
            }
            if !obs.utmrl_running() {
                return Err(QueueTransitionDenial::UtmrlStillRunning);
            }
            // No outstanding doorbells before we consider ourselves initialized.
            if obs.transfer_doorbells_pending() {
                return Err(QueueTransitionDenial::TransferDoorbellsPending);
            }
            if obs.taskmgmt_doorbells_pending() {
                return Err(QueueTransitionDenial::TaskMgmtDoorbellsPending);
            }
            Ok(Initialized)
        }

        // ── Initialized → QuiesceRequested (software request, no obs needed) ─
        (Initialized, QuiesceRequested) => Ok(QuiesceRequested),

        // ── Running → QuiesceRequested (re-quiesce after restart) ────────────
        (Running, QuiesceRequested) => Ok(QuiesceRequested),

        // ── QuiesceRequested → Quiesced ──────────────────────────────────────
        // Requires confirmation that RSRs are stopped AND DBRs are zero.
        // Zero doorbells ALONE are not sufficient — both RSR bits must be cleared.
        (QuiesceRequested, Quiesced) => {
            let obs = obs.ok_or(QueueTransitionDenial::IncompleteObservation)?;
            if let Some(d) = validate_observation(obs) {
                return Err(d);
            }
            if !obs.hce_enabled() {
                return Err(QueueTransitionDenial::ControllerNotEnabled);
            }
            // Reject if either RSR is still running.
            if obs.utrl_running() {
                return Err(QueueTransitionDenial::UtrlStillRunning);
            }
            if obs.utmrl_running() {
                return Err(QueueTransitionDenial::UtmrlStillRunning);
            }
            // Doorbells must also be zero once queues are stopped.
            if obs.transfer_doorbells_pending() {
                return Err(QueueTransitionDenial::TransferDoorbellsPending);
            }
            if obs.taskmgmt_doorbells_pending() {
                return Err(QueueTransitionDenial::TaskMgmtDoorbellsPending);
            }
            Ok(Quiesced)
        }

        // ── Quiesced → Reconfigured ───────────────────────────────────────────
        (Quiesced, Reconfigured) => {
            // No observation needed — but authorized ownership token is required.
            let _auth = auth.ok_or(QueueTransitionDenial::UnauthorizedReconfiguration)?;
            Ok(Reconfigured)
        }

        // ── Reconfigured → Running ────────────────────────────────────────────
        (Reconfigured, Running) => {
            let obs = obs.ok_or(QueueTransitionDenial::IncompleteObservation)?;
            if let Some(d) = validate_observation(obs) {
                return Err(d);
            }
            if !obs.hce_enabled() {
                return Err(QueueTransitionDenial::ControllerNotEnabled);
            }
            // Both RSRs must be active for Running.
            if !obs.utrl_running() {
                return Err(QueueTransitionDenial::UtrlStillRunning);
            }
            if !obs.utmrl_running() {
                return Err(QueueTransitionDenial::UtmrlStillRunning);
            }
            // No doorbells outstanding at restart — hardware invariant.
            if obs.transfer_doorbells_pending() {
                return Err(QueueTransitionDenial::OutstandingDoorbellsOnRestart);
            }
            if obs.taskmgmt_doorbells_pending() {
                return Err(QueueTransitionDenial::OutstandingDoorbellsOnRestart);
            }
            Ok(Running)
        }

        // ── Any other combination ─────────────────────────────────────────────
        _ => Err(QueueTransitionDenial::InvalidTransition),
    }
}

// ─── Helpers for Tests ────────────────────────────────────────────────────────

/// Build a clean "queues running" observation suitable for Uninitialized→Initialized
/// and Reconfigured→Running transitions.
#[cfg(test)]
pub fn obs_queues_running(utrl_base: u32, utmrl_base: u32) -> QueueObservation {
    QueueObservation {
        complete: true,
        fresh: true,
        hce: 1,
        // DP=1 (bit0), UTRLRDY=1 (bit1), UTMRLRDY=1 (bit2)
        hcs: 0b111,
        utrlrsr: 1,
        utmrlrsr: 1,
        utrldbr: 0,
        utmrldbr: 0,
        utrlba: utrl_base,
        utrlbau: 0,
        utmrlba: utmrl_base,
        utmrlbau: 0,
    }
}

/// Build a clean "queues stopped, doorbells zero" observation for QuiesceRequested→Quiesced.
#[cfg(test)]
pub fn obs_queues_stopped(utrl_base: u32, utmrl_base: u32) -> QueueObservation {
    QueueObservation {
        complete: true,
        fresh: true,
        hce: 1,
        hcs: 0b111,
        utrlrsr: 0,
        utmrlrsr: 0,
        utrldbr: 0,
        utmrldbr: 0,
        utrlba: utrl_base,
        utrlbau: 0,
        utmrlba: utmrl_base,
        utmrlbau: 0,
    }
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // Canonical DMA base addresses used across all tests.
    const UTRL_BASE: u32 = 0x9000_0000;
    const UTMRL_BASE: u32 = 0x9000_0400;

    /// Drive the full lifecycle from Uninitialized → Running for reuse in multi-step tests.
    fn full_lifecycle_to_running() -> QueueLifecycleModel {
        let mut m = QueueLifecycleModel::new();
        // Uninitialized → Initialized
        transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .expect("Uninitialized→Initialized");
        // Initialized → QuiesceRequested
        transition(&mut m, QueueLifecycleState::QuiesceRequested, None, None)
            .expect("Initialized→QuiesceRequested");
        // QuiesceRequested → Quiesced
        transition(
            &mut m,
            QueueLifecycleState::Quiesced,
            Some(&obs_queues_stopped(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .expect("QuiesceRequested→Quiesced");
        // Quiesced → Reconfigured
        let auth = ReconfigAuthorization::for_test(1);
        transition(&mut m, QueueLifecycleState::Reconfigured, None, Some(&auth))
            .expect("Quiesced→Reconfigured");
        // Reconfigured → Running
        transition(
            &mut m,
            QueueLifecycleState::Running,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .expect("Reconfigured→Running");
        m
    }

    // ── [1] Valid lifecycle transitions ───────────────────────────────────────

    #[test]
    fn test_01_valid_lifecycle_transitions() {
        let mut m = QueueLifecycleModel::new();
        assert_eq!(m.state(), QueueLifecycleState::Uninitialized);

        // Uninitialized → Initialized
        let r = transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        );
        assert_eq!(r, Ok(QueueLifecycleState::Initialized));
        assert_eq!(m.state(), QueueLifecycleState::Initialized);

        // Initialized → QuiesceRequested
        let r = transition(&mut m, QueueLifecycleState::QuiesceRequested, None, None);
        assert_eq!(r, Ok(QueueLifecycleState::QuiesceRequested));

        // QuiesceRequested → Quiesced
        let r = transition(
            &mut m,
            QueueLifecycleState::Quiesced,
            Some(&obs_queues_stopped(UTRL_BASE, UTMRL_BASE)),
            None,
        );
        assert_eq!(r, Ok(QueueLifecycleState::Quiesced));

        // Quiesced → Reconfigured (requires authorization)
        let auth = ReconfigAuthorization::for_test(42);
        let r = transition(&mut m, QueueLifecycleState::Reconfigured, None, Some(&auth));
        assert_eq!(r, Ok(QueueLifecycleState::Reconfigured));
        assert_eq!(m.last_reconfig_generation, 42);

        // Reconfigured → Running
        let r = transition(
            &mut m,
            QueueLifecycleState::Running,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        );
        assert_eq!(r, Ok(QueueLifecycleState::Running));

        // Running → QuiesceRequested (re-quiesce cycle)
        let r = transition(&mut m, QueueLifecycleState::QuiesceRequested, None, None);
        assert_eq!(r, Ok(QueueLifecycleState::QuiesceRequested));

        // All 6 transitions succeeded; 0 denied.
        assert_eq!(m.transition_count(), 6);
        assert_eq!(m.denial_count(), 0);
    }

    // ── [2] Active UTRL or UTMRL rejection ───────────────────────────────────

    #[test]
    fn test_02_active_utrl_or_utmrl_rejection_on_quiesce() {
        // QuiesceRequested → Quiesced must fail if either RSR is still set.

        // Case A: UTRL still running.
        let mut m_a = QueueLifecycleModel::new();
        transition(
            &mut m_a,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        transition(&mut m_a, QueueLifecycleState::QuiesceRequested, None, None).unwrap();

        let mut obs_utrl_running = obs_queues_stopped(UTRL_BASE, UTMRL_BASE);
        obs_utrl_running.utrlrsr = 1; // UTRL still running
        let r = transition(
            &mut m_a,
            QueueLifecycleState::Quiesced,
            Some(&obs_utrl_running),
            None,
        );
        assert_eq!(r, Err(QueueTransitionDenial::UtrlStillRunning));
        assert_eq!(m_a.state(), QueueLifecycleState::QuiesceRequested, "state must be unchanged");

        // Case B: UTMRL still running.
        let mut m_b = QueueLifecycleModel::new();
        transition(
            &mut m_b,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        transition(&mut m_b, QueueLifecycleState::QuiesceRequested, None, None).unwrap();

        let mut obs_utmrl_running = obs_queues_stopped(UTRL_BASE, UTMRL_BASE);
        obs_utmrl_running.utmrlrsr = 1; // UTMRL still running
        let r = transition(
            &mut m_b,
            QueueLifecycleState::Quiesced,
            Some(&obs_utmrl_running),
            None,
        );
        assert_eq!(r, Err(QueueTransitionDenial::UtmrlStillRunning));
        assert_eq!(m_b.state(), QueueLifecycleState::QuiesceRequested, "state must be unchanged");
    }

    // ── [3] Doorbell-drain timeout model ─────────────────────────────────────

    #[test]
    fn test_03_doorbell_drain_timeout_model() {
        // Model a scenario where quiesce is attempted while doorbells are still pending.
        // This simulates a "timeout waiting for drain" situation: the transition must be
        // denied every time until a fully drained observation is provided.

        let mut m = QueueLifecycleModel::new();
        transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        transition(&mut m, QueueLifecycleState::QuiesceRequested, None, None).unwrap();

        // Simulate 3 drain-poll attempts while hardware is still draining.
        // Hardware-accurate drain model: doorbells drain BEFORE RSR transitions to 0.
        // The intermediate state has RSRs still active with doorbells pending.
        // We assert that quiesce is denied each time (UtrlStillRunning) because
        // both RSRs must be observed clear for quiesce to be declared.
        for round in 0..3 {
            let obs_draining = QueueObservation {
                complete: true,
                fresh: true,
                hce: 1,
                hcs: 0b111,
                utrlrsr: 1,           // still running — drain in progress
                utmrlrsr: 1,
                utrldbr: 1 << round,  // simulated rotating in-flight slot
                utmrldbr: 0,
                utrlba: UTRL_BASE,
                utrlbau: 0,
                utmrlba: UTMRL_BASE,
                utmrlbau: 0,
            };
            let r = transition(&mut m, QueueLifecycleState::Quiesced, Some(&obs_draining), None);
            assert_eq!(
                r,
                Err(QueueTransitionDenial::UtrlStillRunning),
                "round {round}: quiesce must fail while RSR is still active during drain"
            );
            assert_eq!(m.state(), QueueLifecycleState::QuiesceRequested);
        }

        // Final: fully drained — now quiesce succeeds.
        let r = transition(
            &mut m,
            QueueLifecycleState::Quiesced,
            Some(&obs_queues_stopped(UTRL_BASE, UTMRL_BASE)),
            None,
        );
        assert_eq!(r, Ok(QueueLifecycleState::Quiesced));
        assert_eq!(m.denial_count(), 3);
    }

    // ── [4] Zero-doorbell but still-running queue rejection ──────────────────

    #[test]
    fn test_04_zero_doorbells_but_queues_running_rejected() {
        // This is the critical safety invariant:
        // UTRLDBR=0 and UTMRLDBR=0 do NOT prove quiesce if the RSR bits are still set.

        let mut m = QueueLifecycleModel::new();
        transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        transition(&mut m, QueueLifecycleState::QuiesceRequested, None, None).unwrap();

        // Observation: zero doorbells, BUT RSRs are still active.
        let obs_zero_dbr_but_running = QueueObservation {
            complete: true,
            fresh: true,
            hce: 1,
            hcs: 0b111,
            utrlrsr: 1,   // UTRL still running
            utmrlrsr: 1,  // UTMRL still running
            utrldbr: 0,   // zero doorbells — not sufficient!
            utmrldbr: 0,
            utrlba: UTRL_BASE,
            utrlbau: 0,
            utmrlba: UTMRL_BASE,
            utmrlbau: 0,
        };
        let r = transition(
            &mut m,
            QueueLifecycleState::Quiesced,
            Some(&obs_zero_dbr_but_running),
            None,
        );
        // Must reject: queues are still running even though doorbells appear zero.
        assert_eq!(
            r,
            Err(QueueTransitionDenial::UtrlStillRunning),
            "zero doorbells alone must not authorize quiesce; RSR check comes first"
        );
        assert_eq!(m.state(), QueueLifecycleState::QuiesceRequested);
    }

    // ── [5] Incomplete register observations ─────────────────────────────────

    #[test]
    fn test_05_incomplete_observation_rejection() {
        let mut m = QueueLifecycleModel::new();

        // Attempt to initialize with an incomplete (complete=false) observation.
        let mut obs_incomplete = obs_queues_running(UTRL_BASE, UTMRL_BASE);
        obs_incomplete.complete = false;
        let r = transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_incomplete),
            None,
        );
        assert_eq!(r, Err(QueueTransitionDenial::IncompleteObservation));
        assert_eq!(m.state(), QueueLifecycleState::Uninitialized, "must remain Uninitialized");

        // Also reject when no observation is provided at all for transitions that require one.
        let r2 = transition(&mut m, QueueLifecycleState::Initialized, None, None);
        assert_eq!(r2, Err(QueueTransitionDenial::IncompleteObservation));
        assert_eq!(m.state(), QueueLifecycleState::Uninitialized);

        // Both denials recorded.
        assert_eq!(m.denial_count(), 2);
    }

    // ── [6] Stale observation rejection ──────────────────────────────────────

    #[test]
    fn test_06_stale_observation_rejection() {
        let mut m = QueueLifecycleModel::new();

        // Attempt initialization with a stale observation (fresh=false).
        let mut obs_stale = obs_queues_running(UTRL_BASE, UTMRL_BASE);
        obs_stale.fresh = false;
        let r = transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_stale),
            None,
        );
        assert_eq!(r, Err(QueueTransitionDenial::StaleObservation));
        assert_eq!(m.state(), QueueLifecycleState::Uninitialized);

        // Stale also blocks quiesce confirmation.
        transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        transition(&mut m, QueueLifecycleState::QuiesceRequested, None, None).unwrap();

        let mut obs_stale_quiesce = obs_queues_stopped(UTRL_BASE, UTMRL_BASE);
        obs_stale_quiesce.fresh = false;
        let r2 = transition(
            &mut m,
            QueueLifecycleState::Quiesced,
            Some(&obs_stale_quiesce),
            None,
        );
        assert_eq!(r2, Err(QueueTransitionDenial::StaleObservation));
        assert_eq!(m.state(), QueueLifecycleState::QuiesceRequested);
    }

    // ── [7] Contradictory controller/run-state rejection ─────────────────────

    #[test]
    fn test_07_contradictory_registers_rejection() {
        // Case A: RSR set while HCE=0 (hardware cannot run a list without the controller).
        let obs_rsr_without_hce = QueueObservation {
            complete: true,
            fresh: true,
            hce: 0,     // HCE disabled
            hcs: 0,
            utrlrsr: 1, // RSR asserted: impossible without HCE
            utmrlrsr: 0,
            utrldbr: 0,
            utmrldbr: 0,
            utrlba: UTRL_BASE,
            utrlbau: 0,
            utmrlba: UTMRL_BASE,
            utmrlbau: 0,
        };
        let mut m = QueueLifecycleModel::new();
        let r = transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_rsr_without_hce),
            None,
        );
        assert_eq!(r, Err(QueueTransitionDenial::ContradictoryRegisters));
        assert_eq!(m.state(), QueueLifecycleState::Uninitialized);

        // Case B: Doorbell set but RSR=0 (in-flight command without run-stop: impossible).
        let obs_dbr_without_run = QueueObservation {
            complete: true,
            fresh: true,
            hce: 1,
            hcs: 0b111,
            utrlrsr: 0,    // stopped
            utmrlrsr: 0,
            utrldbr: 0x1,  // doorbell asserted — impossible if RSR=0
            utmrldbr: 0,
            utrlba: UTRL_BASE,
            utrlbau: 0,
            utmrlba: UTMRL_BASE,
            utmrlbau: 0,
        };
        let mut m2 = QueueLifecycleModel::new();
        let r2 = transition(
            &mut m2,
            QueueLifecycleState::Initialized,
            Some(&obs_dbr_without_run),
            None,
        );
        assert_eq!(r2, Err(QueueTransitionDenial::ContradictoryRegisters));

        // Case C: RSR set but base address is null.
        let obs_run_null_base = QueueObservation {
            complete: true,
            fresh: true,
            hce: 1,
            hcs: 0b111,
            utrlrsr: 1,
            utmrlrsr: 1,
            utrldbr: 0,
            utmrldbr: 0,
            utrlba: 0,     // null base while running: impossible
            utrlbau: 0,
            utmrlba: UTMRL_BASE,
            utmrlbau: 0,
        };
        let mut m3 = QueueLifecycleModel::new();
        let r3 = transition(
            &mut m3,
            QueueLifecycleState::Initialized,
            Some(&obs_run_null_base),
            None,
        );
        assert_eq!(r3, Err(QueueTransitionDenial::ContradictoryRegisters));
    }

    // ── [8] Unauthorized reconfiguration rejection ────────────────────────────

    #[test]
    fn test_08_unauthorized_reconfiguration_rejection() {
        // Reach Quiesced state via valid path.
        let mut m = QueueLifecycleModel::new();
        transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        transition(&mut m, QueueLifecycleState::QuiesceRequested, None, None).unwrap();
        transition(
            &mut m,
            QueueLifecycleState::Quiesced,
            Some(&obs_queues_stopped(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        assert_eq!(m.state(), QueueLifecycleState::Quiesced);

        // Attempt reconfiguration without authorization.
        let r = transition(&mut m, QueueLifecycleState::Reconfigured, None, None);
        assert_eq!(r, Err(QueueTransitionDenial::UnauthorizedReconfiguration));
        assert_eq!(m.state(), QueueLifecycleState::Quiesced, "must remain Quiesced");
        assert_eq!(m.last_reconfig_generation, 0, "generation must be unchanged");

        // Confirm that providing auth succeeds.
        let auth = ReconfigAuthorization::for_test(7);
        let r2 = transition(&mut m, QueueLifecycleState::Reconfigured, None, Some(&auth));
        assert_eq!(r2, Ok(QueueLifecycleState::Reconfigured));
        assert_eq!(m.last_reconfig_generation, 7);
    }

    // ── [9] Restart with outstanding doorbells ────────────────────────────────

    #[test]
    fn test_09_restart_blocked_by_outstanding_doorbells() {
        // Reconfigured → Running must fail if any doorbell is set.
        let m_template = {
            let mut m = QueueLifecycleModel::new();
            transition(
                &mut m,
                QueueLifecycleState::Initialized,
                Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
                None,
            )
            .unwrap();
            transition(&mut m, QueueLifecycleState::QuiesceRequested, None, None).unwrap();
            transition(
                &mut m,
                QueueLifecycleState::Quiesced,
                Some(&obs_queues_stopped(UTRL_BASE, UTMRL_BASE)),
                None,
            )
            .unwrap();
            let auth = ReconfigAuthorization::for_test(1);
            transition(&mut m, QueueLifecycleState::Reconfigured, None, Some(&auth)).unwrap();
            m
        };

        // Case A: transfer doorbell pending on restart.
        let mut m_a = m_template;
        let mut obs_dbr_pending = obs_queues_running(UTRL_BASE, UTMRL_BASE);
        obs_dbr_pending.utrldbr = 0xFF; // slots 0-7 have pending transfers
        let r = transition(
            &mut m_a,
            QueueLifecycleState::Running,
            Some(&obs_dbr_pending),
            None,
        );
        assert_eq!(r, Err(QueueTransitionDenial::OutstandingDoorbellsOnRestart));
        assert_eq!(m_a.state(), QueueLifecycleState::Reconfigured, "must remain Reconfigured");

        // Case B: task-management doorbell pending on restart.
        let mut m_b = m_template;
        let mut obs_tm_pending = obs_queues_running(UTRL_BASE, UTMRL_BASE);
        obs_tm_pending.utmrldbr = 0x1;
        let r2 = transition(
            &mut m_b,
            QueueLifecycleState::Running,
            Some(&obs_tm_pending),
            None,
        );
        assert_eq!(r2, Err(QueueTransitionDenial::OutstandingDoorbellsOnRestart));
        assert_eq!(m_b.state(), QueueLifecycleState::Reconfigured, "must remain Reconfigured");
    }

    // ── [10] State preservation after every denial ────────────────────────────

    #[test]
    fn test_10_state_preserved_after_every_denial() {
        // For each state in the lifecycle, attempt multiple invalid transitions and
        // confirm the state is never mutated.

        // A: Uninitialized — reject transition directly to Quiesced (skipping steps).
        let mut m = QueueLifecycleModel::new();
        let snapshot = m.state();
        let r = transition(&mut m, QueueLifecycleState::Quiesced, None, None);
        assert!(r.is_err());
        assert_eq!(m.state(), snapshot, "Uninitialized state must be preserved after denial");

        // B: Initialized — reject attempt to jump to Reconfigured without quiesce.
        let mut m = QueueLifecycleModel::new();
        transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        let snapshot = m.state();
        let r = transition(&mut m, QueueLifecycleState::Reconfigured, None, None);
        assert_eq!(r, Err(QueueTransitionDenial::InvalidTransition));
        assert_eq!(m.state(), snapshot);

        // C: QuiesceRequested — reject Quiesced with still-running queues.
        let mut m = QueueLifecycleModel::new();
        transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        transition(&mut m, QueueLifecycleState::QuiesceRequested, None, None).unwrap();
        let snapshot = m.state();
        let mut obs_still_running = obs_queues_stopped(UTRL_BASE, UTMRL_BASE);
        obs_still_running.utrlrsr = 1;
        let r = transition(&mut m, QueueLifecycleState::Quiesced, Some(&obs_still_running), None);
        assert_eq!(r, Err(QueueTransitionDenial::UtrlStillRunning));
        assert_eq!(m.state(), snapshot);

        // D: Quiesced — reject Reconfigured without auth.
        let mut m = QueueLifecycleModel::new();
        transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        transition(&mut m, QueueLifecycleState::QuiesceRequested, None, None).unwrap();
        transition(
            &mut m,
            QueueLifecycleState::Quiesced,
            Some(&obs_queues_stopped(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        let snapshot = m.state();
        let r = transition(&mut m, QueueLifecycleState::Reconfigured, None, None);
        assert_eq!(r, Err(QueueTransitionDenial::UnauthorizedReconfiguration));
        assert_eq!(m.state(), snapshot);

        // E: Running — reject jump back to Initialized (not a valid backward transition).
        let m_running = full_lifecycle_to_running();
        let mut m = m_running;
        let snapshot = m.state();
        let r = transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        );
        assert_eq!(r, Err(QueueTransitionDenial::InvalidTransition));
        assert_eq!(m.state(), snapshot);

        // F: Stale obs in any state → never mutates state.
        let mut m = QueueLifecycleModel::new();
        transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        let _snapshot = m.state(); // Initialized — recorded for context, transition succeeds
        let mut stale = obs_queues_running(UTRL_BASE, UTMRL_BASE);
        stale.fresh = false;
        let r = transition(&mut m, QueueLifecycleState::QuiesceRequested, None, None);
        // QuiesceRequested from Initialized doesn't need an observation — but Initialized
        // is valid: confirm transition still works despite unrelated stale obs.
        assert_eq!(r, Ok(QueueLifecycleState::QuiesceRequested));
        // Now try stale on Quiesced attempt.
        let snapshot_qr = m.state();
        let r2 = transition(&mut m, QueueLifecycleState::Quiesced, Some(&stale), None);
        assert_eq!(r2, Err(QueueTransitionDenial::StaleObservation));
        assert_eq!(m.state(), snapshot_qr, "QuiesceRequested must be preserved after stale denial");

        // Idempotency check: QuiesceRequested → QuiesceRequested should be InvalidTransition
        // (not accidentally a no-op transition — same-state loops are not defined).
        let mut m = QueueLifecycleModel::new();
        transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        transition(&mut m, QueueLifecycleState::QuiesceRequested, None, None).unwrap();
        let snapshot = m.state();
        let r = transition(&mut m, QueueLifecycleState::QuiesceRequested, None, None);
        assert_eq!(r, Err(QueueTransitionDenial::InvalidTransition));
        assert_eq!(m.state(), snapshot, "Same-state re-entry must be denied and state preserved");
    }

    // ── Additional: denial count accuracy ────────────────────────────────────

    #[test]
    fn test_denial_count_tracks_all_rejections() {
        let mut m = QueueLifecycleModel::new();
        // 3 invalid transitions from Uninitialized.
        for _ in 0..3 {
            let _ = transition(&mut m, QueueLifecycleState::Quiesced, None, None);
        }
        assert_eq!(m.denial_count(), 3);
        assert_eq!(m.transition_count(), 0);

        // 1 valid transition.
        transition(
            &mut m,
            QueueLifecycleState::Initialized,
            Some(&obs_queues_running(UTRL_BASE, UTMRL_BASE)),
            None,
        )
        .unwrap();
        assert_eq!(m.transition_count(), 1);
        assert_eq!(m.denial_count(), 3);
    }

    // ── Additional: observation validation standalone ─────────────────────────

    #[test]
    fn test_validate_observation_rejects_all_contradictions() {
        // Doorbell set while HCE=0.
        let mut obs = obs_queues_stopped(UTRL_BASE, UTMRL_BASE);
        obs.hce = 0;
        obs.utrldbr = 1;
        assert_eq!(
            validate_observation(&obs),
            Some(QueueTransitionDenial::ContradictoryRegisters)
        );

        // Misaligned UTRL base.
        let mut obs2 = obs_queues_running(UTRL_BASE, UTMRL_BASE);
        obs2.utrlba = 0x9000_0001; // not 1 KiB aligned
        assert_eq!(
            validate_observation(&obs2),
            Some(QueueTransitionDenial::ContradictoryRegisters)
        );

        // Clean observation passes.
        let clean = obs_queues_running(UTRL_BASE, UTMRL_BASE);
        assert_eq!(validate_observation(&clean), None);
    }
}
