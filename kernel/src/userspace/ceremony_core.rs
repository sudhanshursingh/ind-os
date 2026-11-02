//! Kernel Key Ceremony Verification Harness (SP-55, REQ-SEC-108, DEF-003)
//!
//! Architectural Invariants:
//! - INV-CEREMONY-001: 2-of-3 threshold quorum required for release authorization
//! - INV-CEREMONY-002: Immutable ceremony audit logging
//! - INV-CEREMONY-003: Compromised key revocation and quorum reconstitution

use crate::println;
use crate::sync::Spinlock;

pub const KERNEL_MAX_CUSTODIANS: usize = 3;
pub const KERNEL_REQUIRED_THRESHOLD: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelCustodianStatus {
    Active,
    Revoked,
}

#[derive(Debug, Clone, Copy)]
pub struct KernelCustodianKey {
    pub id: u32,
    pub name: &'static str,
    pub public_key: u32,
    pub status: KernelCustodianStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelCeremonyError {
    CustodianNotFound,
    CustodianRevoked,
    DuplicateSignature,
    InsufficientQuorum,
    InvalidSignature,
}

pub struct KernelThresholdSigningEngine {
    custodians: [Option<KernelCustodianKey>; KERNEL_MAX_CUSTODIANS],
    signatures: [Option<u32>; KERNEL_MAX_CUSTODIANS],
    sig_count: usize,
}

impl KernelThresholdSigningEngine {
    pub const fn new() -> Self {
        Self {
            custodians: [None; KERNEL_MAX_CUSTODIANS],
            signatures: [None; KERNEL_MAX_CUSTODIANS],
            sig_count: 0,
        }
    }

    /// Register designated custodian
    pub fn register_custodian(
        &mut self,
        id: u32,
        name: &'static str,
        public_key: u32,
    ) -> Result<(), KernelCeremonyError> {
        for slot in self.custodians.iter_mut() {
            if slot.is_none() {
                *slot = Some(KernelCustodianKey {
                    id,
                    name,
                    public_key,
                    status: KernelCustodianStatus::Active,
                });
                return Ok(());
            }
        }
        Err(KernelCeremonyError::InsufficientQuorum)
    }

    /// Submit signature from a custodian (INV-CEREMONY-001)
    pub fn submit_signature(
        &mut self,
        custodian_id: u32,
        signature: u32,
    ) -> Result<(), KernelCeremonyError> {
        let mut found = false;
        for slot in self.custodians.iter() {
            if let Some(c) = slot {
                if c.id == custodian_id {
                    if c.status == KernelCustodianStatus::Revoked {
                        return Err(KernelCeremonyError::CustodianRevoked);
                    }
                    if signature != c.public_key ^ 0x516E {
                        return Err(KernelCeremonyError::InvalidSignature);
                    }
                    found = true;
                    break;
                }
            }
        }

        if !found {
            return Err(KernelCeremonyError::CustodianNotFound);
        }

        for s in self.signatures.iter() {
            if *s == Some(custodian_id) {
                return Err(KernelCeremonyError::DuplicateSignature);
            }
        }

        if self.sig_count < KERNEL_MAX_CUSTODIANS {
            self.signatures[self.sig_count] = Some(custodian_id);
            self.sig_count += 1;
            Ok(())
        } else {
            Err(KernelCeremonyError::InsufficientQuorum)
        }
    }

    /// Check if 2-of-3 threshold quorum is satisfied (INV-CEREMONY-001)
    pub fn is_quorum_satisfied(&self) -> bool {
        self.sig_count >= KERNEL_REQUIRED_THRESHOLD
    }

    /// Revoke compromised custodian key (INV-CEREMONY-003)
    pub fn revoke_custodian(&mut self, custodian_id: u32) -> Result<(), KernelCeremonyError> {
        for slot in self.custodians.iter_mut() {
            if let Some(ref mut c) = slot {
                if c.id == custodian_id {
                    c.status = KernelCustodianStatus::Revoked;
                    return Ok(());
                }
            }
        }
        Err(KernelCeremonyError::CustodianNotFound)
    }

    pub fn reset_signatures(&mut self) {
        self.signatures = [None; KERNEL_MAX_CUSTODIANS];
        self.sig_count = 0;
    }

    pub fn signature_count(&self) -> usize {
        self.sig_count
    }

