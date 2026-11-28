//! Consent Record Schema (Consent Broker v1)
//! Compliant with Bible §8.9 (SP-21), §10, §14 and Invariant INV-CON-001.

use crate::capability::rights::CapRights;
use crate::task::ProcessId;

/// Explicit user decision status for a consent request
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ConsentDecision {
    Pending = 0,
    Granted = 1,
    Denied = 2,
    TimedOut = 3,
    Revoked = 4,
}

/// Structured, cryptographically auditable consent record
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

impl ConsentRecord {
    pub const fn empty() -> Self {
        Self {
            consent_id: 0,
            requesting_pid: 0,
            resource_id: 0,
            requested_rights: CapRights::NONE,
            granted_rights: CapRights::NONE,
            decision: ConsentDecision::Pending,
            timestamp: 0,
            expiration: 0,
            audit_seq: 0,
            is_one_time: false,
            use_count: 0,
            max_uses: 0,
        }
    }

    /// Checks if this consent record is currently valid and active (fails closed on clock regression).
    pub fn is_valid_at(&self, current_time: u64) -> bool {
        if self.decision != ConsentDecision::Granted {
            return false;
        }
        if self.expiration > 0 {
            if current_time < self.timestamp {
                return false;
            }
            if current_time > self.expiration {
                return false;
            }
        }
        if self.is_one_time && self.use_count >= self.max_uses {
            return false;
        }
        true
    }
}
