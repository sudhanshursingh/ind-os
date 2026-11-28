//! Consent Broker Implementation (Consent Broker v1)
//! Compliant with Bible §8.9 (SP-21), §10, §14 and Invariant INV-CON-001.

use crate::audit::{AuditEventType, AuditLog, AUDIT_LOG};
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
}

impl ConsentBroker {
    pub const fn new() -> Self {
        Self {
            surface: IsolatedSurface::new(),
            records: [ConsentRecord::empty(); MAX_CONSENT_RECORDS],
            count: 0,
            next_id: 1,
        }
    }

    fn find_record_idx(&self, consent_id: u64) -> Option<usize> {
        for i in 0..self.count {
            if self.records[i].consent_id == consent_id {
                return Some(i);
            }
        }
        None
    }

    /// Reclaims a completed, inactive slot when the bounded table is full, preferring records for the same target.
    fn find_reclaimable_slot(&self, pid: ProcessId, resource_id: u32, current_time: u64) -> Option<usize> {
        let mut fallback = None;
        for i in 0..self.count {
            let r = &self.records[i];
            let inactive = r.decision != ConsentDecision::Pending && !r.is_valid_at(current_time);
            if inactive {
                if r.requesting_pid == pid && r.resource_id == resource_id {
                    return Some(i);
                }
                if fallback.is_none() {
                    fallback = Some(i);
                }
            }
        }
        fallback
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
        let mut audit = AUDIT_LOG.lock();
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

    /// Deterministic scoped consent request accepting an explicit `AuditLog` reference (avoids lock inversion).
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
        let slot_idx = if self.count < MAX_CONSENT_RECORDS {
            let idx = self.count;
            self.count += 1;
            idx
        } else {
            self.find_reclaimable_slot(requesting_pid, resource_id, timestamp)
                .ok_or("Consent record capacity exceeded")?
        };

        // Activate isolated hardware surface and preempt user input
        self.surface.activate()?;

        let consent_id = self.next_id;
        self.next_id += 1;

        let audit_seq = audit
            .record(
                AuditEventType::PolicyConsentRequired,
                requesting_pid,
                resource_id,
                requested_rights,
                timestamp,
            )
            .unwrap_or(0);

        let expiration = if timeout_duration > 0 {
            timestamp.saturating_add(timeout_duration)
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
            timestamp,
            expiration,
            audit_seq,
            is_one_time,
            use_count: 0,
            max_uses: if is_one_time && max_uses == 0 { 1 } else { max_uses },
        };

        self.records[slot_idx] = record;
        Ok(consent_id)
    }

    /// Submits the explicit user decision from the trusted UI channel
    pub fn submit_decision(
        &mut self,
        consent_id: u64,
        decision: ConsentDecision,
        granted_rights: CapRights,
        timestamp: u64,
    ) -> Result<ConsentRecord, &'static str> {
        let mut audit = AUDIT_LOG.lock();
        self.submit_decision_with_audit(&mut audit, consent_id, decision, granted_rights, timestamp)
    }

    /// Deterministic user-decision handler accepting an explicit `AuditLog` reference.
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

        self.records[idx].decision = decision;
        self.records[idx].granted_rights = if decision == ConsentDecision::Granted {
            granted_rights
        } else {
            CapRights::NONE
        };

        let event = if decision == ConsentDecision::Granted {
            AuditEventType::CapabilityGrant
        } else {
            AuditEventType::PolicyDeny
        };
        let audit_seq = audit
            .record(
                event,
                self.records[idx].requesting_pid,
                self.records[idx].resource_id,
                self.records[idx].granted_rights,
                timestamp,
            )
            .unwrap_or(0);

        self.records[idx].audit_seq = audit_seq;

        // Deactivate isolated plane and release hardware input back to system
        self.surface.deactivate();

        Ok(self.records[idx])
    }

    /// Handles expiration / timeout for a pending consent request (fails closed)
    pub fn handle_timeout(&mut self, consent_id: u64, current_time: u64) -> Result<(), &'static str> {
        let mut audit = AUDIT_LOG.lock();
        self.handle_timeout_with_audit(&mut audit, consent_id, current_time)
    }

    /// Deterministic timeout handler accepting an explicit `AuditLog` reference.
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

        self.records[idx].decision = ConsentDecision::TimedOut;
        self.records[idx].granted_rights = CapRights::NONE;

        let _ = audit.record(
            AuditEventType::PolicyDeny,
            self.records[idx].requesting_pid,
            self.records[idx].resource_id,
            CapRights::NONE,
            current_time,
        );

        self.surface.deactivate();
        Ok(())
    }

    /// Consumes a consent permission for a one-time or scoped request
    pub fn consume_consent(&mut self, consent_id: u64, current_time: u64) -> Result<CapRights, &'static str> {
        let idx = self.find_record_idx(consent_id).ok_or("Consent ID not found")?;

        if !self.records[idx].is_valid_at(current_time) {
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
    ) -> usize {
        let mut audit = AUDIT_LOG.lock();
        self.revoke_consent_for_resource_with_audit(&mut audit, pid, resource_id, timestamp)
    }

    /// Deterministic revocation handler accepting an explicit `AuditLog` reference.
    pub fn revoke_consent_for_resource_with_audit(
        &mut self,
        audit: &mut AuditLog,
        pid: ProcessId,
        resource_id: u32,
        timestamp: u64,
    ) -> usize {
        let mut revoked_count = 0;
        for i in 0..self.count {
            if self.records[i].requesting_pid == pid && self.records[i].resource_id == resource_id {
                if self.records[i].decision == ConsentDecision::Granted || self.records[i].decision == ConsentDecision::Pending {
                    self.records[i].decision = ConsentDecision::Revoked;
                    self.records[i].granted_rights = CapRights::NONE;
                    revoked_count += 1;

                    let _ = audit.record(
                        AuditEventType::CapabilityRevoke,
                        pid,
                        resource_id,
                        CapRights::NONE,
                        timestamp,
                    );
                }
            }
        }

        if self.surface.is_active() {
            self.surface.deactivate();
        }

        revoked_count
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
        let mut eff = CapRights::NONE;
        for i in 0..self.count {
            let r = &self.records[i];
            if r.requesting_pid == pid && r.resource_id == resource_id && r.is_valid_at(current_time) {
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
        for i in 0..self.count {
            let r = &self.records[i];
            if r.requesting_pid == pid && r.resource_id == resource_id {
                if r.is_valid_at(current_time) && r.granted_rights.contains(requested_rights) {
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
