//! Consent Broker Implementation (Consent Broker v1)
//! Compliant with Bible §8.9 (SP-21), §10, §14 and Invariant INV-CON-001.

use crate::audit::{AuditEventType, AuditLog, AUDIT_EMERGENCY_RESERVE, AUDIT_LOG};
use crate::capability::rights::CapRights;
use crate::consent::record::{ConsentDecision, ConsentRecord};
use crate::consent::surface::IsolatedSurface;
use crate::task::ProcessId;

/// Maximum number of active / historical consent records stored in bounded static memory
pub const MAX_CONSENT_RECORDS: usize = 32;

/// Trusted Consent Broker state machine and mediation engine
pub struct ConsentBroker {
    surface: IsolatedSurface,
    records: [ConsentRecord; MAX_CONSENT_RECORDS],
    count: usize,
    next_id: u64,
    high_water_time: u64,
    clock_regressed: bool,
}

impl ConsentBroker {
    pub const fn new() -> Self {
        Self {
            surface: IsolatedSurface::new(),
            records: [ConsentRecord::empty(); MAX_CONSENT_RECORDS],
            count: 0,
            next_id: 1,
            high_water_time: 0,
            clock_regressed: false,
        }
    }

    #[inline]
    pub fn effective_time(&self, current_time: u64) -> u64 {
        if current_time < self.high_water_time {
            self.high_water_time
        } else {
            current_time
        }
    }

    fn advance_clock(&mut self, ts: u64) -> u64 {
        if ts < self.high_water_time {
            self.clock_regressed = true;
            self.high_water_time
        } else {
            self.high_water_time = ts;
            ts
        }
    }

    /// Returns whether a monotonic time regression was ever observed and clamped
    pub fn has_clock_regressed(&self) -> bool {
        self.clock_regressed
    }

    /// Current monotonic high-water timestamp seen by the broker
    pub fn high_water_time(&self) -> u64 {
        self.high_water_time
    }

    fn find_record_idx(&self, consent_id: u64) -> Option<usize> {
        for i in 0..self.count {
            if self.records[i].consent_id == consent_id {
                return Some(i);
            }
        }
        None
    }

    fn find_target_slot_idx(&self, pid: ProcessId, resource_id: u32) -> Option<usize> {
        let mut match_idx: Option<usize> = None;
        let mut highest_id = 0u64;
        for i in 0..self.count {
            let r = &self.records[i];
            if r.requesting_pid == pid && r.resource_id == resource_id && r.consent_id >= highest_id {
                highest_id = r.consent_id;
                match_idx = Some(i);
            }
        }
        match_idx
    }

    /// Returns whether all `(pid, resource_id)` targets have either existing slots, free table capacity,
    /// or distinct reclaimable inactive slots at `current_time` before starting multi-target transactions.
    pub fn can_store_targets(&self, targets: &[(ProcessId, u32)], current_time: u64) -> bool {
        let eff_time = self.effective_time(current_time);
        let mut needed_new = 0usize;
        for &(pid, res_id) in targets {
            if self.find_target_slot_idx(pid, res_id).is_none() {
                needed_new += 1;
            }
        }
        if needed_new == 0 {
            return true;
        }
        let free_slots = MAX_CONSENT_RECORDS.saturating_sub(self.count);
        if free_slots >= needed_new {
            return true;
        }
        let mut reclaimable = 0usize;
        for i in 0..self.count {
            let r = &self.records[i];
            if r.decision != ConsentDecision::Pending && !r.is_valid_at(eff_time) {
                reclaimable += 1;
            }
        }
        free_slots + reclaimable >= needed_new
    }

    /// Reclaims the oldest completed/expired slot when full, preferring records for the same target.
    fn find_reclaimable_slot(&self, pid: ProcessId, resource_id: u32, current_time: u64) -> Option<usize> {
        let eff_time = self.effective_time(current_time);
        let mut same_target: Option<(usize, u64)> = None;
        let mut oldest_inactive: Option<(usize, u64)> = None;
        for i in 0..self.count {
            let r = &self.records[i];
            let inactive = r.decision != ConsentDecision::Pending && !r.is_valid_at(eff_time);
            if inactive {
                if r.requesting_pid == pid && r.resource_id == resource_id {
                    if same_target.map_or(true, |(_, min_id)| r.consent_id < min_id) {
                        same_target = Some((i, r.consent_id));
                    }
                }
                if oldest_inactive.map_or(true, |(_, min_id)| r.consent_id < min_id) {
                    oldest_inactive = Some((i, r.consent_id));
                }
            }
        }
        same_target.or(oldest_inactive).map(|(idx, _)| idx)
    }