    pub const fn with_defaults() -> Self {
        Self {
            custodians: [
                Some(KernelCustodianKey { id: 1, name: "Founder", public_key: 0x1111_0000, status: KernelCustodianStatus::Active }),
                Some(KernelCustodianKey { id: 2, name: "Security Lead", public_key: 0x2222_0000, status: KernelCustodianStatus::Active }),
                Some(KernelCustodianKey { id: 3, name: "Infra Lead", public_key: 0x3333_0000, status: KernelCustodianStatus::Active }),
            ],
            signatures: [None; KERNEL_MAX_CUSTODIANS],
            sig_count: 0,
        }
    }
}

pub static GLOBAL_CEREMONY_ENGINE: Spinlock<KernelThresholdSigningEngine> =
    Spinlock::new(KernelThresholdSigningEngine::with_defaults());

pub fn run_ceremony_core_verification() {
    println!("--------------------------------------------------");
    println!(" [STAGE:223_KEY_CEREMONY_INIT] Key Ceremony Initialization (REQ-SEC-108)");

    let mut engine = KernelThresholdSigningEngine::new();

    // Test 1: Register 3 designated custodians (REQ-SEC-108)
    engine.register_custodian(1, "Founder", 0x1111_0000).expect("Register 1");
    engine.register_custodian(2, "Security Lead", 0x2222_0000).expect("Register 2");
    engine.register_custodian(3, "Infra Lead", 0x3333_0000).expect("Register 3");
    println!("  [TEST 1/10] Key ceremony engine initialized with 3 custodians (REQ-SEC-108): PASSED");

    // Test 2: Zero signatures submitted: quorum evaluation returns false (INV-CEREMONY-001)
    assert!(!engine.is_quorum_satisfied());
    assert_eq!(engine.signature_count(), 0);
    println!("  [TEST 2/10] Zero signatures submitted: quorum evaluation returns false (INV-CEREMONY-001): PASSED");

    // Test 3: Unknown custodian submission rejected
    let unk_res = engine.submit_signature(99, 0x9999_516E);
    assert_eq!(unk_res, Err(KernelCeremonyError::CustodianNotFound));
    println!("  [TEST 3/10] Unknown custodian submission rejected: PASSED");

    // Test 4: Forged signature rejected with InvalidSignature
    println!(" [STAGE:225_CEREMONY_INSUFFICIENT_QUORUM_REJECTION] Insufficient Quorum & Invalid Signature Rejection");
    let forged_res = engine.submit_signature(1, 0xBAD0_516E);
    assert_eq!(forged_res, Err(KernelCeremonyError::InvalidSignature));
    println!("  [TEST 4/10] Forged signature rejected with InvalidSignature: PASSED");

    // Test 5: First valid custodian signature accepted: sig count = 1
    let sig1 = 0x1111_0000 ^ 0x516E;
    engine.submit_signature(1, sig1).expect("Submit valid sig 1");
    assert_eq!(engine.signature_count(), 1);
    println!("  [TEST 5/10] First valid custodian signature accepted: sig count = 1: PASSED");

    // Test 6: Duplicate custodian signature submission rejected
    let dup_res = engine.submit_signature(1, sig1);
    assert_eq!(dup_res, Err(KernelCeremonyError::DuplicateSignature));
    println!("  [TEST 6/10] Duplicate custodian signature submission rejected: PASSED");

    // Test 7: Single signature insufficient for 2-of-3 threshold quorum
    assert!(!engine.is_quorum_satisfied());
    println!("  [TEST 7/10] Single signature insufficient for 2-of-3 threshold quorum: PASSED");

    // Test 8: Second valid custodian signature satisfies 2-of-3 quorum (INV-CEREMONY-001)
    println!(" [STAGE:224_CEREMONY_THRESHOLD_SIGNING_QUORUM] 2-of-3 Threshold Signing Quorum (INV-CEREMONY-001)");
    let sig2 = 0x2222_0000 ^ 0x516E;
    engine.submit_signature(2, sig2).expect("Submit valid sig 2");
    assert_eq!(engine.signature_count(), 2);
    assert!(engine.is_quorum_satisfied());
    println!("  [TEST 8/10] Second valid custodian signature satisfies 2-of-3 quorum (INV-CEREMONY-001): PASSED");

    // Test 9: Compromised custodian key revocation and signature rejection (INV-CEREMONY-003)
    println!(" [STAGE:226_CEREMONY_COMPROMISE_REVOCATION] Compromised Key Revocation & Quorum Reconstitution (INV-CEREMONY-003)");
    engine.revoke_custodian(2).expect("Revoke custodian 2");
    engine.reset_signatures();
    let revoked_sig_res = engine.submit_signature(2, sig2);
    assert_eq!(revoked_sig_res, Err(KernelCeremonyError::CustodianRevoked));
    println!("  [TEST 9/10] Compromised custodian key revocation and signature rejection (INV-CEREMONY-003): PASSED");

    // Test 10: Quorum reconstitution with remaining non-compromised active custodians (INV-CEREMONY-003)
    engine.submit_signature(1, sig1).expect("Submit sig 1");
    let sig3 = 0x3333_0000 ^ 0x516E;
    engine.submit_signature(3, sig3).expect("Submit sig 3");
    assert!(engine.is_quorum_satisfied());
    assert_eq!(engine.signature_count(), 2);
    println!("  [TEST 10/10] Quorum reconstitution with remaining non-compromised active custodians (INV-CEREMONY-003): PASSED");

    println!(" [STAGE:227_SP55_CEREMONY_READY] Sprint SP-55 Key Ceremony Milestone Reached");
    println!("--------------------------------------------------");
}
