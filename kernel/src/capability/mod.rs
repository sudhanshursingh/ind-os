//! Capability-Based Security and Access Control System for IndK
//! Implements unforgeable capability tokens, monotonic attenuation (INV-CAP-001),
//! revocation soundness (INV-CAP-002), object-table reference coherence (INV-CAP-003),
//! and per-process namespace isolation (INV-CAP-004) per Bible §8.9 / §14.

pub mod namespace;
pub mod rights;
pub mod table;
pub mod tests;

pub use namespace::{CapNamespace, NamespaceRegistry, MAX_NAMESPACES};
pub use rights::CapRights;
pub use table::{
    cap_handle_generation, cap_handle_index, make_cap_handle, CapHandle, CapTable, CapType,
    Capability, MAX_CAPABILITIES,
};
pub use tests::{run_capability_tests, run_sp18_delegation_tests};

use crate::sync::{LockRank, Spinlock};

/// Global registry of per-process Capability Namespaces
pub static NAMESPACE_REGISTRY: Spinlock<NamespaceRegistry> =
    Spinlock::new_ranked(NamespaceRegistry::new(), LockRank::NamespaceRegistry, true);
