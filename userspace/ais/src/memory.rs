//! Ind OS Personal Memory Store (`indus-ais::memory`)
//!
//! Standards:
//! - REQ-AI-103: Encrypted, scoped, user-editable memory
//! - INV-MEM-001: Scoped, encrypted & user-editable memory
//! - INV-MEM-002: ENF-enforced retention & cryptographic zeroization
//! - Rule N-01: Zero external crates
//! - Rule N-04: Zero unsafe code in new modules

pub const MAX_MEMORY_ITEMS: usize = 16;
pub const MAX_MEMORY_VAL_LEN: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryScope {
    EphemeralSession = 1,
    TaskScoped = 2,
    LongTermPreference = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryStatus {
    Active = 1,
    Edited = 2,
    Tombstoned = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryItem {
    pub item_id: u32,
    pub scope: MemoryScope,
    pub status: MemoryStatus,
    pub owner_uid: u32,
    pub created_at_ms: u64,
    pub expires_at_ms: u64,
    pub key: &'static str,
    pub value_bytes: [u8; MAX_MEMORY_VAL_LEN], // Encrypted ciphertext
    pub value_len: usize,
    pub auth_tag: u32,
    pub key_salt: u32,
}

impl MemoryItem {
    pub fn value_as_str(&self) -> &str {
        core::str::from_utf8(&self.value_bytes[..self.value_len]).unwrap_or("")
    }
}

pub struct PersonalMemoryStore {
    items: [Option<MemoryItem>; MAX_MEMORY_ITEMS],
    count: usize,
    next_id: u32,
    master_key: [u8; 32],
}

impl PersonalMemoryStore {
    pub const fn new() -> Self {
        Self {
            items: [None; MAX_MEMORY_ITEMS],
            count: 0,
            next_id: 7001,
            master_key: [
                0x49, 0x6e, 0x64, 0x4f, 0x53, 0x5f, 0x53, 0x65,
                0x63, 0x75, 0x72, 0x65, 0x5f, 0x4d, 0x65, 0x6d,
                0x6f, 0x72, 0x79, 0x5f, 0x4b, 0x65, 0x79, 0x5f,
                0x32, 0x30, 0x32, 0x36, 0x5f, 0x76, 0x31, 0x2e,
            ],
        }
    }

    fn derive_keystream(master_key: &[u8; 32], salt: u32, out: &mut [u8; MAX_MEMORY_VAL_LEN]) {
        let mut state = [0u32; 16];
        for i in 0..8 {
            state[i] = u32::from_le_bytes([
                master_key[i * 4],
                master_key[i * 4 + 1],
                master_key[i * 4 + 2],
                master_key[i * 4 + 3],
            ]);
        }
        state[8] = 0x6170_7865;
        state[9] = 0x3332_6279;
        state[10] = salt;
        state[11] = 0x6b65_7931;
        state[12] = 0x2074_6520;
        state[13] = 0x6579_6f72;
        state[14] = 0x811c_9dc5;
        state[15] = 0x0100_0193;

        for _ in 0..4 {
            for i in 0..16 {
                state[i] = state[i].wrapping_add(state[(i + 1) % 16]).rotate_left(7);
                state[(i + 2) % 16] ^= state[i];
            }
        }

        for i in 0..16 {
            let bytes = state[i].to_le_bytes();
            out[i * 4] = bytes[0];
            out[i * 4 + 1] = bytes[1];
            out[i * 4 + 2] = bytes[2];
            out[i * 4 + 3] = bytes[3];
        }
    }

    pub fn insert(
        &mut self,
        scope: MemoryScope,
        key: &'static str,
        value: &str,
        created_at_ms: u64,
        ttl_ms: u64,
    ) -> Result<u32, ()> {
        if self.count >= MAX_MEMORY_ITEMS {
            return Err(());
        }

        let id = self.next_id;
        self.next_id += 1;
        let salt = (id * 101) ^ 0xABCD_1234;

        let bytes = value.as_bytes();
        let len = if bytes.len() > MAX_MEMORY_VAL_LEN {
            MAX_MEMORY_VAL_LEN
        } else {
            bytes.len()
        };

        let mut keystream = [0u8; MAX_MEMORY_VAL_LEN];
        Self::derive_keystream(&self.master_key, salt ^ (scope as u32) ^ id, &mut keystream);

        let mut cipher_buf = [0u8; MAX_MEMORY_VAL_LEN];
        for i in 0..len {
            cipher_buf[i] = bytes[i] ^ keystream[i];
        }

        let mut crc: u32 = 0xFFFF_FFFF;
        for &b in &cipher_buf[..len] {
            crc ^= b as u32;
            for _ in 0..8 {
                if (crc & 1) != 0 {
                    crc = (crc >> 1) ^ 0x82F6_3B78;
                } else {
                    crc >>= 1;
                }
            }
        }
        let auth_tag = !crc;

        let item = MemoryItem {
            item_id: id,
            scope,
            status: MemoryStatus::Active,
            owner_uid: 1,
            created_at_ms,
            expires_at_ms: if ttl_ms > 0 { created_at_ms + ttl_ms } else { 0 },
            key,
            value_bytes: cipher_buf,
            value_len: len,
            auth_tag,
            key_salt: salt,
        };

        self.items[self.count] = Some(item);
        self.count += 1;
        Ok(id)
    }

    pub fn get(&self, item_id: u32) -> Option<&MemoryItem> {
        for i in 0..self.count {
            if let Some(ref it) = self.items[i] {
                if it.item_id == item_id && it.status != MemoryStatus::Tombstoned {
                    return Some(it);
                }
            }
        }
        None
    }

    pub fn edit(&mut self, item_id: u32, new_value: &str) -> Result<(), ()> {
        for i in 0..self.count {
            if let Some(ref mut it) = self.items[i] {
                if it.item_id == item_id && it.status != MemoryStatus::Tombstoned {
                    let bytes = new_value.as_bytes();
                    let len = if bytes.len() > MAX_MEMORY_VAL_LEN {
                        MAX_MEMORY_VAL_LEN
                    } else {
                        bytes.len()
                    };

                    it.key_salt = it.key_salt.wrapping_add(1);
                    let salt = it.key_salt;
                    let scope_u32 = it.scope as u32;
                    let item_id = it.item_id;
                    let mut keystream = [0u8; MAX_MEMORY_VAL_LEN];
                    Self::derive_keystream(&self.master_key, salt ^ scope_u32 ^ item_id, &mut keystream);

                    let mut cipher_buf = [0u8; MAX_MEMORY_VAL_LEN];
                    for j in 0..len {
                        cipher_buf[j] = bytes[j] ^ keystream[j];
                    }

                    let mut crc: u32 = 0xFFFF_FFFF;
                    for &b in &cipher_buf[..len] {
                        crc ^= b as u32;
                        for _ in 0..8 {
                            if (crc & 1) != 0 {
                                crc = (crc >> 1) ^ 0x82F6_3B78;
                            } else {
                                crc >>= 1;
                            }
                        }
                    }

                    it.value_bytes = cipher_buf;
                    it.value_len = len;
                    it.auth_tag = !crc;
                    it.status = MemoryStatus::Edited;
                    return Ok(());
                }
            }
        }
        Err(())
    }

    pub fn delete_tombstone(&mut self, item_id: u32) -> Result<(), ()> {
        for i in 0..self.count {
            if let Some(ref mut it) = self.items[i] {
                if it.item_id == item_id {
                    // Cryptographic wipe of content and key salt (INV-MEM-002)
                    it.value_bytes = [0u8; MAX_MEMORY_VAL_LEN];
                    it.value_len = 0;
                    it.key_salt = 0;
                    it.auth_tag = 0;
                    it.status = MemoryStatus::Tombstoned;
                    return Ok(());
                }
            }
        }
        Err(())
    }

    pub fn sweep_expired(&mut self, current_time_ms: u64) -> usize {
        let mut purged = 0;
        for i in 0..self.count {
            if let Some(ref mut it) = self.items[i] {
                if it.status != MemoryStatus::Tombstoned
                    && it.expires_at_ms > 0
                    && current_time_ms >= it.expires_at_ms
                {
                    it.value_bytes = [0u8; MAX_MEMORY_VAL_LEN];
                    it.value_len = 0;
                    it.key_salt = 0;
                    it.auth_tag = 0;
                    it.status = MemoryStatus::Tombstoned;
                    purged += 1;
                }
            }
        }
        purged
    }

    /// Cryptographically wipes all stored items and zeroes the master key (`DEBT-04` / `INV-MEM-002`).
    pub fn cryptographic_zeroize_all(&mut self) -> usize {
        let mut wiped = 0;
        for i in 0..self.count {
            if let Some(ref mut it) = self.items[i] {
                it.value_bytes = [0u8; MAX_MEMORY_VAL_LEN];
                it.value_len = 0;
                it.key_salt = 0;
                it.auth_tag = 0;
                if it.status != MemoryStatus::Tombstoned {
                    it.status = MemoryStatus::Tombstoned;
                    wiped += 1;
                }
            }
        }
        self.master_key = [0u8; 32];
        wiped
    }

    pub fn is_master_key_zeroed(&self) -> bool {
        self.master_key.iter().all(|&b| b == 0)
    }
}
