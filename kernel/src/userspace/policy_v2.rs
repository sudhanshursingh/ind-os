//! Kernel Policy Engine v2 Verification Harness (SP-43)
//!
//! Constitutional References:
//! - Bible §8.12: Policy engine v2 (standing user policies, conflict resolution, dry-run simulation)
//! - INV-POL-001: Standing policy immutability & revocability
//! - INV-POL-002: Deterministic conflict resolution
//! - INV-POL-003: Side-effect-free dry-run simulation
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero unsafe code in new modules

use crate::sync::Spinlock;
use crate::userspace::intent_broker::KernelActionCategory;
use crate::{log_info, println, stage_marker};

pub const MAX_STANDING_POLICIES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelPolicyLifecycleState {
    Active,
    Suspended,
    Revoked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelStandingPolicy {
    pub policy_id: u32,
    pub name: &'static str,
    pub category: KernelActionCategory,
    pub action_code: u32,
    pub state: KernelPolicyLifecycleState,
    pub is_deny: bool,
    pub priority: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelDryRunReport {
    pub would_allow: bool,
    pub firing_rule_id: Option<u32>,
    pub needs_consent: bool,
    pub conflicts_detected: u32,
}

pub struct KernelPolicyEngineV2 {
    policies: [Option<KernelStandingPolicy>; MAX_STANDING_POLICIES],
    count: usize,
    next_id: u32,
}

impl KernelPolicyEngineV2 {
    pub const fn new() -> Self {
        Self {
            policies: [None; MAX_STANDING_POLICIES],
            count: 0,
            next_id: 3001,
        }
    }

    pub fn reset(&mut self) {
        self.policies = [None; MAX_STANDING_POLICIES];
        self.count = 0;
        self.next_id = 3001;
    }

    pub fn register_policy(
        &mut self,
        name: &'static str,
        category: KernelActionCategory,
        action_code: u32,
        is_deny: bool,
        priority: u16,
    ) -> Result<u32, ()> {
        if self.count >= MAX_STANDING_POLICIES {
            return Err(());
        }
        let id = self.next_id;
        self.next_id += 1;

        self.policies[self.count] = Some(KernelStandingPolicy {
            policy_id: id,
            name,
            category,
            action_code,
            state: KernelPolicyLifecycleState::Active,
            is_deny,
            priority,
        });
        self.count += 1;
        Ok(id)
    }

    pub fn revoke_policy(&mut self, policy_id: u32) -> Result<(), ()> {
        for i in 0..self.count {
            if let Some(ref mut p) = self.policies[i] {
                if p.policy_id == policy_id {
                    p.state = KernelPolicyLifecycleState::Revoked;
                    return Ok(());
                }
            }
        }
        Err(())
    }

    pub fn suspend_policy(&mut self, policy_id: u32) -> Result<(), ()> {
        for i in 0..self.count {
            if let Some(ref mut p) = self.policies[i] {
                if p.policy_id == policy_id {
                    p.state = KernelPolicyLifecycleState::Suspended;
                    return Ok(());
                }
            }
        }
        Err(())
    }

    pub fn resume_policy(&mut self, policy_id: u32) -> Result<(), ()> {
        for i in 0..self.count {
            if let Some(ref mut p) = self.policies[i] {
                if p.policy_id == policy_id {
                    p.state = KernelPolicyLifecycleState::Active;
                    return Ok(());
                }
            }
        }
        Err(())
    }

    pub fn inspect_policy(&self, policy_id: u32) -> Option<&KernelStandingPolicy> {
        for i in 0..self.count {
            if let Some(ref p) = self.policies[i] {
                if p.policy_id == policy_id {
                    return Some(p);
                }
            }
        }
        None
    }

    pub fn active_count(&self) -> usize {
        let mut n = 0;
        for i in 0..self.count {
            if let Some(ref p) = self.policies[i] {
                if p.state == KernelPolicyLifecycleState::Active {
                    n += 1;
                }
            }
        }
        n
    }

    pub fn total_count(&self) -> usize {
        self.count
    }

    /// Evaluates action under conflict resolution rules (INV-POL-002).
    pub fn evaluate(&self, category: KernelActionCategory, action_code: u32) -> bool {
        let report = self.simulate_dry_run(category, action_code);
        report.would_allow
    }

    /// Side-effect-free dry-run simulation of a prospective action proposal (INV-POL-003).
    pub fn simulate_dry_run(&self, category: KernelActionCategory, action_code: u32) -> KernelDryRunReport {
        let mut highest_deny: Option<(u16, u32)> = None;
        let mut highest_allow: Option<(u16, u32)> = None;

        for i in 0..self.count {
            if let Some(ref p) = self.policies[i] {
                // Only consider Active policies (Suspended/Revoked are ignored per INV-POL-001)
                if p.state == KernelPolicyLifecycleState::Active
                    && p.category == category
                    && (p.action_code == 0xFFFF || p.action_code == action_code)
                {
                    if p.is_deny {
                        if highest_deny.is_none() || p.priority > highest_deny.unwrap().0 {
                            highest_deny = Some((p.priority, p.policy_id));
                        }
                    } else {
                        if highest_allow.is_none() || p.priority > highest_allow.unwrap().0 {
                            highest_allow = Some((p.priority, p.policy_id));
                        }
                    }
                }
            }
        }

        let conflicts = if highest_deny.is_some() && highest_allow.is_some() { 1 } else { 0 };

        // Conflict resolution: explicit deny overrides allow if deny_prio >= allow_prio (INV-POL-002)
        if let Some((deny_prio, deny_id)) = highest_deny {
            let allow_prio = highest_allow.map(|(p, _)| p).unwrap_or(0);
            if deny_prio >= allow_prio {
                return KernelDryRunReport {
                    would_allow: false,
                    firing_rule_id: Some(deny_id),
                    needs_consent: false,
                    conflicts_detected: conflicts,
                };
            }
        }

        if let Some((_, allow_id)) = highest_allow {
            return KernelDryRunReport {
                would_allow: true,
                firing_rule_id: Some(allow_id),
                needs_consent: false,
                conflicts_detected: conflicts,
            };
        }

        // Default-deny if no rule matches
        KernelDryRunReport {
            would_allow: false,
            firing_rule_id: None,
            needs_consent: true,
            conflicts_detected: 0,
        }
    }
}

/// Global system singleton for Policy Engine v2
pub static GLOBAL_POLICY_V2: Spinlock<KernelPolicyEngineV2> = Spinlock::new(KernelPolicyEngineV2::new());

/// Executes Stages 162 through 166 during post-MMU kernel bootstrap.
/// Verifies standing user policies, deterministic conflict resolution, and dry-run simulation.
pub fn run_policy_v2_verification() {
    // Stage 162: Policy Engine v2 Subsystem Initialization
    stage_marker!("162_POLICY_V2_INIT", "Policy engine v2 initialized with standing policy registry");
    let mut policy_v2 = KernelPolicyEngineV2::new();
    log_info!("policy", "Policy Engine v2 online: standing user policies & dry-run evaluator ready");

    // Stage 163: Standing User Policies as First-Class Objects (INV-POL-001)
    stage_marker!("163_POLICY_V2_FIRST_CLASS_OBJECT", "Standing policies lifecycle (Active, Suspended, Revoked) verified");
    let p_allow_id = policy_v2.register_policy(
        "allow_user_bluetooth",
        KernelActionCategory::DeviceControl,
        101,
        false, // Allow
        10,    // priority 10
    ).expect("Policy registration failed");

    // Verify inspection
    let inspected = policy_v2.inspect_policy(p_allow_id).expect("Policy must be inspectable");
    assert_eq!(inspected.name, "allow_user_bluetooth");
    assert_eq!(inspected.state, KernelPolicyLifecycleState::Active);

    // Verify evaluation allows action
    assert!(policy_v2.evaluate(KernelActionCategory::DeviceControl, 101));

    // Verify suspension temporarily halts rule
    policy_v2.suspend_policy(p_allow_id).expect("Suspension failed");
    assert_eq!(policy_v2.inspect_policy(p_allow_id).unwrap().state, KernelPolicyLifecycleState::Suspended);
    assert!(!policy_v2.evaluate(KernelActionCategory::DeviceControl, 101), "Suspended policy must not allow");

    // Verify resumption reactivates rule
    policy_v2.resume_policy(p_allow_id).expect("Resumption failed");
    assert_eq!(policy_v2.inspect_policy(p_allow_id).unwrap().state, KernelPolicyLifecycleState::Active);
    assert!(policy_v2.evaluate(KernelActionCategory::DeviceControl, 101), "Resumed policy must allow");

    // Verify revocation transitions state and denies subsequent evaluations
    policy_v2.revoke_policy(p_allow_id).expect("Revocation failed");
    let revoked = policy_v2.inspect_policy(p_allow_id).unwrap();
    assert_eq!(revoked.state, KernelPolicyLifecycleState::Revoked);
    assert!(!policy_v2.evaluate(KernelActionCategory::DeviceControl, 101));

    log_info!("policy", "Standing policy lifecycle verified: inspectable, revocable without restart (INV-POL-001 PASSED)");

    // Stage 164: Deterministic Conflict Resolution (INV-POL-002)
    stage_marker!("164_POLICY_V2_CONFLICT_RESOLUTION", "Deterministic conflict resolution (Deny overrides Allow) verified");
    {
        // Re-register Allow rule (priority 10)
        let _ = policy_v2.register_policy("allow_bluetooth", KernelActionCategory::DeviceControl, 101, false, 10);
        // Register competing Deny rule (priority 10 - tie break must favor Deny)
        let _ = policy_v2.register_policy("deny_bluetooth_lockdown", KernelActionCategory::DeviceControl, 101, true, 10);

        let allowed = policy_v2.evaluate(KernelActionCategory::DeviceControl, 101);
        assert!(!allowed, "Explicit Deny must override Allow at equal/higher priority (INV-POL-002)");

        log_info!("policy", "Conflict resolution verified: explicit Deny overrides Allow on equal priority (INV-POL-002 PASSED)");
    }

    // Stage 165: Side-Effect-Free Dry-Run Simulation (INV-POL-003)
    stage_marker!("165_POLICY_V2_DRY_RUN_SIMULATION", "Side-effect-free dry-run simulation verified");
    {
        let dry_run = policy_v2.simulate_dry_run(KernelActionCategory::DeviceControl, 101);
        assert!(!dry_run.would_allow);
        assert!(dry_run.firing_rule_id.is_some());
        assert_eq!(dry_run.conflicts_detected, 1);

        // Dry-run on an unknown action requires consent (default-deny)
        let dry_run_unknown = policy_v2.simulate_dry_run(KernelActionCategory::FileOperation, 999);
        assert!(!dry_run_unknown.would_allow);
        assert!(dry_run_unknown.needs_consent);

        log_info!("policy", "Dry-run simulation verified: prospective evaluation returned without state mutation (INV-POL-003 PASSED)");
    }

    // Stage 166: Sprint SP-43 Milestone Reached
    stage_marker!("166_SP43_POLICY_READY", "Sprint SP-43 Policy Engine v2 Milestone REACHED");
    println!("--------------------------------------------------");
    println!(" [SP-43] Sprint SP-43 Policy Engine v2 Milestone REACHED.");
    println!(" [SP-43] - Standing User Policies as First-Class Objects (INV-POL-001),");
    println!(" [SP-43] - Deterministic Conflict Resolution (INV-POL-002),");
    println!(" [SP-43] - Side-Effect-Free Dry-Run Simulation (INV-POL-003),");
    println!(" [SP-43] - Atomic Policy Revocation & Default-Deny Posture.");
    println!("==================================================");
}