    /// Requests standard user consent for a sensitive resource access, activating the isolated display plane
    pub fn request_consent(
        &mut self,
        requesting_pid: ProcessId,
        resource_id: u32,
        requested_rights: CapRights,
        timestamp: u64,
    ) -> Result<u64, &'static str> {
        self.request_consent_scoped(requesting_pid, resource_id, requested_rights, timestamp, 0, false, 0)
    }

    /// Requests scoped user consent with an explicit timeout deadline and usage bounds
    pub fn request_consent_scoped(
        &mut self,
        requesting_pid: ProcessId,
        resource_id: u32,
        requested_rights: CapRights,
        timestamp: u64,
        timeout_duration: u64,
        is_one_time: bool,
        max_uses: u32,
    ) -> Result<u64, &'static str> {
        let mut audit = AUDIT_LOG.lock_irqsave();
        self.request_consent_scoped_with_audit(
            &mut audit,
            requesting_pid,
            resource_id,
            requested_rights,
            timestamp,
            timeout_duration,
            is_one_time,
            max_uses,
        )
    }

    /// Deterministic scoped consent request accepting an explicit `AuditLog` reference (fail-closed on audit failure).
    pub fn request_consent_scoped_with_audit(
        &mut self,
        audit: &mut AuditLog,
        requesting_pid: ProcessId,
        resource_id: u32,
        requested_rights: CapRights,
        timestamp: u64,
        timeout_duration: u64,
        is_one_time: bool,
        max_uses: u32,
    ) -> Result<u64, &'static str> {
        let (slot_idx, bumping_count) = if self.count < MAX_CONSENT_RECORDS {
            (self.count, true)
        } else {
            let idx = self
                .find_reclaimable_slot(requesting_pid, resource_id, timestamp)
                .ok_or("Consent record capacity exceeded")?;
            (idx, false)
        };

        if !audit.can_record(1) {
            return Err("Audit log capacity exceeded (fail-closed)");
        }

        // Activate isolated hardware surface and preempt user input
        self.surface.activate()?;

        let eff_ts = self.effective_time(timestamp);
        let audit_seq = match audit.record(
            AuditEventType::PolicyConsentRequired,
            requesting_pid,
            resource_id,
            requested_rights,
            eff_ts,
        ) {
            Ok(seq) => seq,
            Err(_) => {
                self.surface.deactivate();
                return Err("Audit log capacity exceeded (fail-closed)");
            }
        };

        let ts_committed = self.advance_clock(timestamp);
        let consent_id = self.next_id;
        self.next_id += 1;

        let expiration = if timeout_duration > 0 {
            ts_committed.saturating_add(timeout_duration)
        } else {
            0
        };

        let record = ConsentRecord {
            consent_id,
            requesting_pid,
            resource_id,
            requested_rights,
            granted_rights: CapRights::NONE,
            decision: ConsentDecision::Pending,
            timestamp: ts_committed,
            expiration,
            audit_seq,
            is_one_time,
            use_count: 0,
            max_uses: if is_one_time && max_uses == 0 { 1 } else { max_uses },
        };

        self.records[slot_idx] = record;
        if bumping_count {
            self.count += 1;
        }
        Ok(consent_id)
    }

    /// Atomically sets or replaces a standing UI/policy consent state with exactly 1 hash-chained audit record.
    pub fn set_policy_consent_with_audit(
        &mut self,
        audit: &mut AuditLog,
        pid: ProcessId,
        resource_id: u32,
        granted: bool,
        rights: CapRights,
        timestamp: u64,
        audit_event: AuditEventType,
        allow_emergency_reserve: bool,
    ) -> Result<(u64, u64), &'static str> {
        let (slot_idx, bumping_count) = if let Some(idx) = self.find_target_slot_idx(pid, resource_id) {
            (idx, false)
        } else if self.count < MAX_CONSENT_RECORDS {
            (self.count, true)
        } else {
            let idx = self
                .find_reclaimable_slot(pid, resource_id, timestamp)
                .ok_or("Consent record capacity exceeded")?;
            (idx, false)
        };

        let reserve = if allow_emergency_reserve {
            0
        } else {
            AUDIT_EMERGENCY_RESERVE
        };
        if !audit.can_record_with_reserve(1, reserve) {
            return Err("Audit log capacity exceeded (fail-closed)");
        }

        let eff_ts = self.effective_time(timestamp);
        let eff_rights = if granted { rights } else { CapRights::NONE };
        let audit_seq = audit
            .record(audit_event, pid, resource_id, eff_rights, eff_ts)
            .map_err(|_| "Audit log capacity exceeded (fail-closed)")?;

        let ts_committed = self.advance_clock(timestamp);
        let consent_id = self.next_id;
        self.next_id += 1;

        // If any duplicate records existed for this (pid, resource_id), neutralize them cleanly
        // so `query_granted_rights` / `check_consent` always observes only the latest atomic decision.
        for i in 0..self.count {
            if i != slot_idx
                && self.records[i].requesting_pid == pid
                && self.records[i].resource_id == resource_id
            {
                self.records[i].decision = ConsentDecision::Revoked;
                self.records[i].granted_rights = CapRights::NONE;
            }
        }

        self.records[slot_idx] = ConsentRecord {
            consent_id,
            requesting_pid: pid,
            resource_id,
            requested_rights: rights,
            granted_rights: eff_rights,
            decision: if granted {
                ConsentDecision::Granted
            } else {
                ConsentDecision::Revoked
            },
            timestamp: ts_committed,
            expiration: 0,
            audit_seq,
            is_one_time: false,
            use_count: 0,
            max_uses: 0,
        };
        if bumping_count {
            self.count += 1;
        }
        Ok((audit_seq, consent_id))
    }

    /// Submits the explicit user decision from the trusted UI channel
    pub fn submit_decision(
        &mut self,
        consent_id: u64,
        decision: ConsentDecision,
        granted_rights: CapRights,
        timestamp: u64,
    ) -> Result<ConsentRecord, &'static str> {
        let mut audit = AUDIT_LOG.lock_irqsave();
        self.submit_decision_with_audit(&mut audit, consent_id, decision, granted_rights, timestamp)
    }

    /// Deterministic user-decision handler accepting an explicit `AuditLog` reference (fail-closed on audit failure).
    pub fn submit_decision_with_audit(
        &mut self,
        audit: &mut AuditLog,
        consent_id: u64,
        decision: ConsentDecision,
        granted_rights: CapRights,
        timestamp: u64,
    ) -> Result<ConsentRecord, &'static str> {
        let idx = self.find_record_idx(consent_id).ok_or("Consent ID not found")?;

        if self.records[idx].decision != ConsentDecision::Pending {
            return Err("Consent request is already completed");
        }
        if decision == ConsentDecision::Pending {
            return Err("Invalid pending decision transition");
        }

        let eff_rights = if decision == ConsentDecision::Granted {
            granted_rights
        } else {
            CapRights::NONE
        };
        let event = if decision == ConsentDecision::Granted {
            AuditEventType::CapabilityGrant
        } else {
            AuditEventType::PolicyDeny
        };

        let eff_ts = self.effective_time(timestamp);
        let audit_seq = audit
            .record(
                event,
                self.records[idx].requesting_pid,
                self.records[idx].resource_id,
                eff_rights,
                eff_ts,
            )
            .map_err(|_| "Audit log capacity exceeded (fail-closed)")?;

        let ts_committed = self.advance_clock(timestamp);
        self.records[idx].decision = decision;
        self.records[idx].granted_rights = eff_rights;
        self.records[idx].timestamp = ts_committed;
        self.records[idx].audit_seq = audit_seq;

        // Deactivate isolated plane and release hardware input back to system
        self.surface.deactivate();

        Ok(self.records[idx])
    }

    /// Handles expiration / timeout for a pending consent request (fails closed)
    pub fn handle_timeout(&mut self, consent_id: u64, current_time: u64) -> Result<(), &'static str> {
        let mut audit = AUDIT_LOG.lock_irqsave();
        self.handle_timeout_with_audit(&mut audit, consent_id, current_time)
    }

    /// Deterministic timeout handler accepting an explicit `AuditLog` reference (fail-closed on audit failure).
    pub fn handle_timeout_with_audit(
        &mut self,
        audit: &mut AuditLog,
        consent_id: u64,
        current_time: u64,
    ) -> Result<(), &'static str> {
        let idx = self.find_record_idx(consent_id).ok_or("Consent ID not found")?;

        if self.records[idx].decision != ConsentDecision::Pending {
            return Err("Consent request is not pending");
        }

        let eff_ts = self.effective_time(current_time);
        let audit_seq = audit
            .record(
                AuditEventType::PolicyDeny,
                self.records[idx].requesting_pid,
                self.records[idx].resource_id,
                CapRights::NONE,
                eff_ts,
            )
            .map_err(|_| "Audit log capacity exceeded (fail-closed)")?;

        let _ = self.advance_clock(current_time);
        self.records[idx].decision = ConsentDecision::TimedOut;
        self.records[idx].granted_rights = CapRights::NONE;
        self.records[idx].audit_seq = audit_seq;

        self.surface.deactivate();
        Ok(())
    }

    /// Consumes a consent permission for a one-time or scoped request
    pub fn consume_consent(&mut self, consent_id: u64, current_time: u64) -> Result<CapRights, &'static str> {
        let eff_time = self.advance_clock(current_time);
        let idx = self.find_record_idx(consent_id).ok_or("Consent ID not found")?;

        if !self.records[idx].is_valid_at(eff_time) {
            return Err("Consent is invalid, expired, exhausted, or not granted");
        }

        self.records[idx].use_count += 1;
        Ok(self.records[idx].granted_rights)
    }

    /// Revokes active consent when an underlying capability is revoked
    pub fn revoke_consent_for_resource(
        &mut self,
        pid: ProcessId,
        resource_id: u32,
        timestamp: u64,
    ) -> Result<usize, &'static str> {
        let mut audit = AUDIT_LOG.lock_irqsave();
        self.revoke_consent_for_resource_with_audit(&mut audit, pid, resource_id, timestamp)
    }

    /// Deterministic revocation handler accepting an explicit `AuditLog` reference (all-or-nothing atomic audit check).
    pub fn revoke_consent_for_resource_with_audit(
        &mut self,
        audit: &mut AuditLog,
        pid: ProcessId,
        resource_id: u32,
        timestamp: u64,
    ) -> Result<usize, &'static str> {
        let mut needed = 0usize;
        for i in 0..self.count {
            if self.records[i].requesting_pid == pid && self.records[i].resource_id == resource_id {
                if self.records[i].decision == ConsentDecision::Granted
                    || self.records[i].decision == ConsentDecision::Pending
                {
                    needed += 1;
                }
            }
        }
        if needed == 0 {
            return Ok(0);
        }
        if !audit.can_record(needed) {
            return Err("Audit log capacity exceeded (fail-closed)");
        }

        let eff_ts = self.effective_time(timestamp);
        let mut revoked_count = 0usize;
        for i in 0..self.count {
            if self.records[i].requesting_pid == pid && self.records[i].resource_id == resource_id {
                if self.records[i].decision == ConsentDecision::Granted
                    || self.records[i].decision == ConsentDecision::Pending
                {
                    let seq = audit
                        .record(
                            AuditEventType::CapabilityRevoke,
                            pid,
                            resource_id,
                            CapRights::NONE,
                            eff_ts,
                        )
                        .map_err(|_| "Audit log capacity exceeded (fail-closed)")?;
                    self.records[i].decision = ConsentDecision::Revoked;
                    self.records[i].granted_rights = CapRights::NONE;
                    self.records[i].audit_seq = seq;
                    revoked_count += 1;
                }
            }
        }

        let _ = self.advance_clock(timestamp);
        if self.surface.is_active() {
            self.surface.deactivate();
        }

        Ok(revoked_count)
    }

    /// Returns whether any record (active or completed) exists for the given subject/resource pair.
    pub fn has_record_for(&self, pid: ProcessId, resource_id: u32) -> bool {
        for i in 0..self.count {
            if self.records[i].requesting_pid == pid && self.records[i].resource_id == resource_id {
                return true;
            }
        }
        false
    }

    /// Queries the active granted `CapRights` bitmap for `(pid, resource_id)` at `current_time`.
    pub fn query_granted_rights(
        &self,
        pid: ProcessId,
        resource_id: u32,
        current_time: u64,
    ) -> CapRights {
        let eff_time = self.effective_time(current_time);
        let mut eff = CapRights::NONE;
        for i in 0..self.count {
            let r = &self.records[i];
            if r.requesting_pid == pid && r.resource_id == resource_id && r.is_valid_at(eff_time) {
                eff = eff.union(r.granted_rights);
            }
        }
        eff
    }

    /// Checks if a valid consent grant exists for a given subject and resource
    pub fn check_consent(
        &self,
        pid: ProcessId,
        resource_id: u32,
        requested_rights: CapRights,
        current_time: u64,
    ) -> bool {
        let eff_time = self.effective_time(current_time);
        for i in 0..self.count {
            let r = &self.records[i];
            if r.requesting_pid == pid && r.resource_id == resource_id {
                if r.is_valid_at(eff_time) && r.granted_rights.contains(requested_rights) {
                    return true;
                }
            }
        }
        false
    }

    /// Attempts to draw on the display plane from an untrusted process (INV-CON-001)
    pub fn attempt_untrusted_overlay(&self, caller_pid: ProcessId) -> Result<(), &'static str> {
        self.surface.verify_surface_access(caller_pid)
    }

    /// Attempts to inject synthetic input while a consent prompt is active (INV-CON-001)
    pub fn attempt_untrusted_input(&self, caller_pid: ProcessId) -> Result<(), &'static str> {
        self.surface.verify_input_injection(caller_pid)
    }

    /// Returns whether the isolated secure display surface is currently active
    pub fn is_prompt_active(&self) -> bool {
        self.surface.is_active()
    }

    /// Total number of consent records stored
    pub fn len(&self) -> usize {
        self.count
    }

    /// Retrieves a record by consent_id
    pub fn get_record(&self, consent_id: u64) -> Option<&ConsentRecord> {
        self.find_record_idx(consent_id).map(|idx| &self.records[idx])
    }
}
