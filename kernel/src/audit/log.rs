//! Cryptographic Append-Only Audit Log with SHA-256 Hash Chaining (Audit v1)
//! Compliant with Bible §8.9 (SP-20), §10, §14 and Invariant INV-AUD-001.

use crate::audit::entry::{AuditEntry, AuditEventType};
use crate::audit::sha256::Sha256;
use crate::capability::rights::CapRights;
use crate::task::ProcessId;

/// Maximum number of audit records stored in bounded static kernel memory
pub const MAX_AUDIT_ENTRIES: usize = 128;

/// Final slots reserved for emergency security revocations / AIS Kill Switch (`HIGH-01`).
pub const AUDIT_EMERGENCY_RESERVE: usize = 4;

/// Audit log structure enforcing cryptographic hash chaining (INV-AUD-001)
pub struct AuditLog {
    entries: [AuditEntry; MAX_AUDIT_ENTRIES],
    count: usize,
}

impl AuditLog {
    /// Creates a new uninitialized audit log
    pub const fn new() -> Self {
        Self {
            entries: [AuditEntry::empty(); MAX_AUDIT_ENTRIES],
            count: 0,
        }
    }

    /// Initializes the audit log by creating the cryptographic Genesis entry
    pub fn init(&mut self) {
        if self.count == 0 {
            let mut genesis = AuditEntry {
                sequence: 0,
                timestamp: 0,
                event_type: AuditEventType::Genesis,
                subject_pid: 0,
                target_id: 0,
                rights: CapRights::NONE,
                prev_hash: [0u8; 32],
                entry_hash: [0u8; 32],
            };
            genesis.entry_hash = genesis.compute_hash();
            self.entries[0] = genesis;
            self.count = 1;
        }
    }

    /// Appends a new audit record to the hash chain
    pub fn record(
        &mut self,
        event_type: AuditEventType,
        subject_pid: ProcessId,
        target_id: u32,
        rights: CapRights,
        timestamp: u64,
    ) -> Result<u64, i64> {
        if self.count == 0 {
            self.init();
        }

        if self.count >= MAX_AUDIT_ENTRIES {
            return Err(-1); // Log capacity exceeded
        }

        let prev_hash = self.entries[self.count - 1].entry_hash;
        let seq = self.count as u64;

        let mut entry = AuditEntry {
            sequence: seq,
            timestamp,
            event_type,
            subject_pid,
            target_id,
            rights,
            prev_hash,
            entry_hash: [0u8; 32],
        };
        entry.entry_hash = entry.compute_hash();

        self.entries[self.count] = entry;
        self.count += 1;

        Ok(seq)
    }

    /// Total number of recorded audit entries
    pub fn len(&self) -> usize {
        self.count
    }

    /// Remaining event slots available before hitting `MAX_AUDIT_ENTRIES`
    pub fn remaining_capacity(&self) -> usize {
        let effective_used = if self.count == 0 { 1 } else { self.count };
        MAX_AUDIT_ENTRIES.saturating_sub(effective_used)
    }

    /// Returns whether at least `needed` event slots are available while keeping `reserve` emergency slots free
    pub fn can_record_with_reserve(&self, needed: usize, reserve: usize) -> bool {
        self.remaining_capacity() >= needed.saturating_add(reserve)
    }

    /// Returns whether at least `needed` event slots remain
    pub fn can_record(&self, needed: usize) -> bool {
        self.can_record_with_reserve(needed, 0)
    }

    /// Returns whether the audit log has zero writable event capacity remaining
    pub fn is_exhausted(&self) -> bool {
        self.remaining_capacity() == 0
    }

    /// Returns whether the log is empty
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Retrieves an entry by index
    pub fn get_entry(&self, index: usize) -> Option<&AuditEntry> {
        if index < self.count {
            Some(&self.entries[index])
        } else {
            None
        }
    }

