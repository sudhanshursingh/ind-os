//! Trusted Consent Broker Subsystem (Consent Broker v1)
//! Compliant with Bible §8.9 (SP-21), §10, §14 and Invariant INV-CON-001.

pub mod broker;
pub mod record;
pub mod surface;
pub mod tests;
pub mod ui_bridge;

use crate::sync::spinlock::{LockRank, Spinlock};
pub use broker::{ConsentBroker, MAX_CONSENT_RECORDS};
pub use record::{ConsentDecision, ConsentRecord};
pub use surface::{IsolatedSurface, PlaneId};
pub use tests::run_consent_tests;
pub use ui_bridge::KERNEL_UI_SECURITY_HOOKS;

/// Global Consent Broker instance protected by IRQ-safe spinlock.
/// Strict lock hierarchy: `CONSENT_BROKER -> POLICY_ENGINE -> AUDIT_LOG` (`LOW-01`).
pub static CONSENT_BROKER: Spinlock<ConsentBroker> =
    Spinlock::new_ranked(ConsentBroker::new(), LockRank::ConsentBroker, true);
