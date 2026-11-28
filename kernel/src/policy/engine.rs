//! Enforcement Layer (ENF) Policy Engine v1
//! Compliant with Bible §6.3, §8.9 (SP-19) and Machine Invariants:
//! - INV-ENF-001: Default-Deny Security Model
//! - INV-ENF-002: Deterministic Precedence & Versioned Rule Resolution

use crate::capability::rights::CapRights;
use crate::capability::table::{CapType, Capability};
use crate::policy::rule::{PolicyAction, PolicyDecision, PolicyRule, Resource, Subject};
use crate::syscall::{EBADF, ENOMEM, EPERM};
use crate::task::ProcessId;

pub const MAX_POLICY_RULES: usize = 64;

/// ENF Policy Engine evaluating declarative rules on capability accesses
pub struct PolicyEngine {
    pub rules: [PolicyRule; MAX_POLICY_RULES],
    pub active_version: u32,
    pub rule_count: usize,
    pub default_deny: bool,
}

impl PolicyEngine {
    pub const fn new() -> Self {
        Self {
            rules: [PolicyRule::empty(); MAX_POLICY_RULES],
            active_version: 1,
            rule_count: 0,
            default_deny: true, // INV-ENF-001: Always default-deny
        }
    }

    /// Adds a policy rule to the engine
    pub fn add_rule(&mut self, rule: PolicyRule) -> Result<u32, i64> {
        for slot in self.rules.iter_mut() {
            if !slot.is_active {
                *slot = rule;
                self.rule_count += 1;
                return Ok(rule.id);
            }
        }
        Err(ENOMEM)
    }

    /// Inserts or atomically replaces a policy rule by `rule.id` pinned to `self.active_version`.
    pub fn upsert_rule(&mut self, mut rule: PolicyRule) -> Result<u32, i64> {
        rule.version = self.active_version;
        rule.is_active = true;
        for slot in self.rules.iter_mut() {
            if slot.is_active && slot.id == rule.id {
                *slot = rule;
                return Ok(rule.id);
            }
        }
        self.add_rule(rule)
    }

    /// Returns whether an `upsert_rule(id)` can succeed without exceeding `MAX_POLICY_RULES`.
    pub fn can_upsert_rule(&self, id: u32) -> bool {
        if self.rules.iter().any(|s| s.is_active && s.id == id) {
            return true;
        }
        self.rules.iter().any(|s| !s.is_active)
    }

    /// Removes a policy rule by id
    pub fn remove_rule(&mut self, id: u32) -> Result<(), i64> {
        for slot in self.rules.iter_mut() {
            if slot.is_active && slot.id == id {
                *slot = PolicyRule::empty();
                self.rule_count = self.rule_count.saturating_sub(1);
                return Ok(());
            }
        }
        Err(EBADF)
    }

    /// Loads a declarative ruleset string, wiping existing active rules and setting version.
    /// Atomic & Fail-Closed (INV-ENF-005): If any declaration is invalid or capacity is exceeded,
    /// the operation fails without committing partial rules.
    pub fn load_declarations(&mut self, version: u32, declarations: &[&str]) -> Result<usize, i64> {
        if declarations.len() > MAX_POLICY_RULES {
            return Err(ENOMEM);
        }

        // Temporary parse buffer for atomic commit
        let mut parsed_rules = [PolicyRule::empty(); MAX_POLICY_RULES];
        let mut loaded = 0;

        for decl in declarations {
            let mut rule = PolicyRule::parse_declaration(decl)?;
            rule.version = version; // Pin rule strictly to this ruleset version (INV-ENF-003)
            parsed_rules[loaded] = rule;
            loaded += 1;
        }

        // Commit atomically
        self.rules = parsed_rules;
        self.rule_count = loaded;
        self.active_version = version;

        Ok(loaded)
    }

    /// Evaluates policy for a subject, resource, and requested rights at the active version (INV-ENF-001..004)
    pub fn evaluate(
        &self,
        subject: &Subject,
        resource: &Resource,
        requested_rights: CapRights,
    ) -> PolicyDecision {
        self.evaluate_at_version(self.active_version, subject, resource, requested_rights)
    }