    /// Retrieves the most recent entry
    pub fn last_entry(&self) -> Option<&AuditEntry> {
        if self.count > 0 {
            Some(&self.entries[self.count - 1])
        } else {
            None
        }
    }

    /// Verifies the cryptographic integrity of the entire audit chain (INV-AUD-001)
    ///
    /// Returns Ok(()) if all entries have valid hashes and the chain is unbroken.
    /// Returns Err((corrupted_index, reason)) if tamper or corruption is detected.
    pub fn verify_integrity(&self) -> Result<(), (usize, &'static str)> {
        if self.count == 0 {
            return Ok(());
        }

        // Verify Genesis entry
        let genesis = &self.entries[0];
        if genesis.prev_hash != [0u8; 32] {
            return Err((0, "Genesis prev_hash is non-zero"));
        }
        if genesis.compute_hash() != genesis.entry_hash {
            return Err((0, "Genesis hash mismatch / corrupted"));
        }

        // Verify hash chain
        for i in 1..self.count {
            let prev = &self.entries[i - 1];
            let curr = &self.entries[i];

            if curr.prev_hash != prev.entry_hash {
                return Err((i, "Hash chain link broken: prev_hash mismatch"));
            }
            if curr.compute_hash() != curr.entry_hash {
                return Err((i, "Entry content hash mismatch: payload modified"));
            }
        }

        Ok(())
    }

    /// Artificially introduces a 1-bit tamper for testing tamper resistance (INV-AUD-001)
    pub fn tamper_flip_byte(&mut self, index: usize, byte_offset: usize) -> Result<(), &'static str> {
        if index >= self.count {
            return Err("Index out of bounds");
        }
        if byte_offset >= 32 {
            return Err("Byte offset out of bounds");
        }
        self.entries[index].entry_hash[byte_offset] ^= 0x01;
        Ok(())
    }

    /// Artificially introduces a 1-bit tamper in the payload of an entry (e.g. rights)
    pub fn tamper_flip_payload(&mut self, index: usize) -> Result<(), &'static str> {
        if index >= self.count {
            return Err("Index out of bounds");
        }
        self.entries[index].rights = CapRights::from_bits(
            self.entries[index].rights.bits() ^ 0x01
        );
        Ok(())
    }

    /// Artificially introduces a 1-bit tamper in the prev_hash link
    pub fn tamper_flip_prev_hash(&mut self, index: usize, byte_offset: usize) -> Result<(), &'static str> {
        if index >= self.count {
            return Err("Index out of bounds");
        }
        if byte_offset >= 32 {
            return Err("Byte offset out of bounds");
        }
        self.entries[index].prev_hash[byte_offset] ^= 0x01;
        Ok(())
    }

    /// Computes a cryptographic seal over the entire log state up to the current entry (INV-AUD-001)
    /// Guarantees that historical entries cannot be silently truncated or rolled back.
    pub fn compute_seal(&self) -> Option<[u8; 32]> {
        if self.count == 0 {
            return None;
        }
        let last = &self.entries[self.count - 1];
        let mut hasher = Sha256::new();
        hasher.update(b"INDK_AUDIT_SEAL_V1");
        hasher.update(&last.sequence.to_be_bytes());
        hasher.update(&(self.count as u64).to_be_bytes());
        hasher.update(&last.entry_hash);
        Some(hasher.finalize())
    }

    /// Verifies that the audit log matches an issued checkpoint seal
    pub fn verify_seal(&self, expected_seal: &[u8; 32]) -> bool {
        match self.compute_seal() {
            Some(seal) => &seal == expected_seal,
            None => false,
        }
    }

    /// Restores an entry after a tamper test or populates a test clone
    pub fn restore_entry(&mut self, index: usize, entry: AuditEntry) -> Result<(), &'static str> {
        if index > self.count || index >= MAX_AUDIT_ENTRIES {
            return Err("Index out of bounds");
        }
        self.entries[index] = entry;
        if index == self.count {
            self.count += 1;
        }
        Ok(())
    }
}