    /// Evaluates policy for a subject, resource, and requested rights pinned to an explicit version (INV-ENF-003, INV-ENF-004)
    pub fn evaluate_at_version(
        &self,
        target_version: u32,
        subject: &Subject,
        resource: &Resource,
        requested_rights: CapRights,
    ) -> PolicyDecision {
        // If target version does not match active version, fail closed to default-deny (INV-ENF-003, INV-ENF-005)
        if target_version != self.active_version {
            return PolicyDecision::Denied {
                rule_id: None,
                version: target_version,
                reason: "Version Mismatch: Policy version is inactive or unavailable (INV-ENF-003)",
            };
        }

        let mut highest_deny: Option<(u16, u32)> = None;   // (priority, rule_id)
        let mut highest_allow: Option<(u16, u32)> = None;
        let mut highest_consent: Option<(u16, u32)> = None;

        for rule in self.rules.iter() {
            // Version Pinning (INV-ENF-003): Only evaluate active rules belonging strictly to target_version
            if rule.is_active && rule.version == target_version && rule.matches(subject, resource, requested_rights) {
                match rule.action {
                    PolicyAction::Deny => {
                        // Deterministic tie-breaking (INV-ENF-004): higher prio wins; if equal, lower rule_id wins
                        if match highest_deny {
                            None => true,
                            Some((p, id)) => rule.priority > p || (rule.priority == p && rule.id < id),
                        } {
                            highest_deny = Some((rule.priority, rule.id));
                        }
                    }
                    PolicyAction::Allow => {
                        if match highest_allow {
                            None => true,
                            Some((p, id)) => rule.priority > p || (rule.priority == p && rule.id < id),
                        } {
                            highest_allow = Some((rule.priority, rule.id));
                        }
                    }
                    PolicyAction::RequireConsent => {
                        if match highest_consent {
                            None => true,
                            Some((p, id)) => rule.priority > p || (rule.priority == p && rule.id < id),
                        } {
                            highest_consent = Some((rule.priority, rule.id));
                        }
                    }
                }
            }
        }

        // Deterministic Precedence Resolution (INV-ENF-002, INV-ENF-004):
        // 1. Explicit Deny overrides Allow and Consent if Deny priority >= Allow/Consent priority
        if let Some((deny_prio, deny_id)) = highest_deny {
            let allow_prio = highest_allow.map(|(p, _)| p).unwrap_or(0);
            let consent_prio = highest_consent.map(|(p, _)| p).unwrap_or(0);
            if deny_prio >= allow_prio && deny_prio >= consent_prio {
                return PolicyDecision::Denied {
                    rule_id: Some(deny_id),
                    version: target_version,
                    reason: "Explicit Deny Rule Precedence (INV-ENF-002)",
                };
            }
        }

        // 2. Consent takes precedence if higher than Allow
        if let Some((consent_prio, consent_id)) = highest_consent {
            let allow_prio = highest_allow.map(|(p, _)| p).unwrap_or(0);
            if consent_prio >= allow_prio {
                return PolicyDecision::NeedsConsent {
                    rule_id: consent_id,
                    version: target_version,
                };
            }
        }

        // 3. Allow rule
        if let Some((_, allow_id)) = highest_allow {
            return PolicyDecision::Allowed {
                rule_id: allow_id,
                version: target_version,
            };
        }

        // 4. Default-Deny Fallback (INV-ENF-001)
        PolicyDecision::Denied {
            rule_id: None,
            version: target_version,
            reason: "Default-Deny: No matching allow rule (INV-ENF-001)",
        }
    }

    /// Computes effective capability rights combining token rights with policy enforcement (INV-ENF-002).
    /// Enforces: effective_permission = capability_authority AND policy_permission.
    /// A policy ALLOW can NEVER grant rights not present in the capability.
    pub fn effective_rights(
        &self,
        pid: ProcessId,
        cap: &Capability,
        requested_rights: CapRights,
    ) -> Result<CapRights, i64> {
        if !cap.is_valid {
            return Err(EBADF);
        }

        // Capability token check: capability must possess requested rights
        if !cap.rights.contains(requested_rights) {
            return Err(EPERM);
        }

        let resource = match cap.cap_type {
            CapType::Object(kobj_id) => Resource::Object(kobj_id),
            CapType::Endpoint(ep) => Resource::Endpoint(ep),
            CapType::MemoryRegion { base, size } => Resource::MemoryRegion { base, size },
            _ => Resource::Any,
        };

        match self.evaluate(&Subject::Process(pid), &resource, requested_rights) {
            PolicyDecision::Allowed { .. } => {
                // Effective permission is the intersection of capability rights and requested rights
                Ok(cap.rights.intersection(requested_rights))
            }
            PolicyDecision::Denied { .. } | PolicyDecision::NeedsConsent { .. } => Err(EPERM),
        }
    }

    /// Dual-check verification: validates both capability token possession AND standing ENF policy authorization (INV-ENF-002, REQ-SEC-001)
    pub fn check_capability_access(
        &self,
        pid: ProcessId,
        cap: &Capability,
        requested_rights: CapRights,
    ) -> Result<(), i64> {
        self.effective_rights(pid, cap, requested_rights).map(|_| ())
    }

    /// Returns the number of currently active rules
    pub fn active_count(&self) -> usize {
        self.rule_count
    }
}
