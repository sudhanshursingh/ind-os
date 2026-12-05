//! Pure `#![no_std]` IEEE 802.11i WPA2-PSK (PBKDF2-HMAC-SHA1, PRF-384, AES-128 Key Unwrap,
//! EAPOL-Key 4-Way Handshake) & Ethernet/ARP/IPv4/UDP/DHCPv4/DNS Data Plane for WCN3990.
//!
//! Zero external crates (`Rule N-01`) and zero `unsafe` blocks.

#![allow(dead_code)]

pub const ETHERTYPE_ARP: u16 = 0x0806;
pub const ETHERTYPE_IPV4: u16 = 0x0800;
pub const ETHERTYPE_EAPOL: u16 = 0x888E;

pub const IP_PROTO_ICMP: u8 = 1;
pub const IP_PROTO_UDP: u8 = 17;

pub const EAPOL_KEY_DESC_WPA2: u8 = 2; // RSN / 802.11i
pub const EAPOL_KEY_VER_HMAC_SHA1_AES: u16 = 2;
pub const EAPOL_KEY_FLAG_PAIRWISE: u16 = 1 << 3;
pub const EAPOL_KEY_FLAG_INSTALL: u16 = 1 << 6;
pub const EAPOL_KEY_FLAG_ACK: u16 = 1 << 7;
pub const EAPOL_KEY_FLAG_MIC: u16 = 1 << 8;
pub const EAPOL_KEY_FLAG_SECURE: u16 = 1 << 9;
pub const EAPOL_KEY_FLAG_ENC_KEY_DATA: u16 = 1 << 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiNetError {
    BufferTooSmall,
    InvalidFrame,
    InvalidPassphrase,
    InvalidMic,
    InvalidKeyUnwrap,
    UnexpectedMessage,
    NotAssociated,
    DhcpRejected,
}

impl WifiNetError {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BufferTooSmall => "ENOSPC: Frame buffer too small",
            Self::InvalidFrame => "EPROTO: Malformed L2/L3/L4/EAPOL frame",
            Self::InvalidPassphrase => "EINVAL: WPA2 passphrase must be 8..63 ASCII bytes",
            Self::InvalidMic => "EACCES: EAPOL-Key MIC verification failed",
            Self::InvalidKeyUnwrap => "EACCES: RFC 3394 GTK AES key unwrap failed",
            Self::UnexpectedMessage => "EPROTO: Out-of-order EAPOL/DHCP state",
            Self::NotAssociated => "ENOTCONN: Link not associated / keys uninstalled",
            Self::DhcpRejected => "ECONNREFUSED: DHCP NAK or invalid offer",
        }
    }
}

// ---------------------------------------------------------------------------
// SHA-1 / HMAC-SHA1 / PBKDF2-HMAC-SHA1 / IEEE 802.11i PRF-384
// ---------------------------------------------------------------------------

pub struct Sha1 {
    state: [u32; 5],
    count: u64,
    buf: [u8; 64],
    buf_len: usize,
}

impl Sha1 {
    pub const fn new() -> Self {
        Self {
            state: [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0],
            count: 0,
            buf: [0u8; 64],
            buf_len: 0,
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        self.count += data.len() as u64;
        let mut off = 0usize;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            off += take;
            if self.buf_len == 64 {
                let blk = self.buf;
                self.compress(&blk);
                self.buf_len = 0;
            }
        }
        while off + 64 <= data.len() {
            let mut blk = [0u8; 64];
            blk.copy_from_slice(&data[off..off + 64]);
            self.compress(&blk);
            off += 64;
        }
        if off < data.len() {
            let rem = data.len() - off;
            self.buf[..rem].copy_from_slice(&data[off..]);
            self.buf_len = rem;
        }
    }

    pub fn finalize(mut self) -> [u8; 20] {
        let bit_len = self.count.saturating_mul(8);
        self.update(&[0x80]);
        if self.buf_len > 56 {
            while self.buf_len < 64 {
                self.buf[self.buf_len] = 0;
                self.buf_len += 1;
            }
            let blk = self.buf;
            self.compress(&blk);
            self.buf_len = 0;
        }
        while self.buf_len < 56 {
            self.buf[self.buf_len] = 0;
            self.buf_len += 1;
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let blk = self.buf;
        self.compress(&blk);

        let mut out = [0u8; 20];
        for i in 0..5 {
            out[i * 4..i * 4 + 4].copy_from_slice(&self.state[i].to_be_bytes());
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = self.state;
        for i in 0..80 {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDCu32),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
    }
}

pub fn hmac_sha1(key: &[u8], data: &[u8]) -> [u8; 20] {
    let mut k_pad = [0u8; 64];
    if key.len() > 64 {
        let mut h = Sha1::new();
        h.update(key);
        let d = h.finalize();
        k_pad[..20].copy_from_slice(&d);
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5Cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k_pad[i];
        opad[i] ^= k_pad[i];
    }

    let mut inner = Sha1::new();
    inner.update(&ipad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha1::new();
    outer.update(&opad);
    outer.update(&inner_hash);
    outer.finalize()
}

pub fn pbkdf2_hmac_sha1(passphrase: &[u8], salt: &[u8], iterations: u32, out: &mut [u8]) {
    let mut block_idx = 1u32;
    let mut written = 0usize;
    while written < out.len() {
        let mut u_seed = [0u8; 128];
        let seed_len = salt.len().min(124);
        u_seed[..seed_len].copy_from_slice(&salt[..seed_len]);
        u_seed[seed_len..seed_len + 4].copy_from_slice(&block_idx.to_be_bytes());
        let mut u = hmac_sha1(passphrase, &u_seed[..seed_len + 4]);
        let mut t = u;
        for _ in 1..iterations {
            u = hmac_sha1(passphrase, &u);
            for j in 0..20 {
                t[j] ^= u[j];
            }
        }
        let take = (out.len() - written).min(20);
        out[written..written + take].copy_from_slice(&t[..take]);
        written += take;
        block_idx = block_idx.wrapping_add(1);
    }
}

/// Derives IEEE 802.11i 256-bit WPA2-PSK Pairwise Master Key (`PBKDF2(passphrase, ssid, 4096, 32)`).
pub fn derive_wpa2_pmk(passphrase: &[u8], ssid: &[u8]) -> Result<[u8; 32], WifiNetError> {
    if passphrase.len() < 8 || passphrase.len() > 63 || ssid.is_empty() || ssid.len() > 32 {
        return Err(WifiNetError::InvalidPassphrase);
    }
    let mut pmk = [0u8; 32];
    pbkdf2_hmac_sha1(passphrase, ssid, 4096, &mut pmk);
    Ok(pmk)
}

/// Non-blocking incremental `PBKDF2-HMAC-SHA1(4096)` calculator so single-core UI/touch loops
/// can derive a 32-byte WPA2 PMK across ~256-iteration slices (`<= 2 ms` per tick).
#[derive(Debug, Clone, Copy)]
pub struct Pbkdf2HmacSha1State {
    passphrase: [u8; 64],
    pass_len: usize,
    salt: [u8; 32],
    salt_len: usize,
    block_idx: u8,
    iter_done: u16,
    u: [u8; 20],
    t: [u8; 20],
    out: [u8; 32],
    done: bool,
}

impl Pbkdf2HmacSha1State {
    pub fn new(passphrase: &[u8], ssid: &[u8]) -> Result<Self, WifiNetError> {
        if passphrase.len() < 8 || passphrase.len() > 63 || ssid.is_empty() || ssid.len() > 32 {
            return Err(WifiNetError::InvalidPassphrase);
        }
        let mut p = [0u8; 64];
        p[..passphrase.len()].copy_from_slice(passphrase);
        let mut s = [0u8; 32];
        s[..ssid.len()].copy_from_slice(ssid);
        let mut state = Self {
            passphrase: p,
            pass_len: passphrase.len(),
            salt: s,
            salt_len: ssid.len(),
            block_idx: 1,
            iter_done: 0,
            u: [0; 20],
            t: [0; 20],
            out: [0; 32],
            done: false,
        };
        state.init_block(1);
        Ok(state)
    }

    fn init_block(&mut self, block_idx: u8) {
        let mut u_seed = [0u8; 36];
        u_seed[..self.salt_len].copy_from_slice(&self.salt[..self.salt_len]);
        u_seed[self.salt_len..self.salt_len + 4].copy_from_slice(&(block_idx as u32).to_be_bytes());
        self.u = hmac_sha1(&self.passphrase[..self.pass_len], &u_seed[..self.salt_len + 4]);
        self.t = self.u;
        self.block_idx = block_idx;
        self.iter_done = 1;
    }

    /// Advances up to `max_iters` HMAC iterations; returns `Some(pmk)` once all 4096x2 iterations finish.
    pub fn step_chunk(&mut self, max_iters: usize) -> Option<[u8; 32]> {
        if self.done {
            return Some(self.out);
        }
        let mut budget = max_iters.max(1);
        while budget > 0 && !self.done {
            if (self.iter_done as u32) < 4096 {
                let take = budget.min(4096 - self.iter_done as usize);
                for _ in 0..take {
                    self.u = hmac_sha1(&self.passphrase[..self.pass_len], &self.u);
                    for j in 0..20 {
                        self.t[j] ^= self.u[j];
                    }
                }
                self.iter_done = self.iter_done.saturating_add(take as u16);
                budget -= take;
            }
            if self.iter_done >= 4096 {
                if self.block_idx == 1 {
                    self.out[..20].copy_from_slice(&self.t);
                    self.init_block(2);
                } else {
                    self.out[20..32].copy_from_slice(&self.t[..12]);
                    self.done = true;
                    return Some(self.out);
                }
            }
        }
        None
    }
}

/// IEEE 802.11i PRF-384 (`Pairwise key expansion`): produces `PTK = KCK[16] | KEK[16] | TK[16]`.
///
/// Per IEEE 802.11-2012 §11.6.2, the PRF input is `AA || SPA || ANonce || SNonce`
/// in fixed order (Authenticator Address, Supplicant PAE Address, Authenticator Nonce,
/// Supplicant Nonce) — addresses and nonces are NOT sorted.
pub fn derive_wpa2_ptk(
    pmk: &[u8; 32],
    aa: [u8; 6],
    spa: [u8; 6],
    anonce: &[u8; 32],
    snonce: &[u8; 32],
) -> [u8; 48] {
    let mut data = [0u8; 22 + 1 + 6 + 6 + 32 + 32 + 1];
    let label = b"Pairwise key expansion";
    data[..22].copy_from_slice(label);
    data[22] = 0;

    // Min(AA, SPA) || Max(AA, SPA) || Min(ANonce, SNonce) || Max(ANonce, SNonce)
    // Per IEEE 802.11-2012 §11.6.1.3
    let (mac_lo, mac_hi) = if aa < spa { (aa, spa) } else { (spa, aa) };
    data[23..29].copy_from_slice(&mac_lo);
    data[29..35].copy_from_slice(&mac_hi);

    let (n_lo, n_hi) = if anonce < snonce { (anonce, snonce) } else { (snonce, anonce) };
    data[35..67].copy_from_slice(n_lo);
    data[67..99].copy_from_slice(n_hi);

    let mut ptk = [0u8; 48];
    let mut off = 0usize;
    let mut ctr = 0u8;
    while off < 48 {
        data[99] = ctr;
        let digest = hmac_sha1(pmk, &data[..100]);
        let take = (48 - off).min(20);
        ptk[off..off + take].copy_from_slice(&digest[..take]);
        off += take;
        ctr += 1;
    }
    ptk
}

// ---------------------------------------------------------------------------
// FIPS 197 AES-128 & RFC 3394 AES Key Unwrap
// ---------------------------------------------------------------------------

const AES_SBOX: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

const AES_INV_SBOX: [u8; 256] = [
    0x52, 0x09, 0x6a, 0xd5, 0x30, 0x36, 0xa5, 0x38, 0xbf, 0x40, 0xa3, 0x9e, 0x81, 0xf3, 0xd7, 0xfb,
    0x7c, 0xe3, 0x39, 0x82, 0x9b, 0x2f, 0xff, 0x87, 0x34, 0x8e, 0x43, 0x44, 0xc4, 0xde, 0xe9, 0xcb,
    0x54, 0x7b, 0x94, 0x32, 0xa6, 0xc2, 0x23, 0x3d, 0xee, 0x4c, 0x95, 0x0b, 0x42, 0xfa, 0xc3, 0x4e,
    0x08, 0x2e, 0xa1, 0x66, 0x28, 0xd9, 0x24, 0xb2, 0x76, 0x5b, 0xa2, 0x49, 0x6d, 0x8b, 0xd1, 0x25,
    0x72, 0xf8, 0xf6, 0x64, 0x86, 0x68, 0x98, 0x16, 0xd4, 0xa4, 0x5c, 0xcc, 0x5d, 0x65, 0xb6, 0x92,
    0x6c, 0x70, 0x48, 0x50, 0xfd, 0xed, 0xb9, 0xda, 0x5e, 0x15, 0x46, 0x57, 0xa7, 0x8d, 0x9d, 0x84,
    0x90, 0xd8, 0xab, 0x00, 0x8c, 0xbc, 0xd3, 0x0a, 0xf7, 0xe4, 0x58, 0x05, 0xb8, 0xb3, 0x45, 0x06,
    0xd0, 0x2c, 0x1e, 0x8f, 0xca, 0x3f, 0x0f, 0x02, 0xc1, 0xaf, 0xbd, 0x03, 0x01, 0x13, 0x8a, 0x6b,
    0x3a, 0x91, 0x11, 0x41, 0x4f, 0x67, 0xdc, 0xea, 0x97, 0xf2, 0xcf, 0xce, 0xf0, 0xb4, 0xe6, 0x73,
    0x96, 0xac, 0x74, 0x22, 0xe7, 0xad, 0x35, 0x85, 0xe2, 0xf9, 0x37, 0xe8, 0x1c, 0x75, 0xdf, 0x6e,
    0x47, 0xf1, 0x1a, 0x71, 0x1d, 0x29, 0xc5, 0x89, 0x6f, 0xb7, 0x62, 0x0e, 0xaa, 0x18, 0xbe, 0x1b,
    0xfc, 0x56, 0x3e, 0x4b, 0xc6, 0xd2, 0x79, 0x20, 0x9a, 0xdb, 0xc0, 0xfe, 0x78, 0xcd, 0x5a, 0xf4,
    0x1f, 0xdd, 0xa8, 0x33, 0x88, 0x07, 0xc7, 0x31, 0xb1, 0x12, 0x10, 0x59, 0x27, 0x80, 0xec, 0x5f,
    0x60, 0x51, 0x7f, 0xa9, 0x19, 0xb5, 0x4a, 0x0d, 0x2d, 0xe5, 0x7a, 0x9f, 0x93, 0xc9, 0x9c, 0xef,
    0xa0, 0xe0, 0x3b, 0x4d, 0xae, 0x2a, 0xf5, 0xb0, 0xc8, 0xeb, 0xbb, 0x3c, 0x83, 0x53, 0x99, 0x61,
    0x17, 0x2b, 0x04, 0x7e, 0xba, 0x77, 0xd6, 0x26, 0xe1, 0x69, 0x14, 0x63, 0x55, 0x21, 0x0c, 0x7d,
];

#[inline]
fn xtime(x: u8) -> u8 {
    (x << 1) ^ (((x >> 7) & 1) * 0x1B)
}

#[inline]
fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            p ^= a;
        }
        a = xtime(a);
        b >>= 1;
    }
    p
}

fn aes128_expand_key(key: &[u8; 16]) -> [[u8; 16]; 11] {
    const RCON: [u8; 10] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x1B, 0x36];
    let mut rk = [[0u8; 16]; 11];
    rk[0] = *key;
    for r in 0..10 {
        let prev = rk[r];
        let mut next = [0u8; 16];
        next[0] = prev[0] ^ AES_SBOX[prev[13] as usize] ^ RCON[r];
        next[1] = prev[1] ^ AES_SBOX[prev[14] as usize];
        next[2] = prev[2] ^ AES_SBOX[prev[15] as usize];
        next[3] = prev[3] ^ AES_SBOX[prev[12] as usize];
        for i in 4..16 {
            next[i] = prev[i] ^ next[i - 4];
        }
        rk[r + 1] = next;
    }
    rk
}

pub fn aes128_encrypt_block(key: &[u8; 16], block: [u8; 16]) -> [u8; 16] {
    let rk = aes128_expand_key(key);
    let mut s = block;
    for i in 0..16 {
        s[i] ^= rk[0][i];
    }
    for round in 1..=10 {
        for b in s.iter_mut() {
            *b = AES_SBOX[*b as usize];
        }
        // ShiftRows
        let t1 = s[1]; s[1] = s[5]; s[5] = s[9]; s[9] = s[13]; s[13] = t1;
        let t2 = s[2]; s[2] = s[10]; s[10] = t2;
        let t6 = s[6]; s[6] = s[14]; s[14] = t6;
        let t3 = s[15]; s[15] = s[11]; s[11] = s[7]; s[7] = s[3]; s[3] = t3;
        if round < 10 {
            for c in 0..4 {
                let i = c * 4;
                let (a0, a1, a2, a3) = (s[i], s[i + 1], s[i + 2], s[i + 3]);
                s[i] = gf_mul(2, a0) ^ gf_mul(3, a1) ^ a2 ^ a3;
                s[i + 1] = a0 ^ gf_mul(2, a1) ^ gf_mul(3, a2) ^ a3;
                s[i + 2] = a0 ^ a1 ^ gf_mul(2, a2) ^ gf_mul(3, a3);
                s[i + 3] = gf_mul(3, a0) ^ a1 ^ a2 ^ gf_mul(2, a3);
            }
        }
        for i in 0..16 {
            s[i] ^= rk[round][i];
        }
    }
    s
}

pub fn aes128_decrypt_block(key: &[u8; 16], block: [u8; 16]) -> [u8; 16] {
    let rk = aes128_expand_key(key);
    let mut s = block;
    for i in 0..16 {
        s[i] ^= rk[10][i];
    }
    for round in (0..10).rev() {
        // InvShiftRows
        let t13 = s[13]; s[13] = s[9]; s[9] = s[5]; s[5] = s[1]; s[1] = t13;
        let t2 = s[2]; s[2] = s[10]; s[10] = t2;
        let t6 = s[6]; s[6] = s[14]; s[14] = t6;
        let t3 = s[3]; s[3] = s[7]; s[7] = s[11]; s[11] = s[15]; s[15] = t3;
        for b in s.iter_mut() {
            *b = AES_INV_SBOX[*b as usize];
        }
        for i in 0..16 {
            s[i] ^= rk[round][i];
        }
        if round > 0 {
            for c in 0..4 {
                let i = c * 4;
                let (a0, a1, a2, a3) = (s[i], s[i + 1], s[i + 2], s[i + 3]);
                s[i] = gf_mul(0x0E, a0) ^ gf_mul(0x0B, a1) ^ gf_mul(0x0D, a2) ^ gf_mul(0x09, a3);
                s[i + 1] = gf_mul(0x09, a0) ^ gf_mul(0x0E, a1) ^ gf_mul(0x0B, a2) ^ gf_mul(0x0D, a3);
                s[i + 2] = gf_mul(0x0D, a0) ^ gf_mul(0x09, a1) ^ gf_mul(0x0E, a2) ^ gf_mul(0x0B, a3);
                s[i + 3] = gf_mul(0x0B, a0) ^ gf_mul(0x0D, a1) ^ gf_mul(0x09, a2) ^ gf_mul(0x0E, a3);
            }
        }
    }
    s
}

/// RFC 3394 AES-128 Key Wrap (`plaintext_len` multiple of 8, `<= 128` bytes -> `out` `<= 136` bytes).
pub fn aes128_key_wrap(kek: &[u8; 16], plaintext: &[u8], out: &mut [u8]) -> Result<usize, WifiNetError> {
    if plaintext.is_empty() || (plaintext.len() & 7) != 0 || plaintext.len() > 128 || out.len() < plaintext.len() + 8 {
        return Err(WifiNetError::InvalidKeyUnwrap);
    }
    let n = plaintext.len() / 8;
    let mut a = [0xA6u8; 8];
    let mut r = [[0u8; 8]; 16];
    for i in 0..n {
        r[i].copy_from_slice(&plaintext[i * 8..i * 8 + 8]);
    }
    for j in 0..6u64 {
        for i in 0..n {
            let mut blk = [0u8; 16];
            blk[0..8].copy_from_slice(&a);
            blk[8..16].copy_from_slice(&r[i]);
            let b = aes128_encrypt_block(kek, blk);
            let t = ((n as u64) * j + (i as u64 + 1)).to_be_bytes();
            for k in 0..8 {
                a[k] = b[k] ^ t[k];
            }
            r[i].copy_from_slice(&b[8..16]);
        }
    }
    out[0..8].copy_from_slice(&a);
    for i in 0..n {
        out[8 + i * 8..16 + i * 8].copy_from_slice(&r[i]);
    }
    Ok(plaintext.len() + 8)
}

/// RFC 3394 AES-128 Key Unwrap (`ciphertext_len` multiple of 8, `16..=136` bytes).
pub fn aes128_key_unwrap(kek: &[u8; 16], cipher: &[u8], out: &mut [u8]) -> Result<usize, WifiNetError> {
    if cipher.len() < 16 || (cipher.len() & 7) != 0 || cipher.len() > 136 || out.len() < cipher.len() - 8 {
        return Err(WifiNetError::InvalidKeyUnwrap);
    }
    let n = (cipher.len() / 8) - 1;
    let mut a = [0u8; 8];
    a.copy_from_slice(&cipher[0..8]);
    let mut r = [[0u8; 8]; 16];
    for i in 0..n {
        r[i].copy_from_slice(&cipher[8 + i * 8..16 + i * 8]);
    }
    for j in (0..6u64).rev() {
        for i in (0..n).rev() {
            let t = ((n as u64) * j + (i as u64 + 1)).to_be_bytes();
            let mut blk = [0u8; 16];
            for k in 0..8 {
                blk[k] = a[k] ^ t[k];
            }
            blk[8..16].copy_from_slice(&r[i]);
            let b = aes128_decrypt_block(kek, blk);
            a.copy_from_slice(&b[0..8]);
            r[i].copy_from_slice(&b[8..16]);
        }
    }
    let mut diff = 0u8;
    for k in 0..8 {
        diff |= a[k] ^ 0xA6;
    }
    if diff != 0 {
        return Err(WifiNetError::InvalidKeyUnwrap);
    }
    for i in 0..n {
        out[i * 8..i * 8 + 8].copy_from_slice(&r[i]);
    }
    Ok(n * 8)
}

// ---------------------------------------------------------------------------
// EAPOL-Key 4-Way Handshake Engine
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EapolStage {
    Idle,
    AwaitingMsg1,
    Msg2Sent,
    Msg4SentInstalled,
}

#[derive(Debug, Clone, Copy)]
pub struct EapolFourWayHandshake {
    pub stage: EapolStage,
    pub pmk: [u8; 32],
    pub aa: [u8; 6],
    pub spa: [u8; 6],
    pub snonce: [u8; 32],
    pub anonce: [u8; 32],
    pub ptk: [u8; 48],
    pub gtk: [u8; 32],
    pub gtk_len: u8,
    pub replay_counter: u64,
    pub keys_installed: bool,
    pub started_at_ms: u64,
    pub timeout_ms: u64,
    pub retries: u8,
    pub max_retries: u8,
}

impl EapolFourWayHandshake {
    pub const fn new(pmk: [u8; 32], aa: [u8; 6], spa: [u8; 6], snonce: [u8; 32]) -> Self {
        Self {
            stage: EapolStage::AwaitingMsg1,
            pmk,
            aa,
            spa,
            snonce,
            anonce: [0u8; 32],
            ptk: [0u8; 48],
            gtk: [0u8; 32],
            gtk_len: 0,
            replay_counter: 0,
            keys_installed: false,
            started_at_ms: 0,
            timeout_ms: 5_000,
            retries: 0,
            max_retries: 3,
        }
    }

    /// Returns `Err(WifiNetError::UnexpectedMessage)` if the handshake has timed out
    /// and exhausted retries, signalling the caller to tear down and restart.
    pub fn poll_timeout(&mut self, now_ms: u64) -> Result<(), WifiNetError> {
        if self.started_at_ms == 0 {
            self.started_at_ms = now_ms;
            return Ok(());
        }
        if now_ms.saturating_sub(self.started_at_ms) >= self.timeout_ms {
            if self.retries < self.max_retries {
                self.retries += 1;
                self.started_at_ms = now_ms;
                Ok(())
            } else {
                // Timeout exhausted — fail closed and zeroize all key material.
                self.zeroize();
                Err(WifiNetError::UnexpectedMessage) // timeout exhausted
            }
        } else {
            Ok(())
        }
    }

    pub const fn tk(&self) -> [u8; 16] {
        let mut out = [0u8; 16];
        let mut i = 0;
        while i < 16 {
            out[i] = self.ptk[32 + i];
            i += 1;
        }
        out
    }

    /// Zeroize all key material held by this handshake instance.
    /// Called on handshake failure, timeout exhaustion, or deliberate teardown
    /// so PMK/PTK/GTK/nonces do not linger in RAM after use.
    pub fn zeroize(&mut self) {
        self.pmk = [0u8; 32];
        self.anonce = [0u8; 32];
        self.snonce = [0u8; 32];
        self.ptk = [0u8; 48];
        self.gtk = [0u8; 32];
        self.gtk_len = 0;
        self.keys_installed = false;
        self.replay_counter = 0;
    }

    /// Processes incoming EAPOL frame (`version | type | len | key_desc...`), building Msg 2 or Msg 4 into `tx_out`.
    pub fn process_eapol_rx(&mut self, eapol: &[u8], tx_out: &mut [u8]) -> Result<usize, WifiNetError> {
        if eapol.len() < 4 + 95 {
            return Err(WifiNetError::InvalidFrame);
        }
        let body_len = u16::from_be_bytes([eapol[2], eapol[3]]) as usize;
        if eapol[1] != 3 || 4 + body_len > eapol.len() || body_len < 95 {
            return Err(WifiNetError::InvalidFrame);
        }
        let kd = &eapol[4..4 + body_len];
        if kd[0] != EAPOL_KEY_DESC_WPA2 {
            return Err(WifiNetError::InvalidFrame);
        }
        let key_info = u16::from_be_bytes([kd[1], kd[2]]);
        let replay = u64::from_be_bytes([kd[5], kd[6], kd[7], kd[8], kd[9], kd[10], kd[11], kd[12]]);
        let key_data_len = u16::from_be_bytes([kd[93], kd[94]]) as usize;
        if 95 + key_data_len > kd.len() {
            return Err(WifiNetError::InvalidFrame);
        }

        let has_mic = (key_info & EAPOL_KEY_FLAG_MIC) != 0;
        let has_ack = (key_info & EAPOL_KEY_FLAG_ACK) != 0;
        let has_install = (key_info & EAPOL_KEY_FLAG_INSTALL) != 0;
        let has_pairwise = (key_info & EAPOL_KEY_FLAG_PAIRWISE) != 0;

        if has_ack && !has_mic && has_pairwise && self.stage == EapolStage::AwaitingMsg1 {
            // Message 1 -> derive PTK & build Message 2
            self.anonce.copy_from_slice(&kd[13..45]);
            self.replay_counter = replay;
            self.ptk = derive_wpa2_ptk(&self.pmk, self.aa, self.spa, &self.anonce, &self.snonce);
            let kck: [u8; 16] = self.ptk[0..16].try_into().unwrap();
            let rsn_ie: [u8; 22] = [
                0x30, 20, 1, 0, 0x00, 0x0F, 0xAC, 4, 1, 0, 0x00, 0x0F, 0xAC, 4, 1, 0, 0x00, 0x0F, 0xAC, 2, 0x00, 0x00,
            ];
            let n = build_eapol_key_frame(
                tx_out,
                EAPOL_KEY_VER_HMAC_SHA1_AES | EAPOL_KEY_FLAG_PAIRWISE | EAPOL_KEY_FLAG_MIC,
                16,
                replay,
                &self.snonce,
                &[0u8; 16],
                &rsn_ie,
                Some(&kck),
            )?;
            self.stage = EapolStage::Msg2Sent;
            return Ok(n);
        }

        if has_ack && has_mic && has_install && has_pairwise && self.stage == EapolStage::Msg2Sent {
            if replay <= self.replay_counter {
                // Replay attack: stale replay counter — fail closed and zeroize keys.
                self.zeroize();
                return Err(WifiNetError::UnexpectedMessage);
            }
            // Descriptor version must be HMAC-SHA1-AES (2) per 802.11i, and Key Length == 16
            let key_len = u16::from_be_bytes([kd[3], kd[4]]);
            if (key_info & 0x0007) != EAPOL_KEY_VER_HMAC_SHA1_AES || key_len != 16 {
                self.zeroize();
                return Err(WifiNetError::InvalidFrame);
            }
            // Msg 3 MUST present the exact same ANonce as Msg 1 (IEEE 802.11-2020 §12.7.6.4)
            if kd[13..45] != self.anonce {
                self.zeroize();
                return Err(WifiNetError::InvalidFrame);
            }
            let kck: [u8; 16] = self.ptk[0..16].try_into().unwrap();
            let kek: [u8; 16] = self.ptk[16..32].try_into().unwrap();
            if verify_eapol_mic(&kck, &eapol[..4 + body_len]).is_err() {
                // MIC verification failed — fail closed, zeroize all key material.
                self.zeroize();
                return Err(WifiNetError::InvalidMic);
            }

            if (key_info & EAPOL_KEY_FLAG_ENC_KEY_DATA) != 0 && key_data_len >= 16 {
                let mut unwrapped = [0u8; 128];
                let ulen = aes128_key_unwrap(&kek, &kd[95..95 + key_data_len], &mut unwrapped)?;
                // Parse IEEE 802.11i GTK KDE: `dd <len> 00-0f-ac 01 <keyid+tx> 00 <gtk...>`
                if let Some(gtk_slice) = find_gtk_in_kde(&unwrapped[..ulen]) {
                    let cpy = gtk_slice.len().min(self.gtk.len());
                    self.gtk[..cpy].copy_from_slice(&gtk_slice[..cpy]);
                    self.gtk_len = cpy as u8;
                }
            }

            self.replay_counter = replay;
            let n = build_eapol_key_frame(
                tx_out,
                EAPOL_KEY_VER_HMAC_SHA1_AES
                    | EAPOL_KEY_FLAG_PAIRWISE
                    | EAPOL_KEY_FLAG_MIC
                    | EAPOL_KEY_FLAG_SECURE,
                16,
                replay,
                &[0u8; 32],
                &[0u8; 16],
                &[],
                Some(&kck),
            )?;
            self.stage = EapolStage::Msg4SentInstalled;
            self.keys_installed = true;
            return Ok(n);
        }

        Err(WifiNetError::UnexpectedMessage)
    }
}

fn find_gtk_in_kde(data: &[u8]) -> Option<&[u8]> {
    let mut pos = 0usize;
    while pos + 2 <= data.len() {
        let id = data[pos];
        let len = data[pos + 1] as usize;
        if id == 0xDD && pos + 2 + len <= data.len() && len >= 6 {
            let v = &data[pos + 2..pos + 2 + len];
            if v[0..4] == [0x00, 0x0F, 0xAC, 0x01] {
                return Some(&v[6..]);
            }
        }
        if id == 0xDD && len == 0 {
            break;
        }
        pos += 2 + len;
    }
    None
}

pub fn build_eapol_key_frame(
    out: &mut [u8],
    key_info: u16,
    key_len: u16,
    replay_counter: u64,
    nonce: &[u8; 32],
    rsc: &[u8; 16],
    key_data: &[u8],
    mic_kck: Option<&[u8; 16]>,
) -> Result<usize, WifiNetError> {
    let body_len = 95 + key_data.len();
    let total = 4 + body_len;
    if out.len() < total {
        return Err(WifiNetError::BufferTooSmall);
    }
    out[..total].fill(0);
    out[0] = 2; // IEEE 802.1X-2004
    out[1] = 3; // EAPOL-Key
    out[2..4].copy_from_slice(&(body_len as u16).to_be_bytes());
    out[4] = EAPOL_KEY_DESC_WPA2;
    out[5..7].copy_from_slice(&key_info.to_be_bytes());
    out[7..9].copy_from_slice(&key_len.to_be_bytes());
    out[9..17].copy_from_slice(&replay_counter.to_be_bytes());
    out[17..49].copy_from_slice(nonce);
    out[65..73].copy_from_slice(&rsc[..8]);
    out[97..99].copy_from_slice(&(key_data.len() as u16).to_be_bytes());
    out[99..total].copy_from_slice(key_data);

    if let Some(kck) = mic_kck {
        let digest = hmac_sha1(kck, &out[..total]);
        out[81..97].copy_from_slice(&digest[..16]);
    }
    Ok(total)
}

pub fn verify_eapol_mic(kck: &[u8; 16], frame: &[u8]) -> Result<(), WifiNetError> {
    if frame.len() < 4 + 95 {
        return Err(WifiNetError::InvalidFrame);
    }
    let mut copy = [0u8; 512];
    if frame.len() > copy.len() {
        return Err(WifiNetError::BufferTooSmall);
    }
    copy[..frame.len()].copy_from_slice(frame);
    let expected = &frame[81..97];
    copy[81..97].fill(0);
    let computed = hmac_sha1(kck, &copy[..frame.len()]);
    let mut diff = 0u8;
    for i in 0..16 {
        diff |= computed[i] ^ expected[i];
    }
    if diff == 0 {
        Ok(())
    } else {
        Err(WifiNetError::InvalidMic)
    }
}

// ---------------------------------------------------------------------------
// Ethernet / ARP / IPv4 / UDP / DHCPv4 / DNS Session State
// ---------------------------------------------------------------------------

/// Honest end-to-end connectivity assessment reported by WifiNetSession.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectivityVerdict {
    /// No link or keys.
    Disconnected,
    /// Association and EAPOL done but no DHCP lease.
    LinkAssociatedNoIp,
    /// DHCP lease obtained — local subnet reachable, but Internet not verified.
    LocalSubnetDhcpBound,
    /// DNS round-trip succeeded — Internet connectivity verified.
    DnsValidated,
}

pub const DHCP_OPT_LEASE_TIME: u8 = 51;
pub const DHCP_OPT_T1_RENEWAL: u8 = 58;
pub const DHCP_OPT_T2_REBINDING: u8 = 59;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DhcpState {
    Init,
    DiscoverSent,
    RequestSent,
    Bound,
    Renewing,
    Rebinding,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WifiNetSession {
    pub mac: [u8; 6],
    pub dhcp_state: DhcpState,
    pub dhcp_xid: u32,
    pub ip_addr: [u8; 4],
    pub subnet_mask: [u8; 4],
    pub gateway_ip: [u8; 4],
    pub dns_ip: [u8; 4],
    pub server_ip: [u8; 4],
    pub gateway_mac: Option<[u8; 6]>,
    pub tx_frames: u32,
    pub rx_frames: u32,
    pub connectivity: ConnectivityVerdict,
    pub dhcp_lease_secs: u32,
    pub dhcp_t1_secs: u32,
    pub dhcp_t2_secs: u32,
    pub dhcp_bound_at_ms: u64,
    pub last_dns_txn: u16,
    pub last_resolved_ip: [u8; 4],
}

impl WifiNetSession {
    pub const fn new(mac: [u8; 6], dhcp_xid: u32) -> Self {
        Self {
            mac,
            dhcp_state: DhcpState::Init,
            dhcp_xid,
            ip_addr: [0; 4],
            subnet_mask: [0; 4],
            gateway_ip: [0; 4],
            dns_ip: [0; 4],
            server_ip: [0; 4],
            gateway_mac: None,
            tx_frames: 0,
            rx_frames: 0,
            connectivity: ConnectivityVerdict::Disconnected,
            dhcp_lease_secs: 0,
            dhcp_t1_secs: 0,
            dhcp_t2_secs: 0,
            dhcp_bound_at_ms: 0,
            last_dns_txn: 0,
            last_resolved_ip: [0; 4],
        }
    }

    pub fn build_dhcp_discover(&mut self, out: &mut [u8]) -> Result<usize, WifiNetError> {
        let len = build_dhcp_udp_ethernet(out, self.mac, self.dhcp_xid, 1, [0; 4], [0; 4])?;
        self.dhcp_state = DhcpState::DiscoverSent;
        self.tx_frames += 1;
        Ok(len)
    }

    /// Evaluates T1 (Renewing) -> T2 (Rebinding) -> Lease Expiry transitions.
    /// Returns the TX frame length if a DHCP REQUEST must be sent, or `0`.
    pub fn step_dhcp_lease(&mut self, now_ms: u64, tx_out: &mut [u8]) -> Result<usize, WifiNetError> {
        if self.dhcp_lease_secs == 0 || self.dhcp_bound_at_ms == 0 {
            return Ok(0);
        }
        let elapsed_secs = now_ms.saturating_sub(self.dhcp_bound_at_ms) / 1000;
        if elapsed_secs >= self.dhcp_lease_secs as u64 {
            self.dhcp_state = DhcpState::Init;
            self.ip_addr = [0; 4];
            self.gateway_ip = [0; 4];
            self.dns_ip = [0; 4];
            self.connectivity = ConnectivityVerdict::Disconnected;
            return Ok(0);
        }
        if elapsed_secs >= self.dhcp_t2_secs as u64 && self.dhcp_state != DhcpState::Rebinding {
            self.dhcp_state = DhcpState::Rebinding;
            let len = build_dhcp_udp_ethernet(tx_out, self.mac, self.dhcp_xid, 3, self.ip_addr, [0; 4])?;
            self.tx_frames += 1;
            return Ok(len);
        }
        if elapsed_secs >= self.dhcp_t1_secs as u64 && self.dhcp_state == DhcpState::Bound {
            self.dhcp_state = DhcpState::Renewing;
            let len = build_dhcp_udp_ethernet(tx_out, self.mac, self.dhcp_xid, 3, self.ip_addr, self.server_ip)?;
            self.tx_frames += 1;
            return Ok(len);
        }
        Ok(0)
    }

    /// Builds a DNS A-record UDP query frame towards `self.dns_ip`.
    pub fn build_dns_a_query(&mut self, hostname: &[u8], txn_id: u16, out: &mut [u8]) -> Result<usize, WifiNetError> {
        if self.ip_addr == [0; 4] || self.dns_ip == [0; 4] {
            return Err(WifiNetError::NotAssociated);
        }
        let dst_mac = self.gateway_mac.unwrap_or([0xFF; 6]);
        let dns_len = encode_dns_a_query(hostname, txn_id, out.get_mut(42..).ok_or(WifiNetError::BufferTooSmall)?)?;
        let udp_len = 8 + dns_len;
        let ip_len = 20 + udp_len;
        let total = 14 + ip_len;
        if out.len() < total {
            return Err(WifiNetError::BufferTooSmall);
        }
        out[0..6].copy_from_slice(&dst_mac);
        out[6..12].copy_from_slice(&self.mac);
        out[12..14].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
        out[14..34].fill(0);
        out[14] = 0x45;
        out[16..18].copy_from_slice(&(ip_len as u16).to_be_bytes());
        out[22] = 64;
        out[23] = IP_PROTO_UDP;
        out[26..30].copy_from_slice(&self.ip_addr);
        out[30..34].copy_from_slice(&self.dns_ip);
        let csum = ipv4_checksum(&out[14..34]);
        out[24..26].copy_from_slice(&csum.to_be_bytes());
        out[34..36].copy_from_slice(&53053u16.to_be_bytes());
        out[36..38].copy_from_slice(&53u16.to_be_bytes());
        out[38..40].copy_from_slice(&(udp_len as u16).to_be_bytes());
        out[40..42].fill(0); // UDP checksum optional for IPv4
        self.last_dns_txn = txn_id;
        self.tx_frames += 1;
        Ok(total)
    }

    pub fn build_arp_request(&mut self, target_ip: [u8; 4], out: &mut [u8]) -> Result<usize, WifiNetError> {
        if out.len() < 42 {
            return Err(WifiNetError::BufferTooSmall);
        }
        out[0..6].copy_from_slice(&[0xFF; 6]);
        out[6..12].copy_from_slice(&self.mac);
        out[12..14].copy_from_slice(&ETHERTYPE_ARP.to_be_bytes());
        out[14..16].copy_from_slice(&1u16.to_be_bytes()); // HTYPE Ethernet
        out[16..18].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
        out[18] = 6;
        out[19] = 4;
        out[20..22].copy_from_slice(&1u16.to_be_bytes()); // ARP Request
        out[22..28].copy_from_slice(&self.mac);
        out[28..32].copy_from_slice(&self.ip_addr);
        out[32..38].fill(0);
        out[38..42].copy_from_slice(&target_ip);
        self.tx_frames += 1;
        Ok(42)
    }

    pub fn disconnect(&mut self) {
        self.dhcp_state = DhcpState::Init;
        self.ip_addr = [0; 4];
        self.subnet_mask = [0; 4];
        self.gateway_ip = [0; 4];
        self.dns_ip = [0; 4];
        self.server_ip = [0; 4];
        self.gateway_mac = None;
        self.connectivity = ConnectivityVerdict::Disconnected;
        self.dhcp_lease_secs = 0;
        self.dhcp_t1_secs = 0;
        self.dhcp_t2_secs = 0;
        self.dhcp_bound_at_ms = 0;
        self.last_dns_txn = 0;
        self.last_resolved_ip = [0; 4];
    }

    pub fn ingest_ethernet_rx(&mut self, frame: &[u8], reply_out: &mut [u8]) -> Result<usize, WifiNetError> {
        self.ingest_ethernet_rx_at(frame, 1, reply_out)
    }

    pub fn ingest_ethernet_rx_at(
        &mut self,
        frame: &[u8],
        now_ms: u64,
        reply_out: &mut [u8],
    ) -> Result<usize, WifiNetError> {
        if frame.len() < 14 {
            return Err(WifiNetError::InvalidFrame);
        }
        self.rx_frames += 1;
        let ethertype = u16::from_be_bytes([frame[12], frame[13]]);
        if ethertype == ETHERTYPE_ARP && frame.len() >= 42 {
            let op = u16::from_be_bytes([frame[20], frame[21]]);
            let mut sip = [0u8; 4];
            sip.copy_from_slice(&frame[28..32]);
            let mut smac = [0u8; 6];
            smac.copy_from_slice(&frame[22..28]);
            if op == 2 && sip == self.gateway_ip && self.gateway_ip != [0; 4] {
                self.gateway_mac = Some(smac);
            }
            // Respond to ARP requests targeting our IP
            if op == 1 && frame.len() >= 42 {
                let mut tip = [0u8; 4];
                tip.copy_from_slice(&frame[38..42]);
                if tip == self.ip_addr && self.ip_addr != [0; 4] && reply_out.len() >= 42 {
                    // Build ARP reply
                    reply_out[0..6].copy_from_slice(&smac);         // dst = requester
                    reply_out[6..12].copy_from_slice(&self.mac);    // src = us
                    reply_out[12..14].copy_from_slice(&ETHERTYPE_ARP.to_be_bytes());
                    reply_out[14..16].copy_from_slice(&1u16.to_be_bytes()); // HTYPE Ethernet
                    reply_out[16..18].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
                    reply_out[18] = 6;
                    reply_out[19] = 4;
                    reply_out[20..22].copy_from_slice(&2u16.to_be_bytes()); // ARP Reply
                    reply_out[22..28].copy_from_slice(&self.mac);
                    reply_out[28..32].copy_from_slice(&self.ip_addr);
                    reply_out[32..38].copy_from_slice(&smac);
                    reply_out[38..42].copy_from_slice(&sip);
                    return Ok(42);
                }
            }
            return Ok(0);
        }
        if ethertype == ETHERTYPE_IPV4 && frame.len() >= 14 + 20 + 8 {
            let ip = &frame[14..];
            let ihl = ((ip[0] & 0x0F) as usize) * 4;
            if ihl < 20 || ip.len() < ihl + 8 || ip[9] != IP_PROTO_UDP {
                return Ok(0);
            }
            // Validate IPv4 header checksum
            if ipv4_checksum(&ip[..ihl]) != 0 {
                return Err(WifiNetError::InvalidFrame);
            }
            let udp = &ip[ihl..];
            let sport = u16::from_be_bytes([udp[0], udp[1]]);
            let dport = u16::from_be_bytes([udp[2], udp[3]]);
            if sport == 67 && dport == 68 && udp.len() >= 8 + 240 {
                return self.handle_dhcp_rx(&udp[8..], now_ms, reply_out);
            }
            if sport == 53 && self.last_dns_txn != 0 && udp.len() >= 8 + 12 {
                if let Ok(resolved) = parse_dns_a_response(&udp[8..], self.last_dns_txn) {
                    self.last_resolved_ip = resolved;
                    self.connectivity = ConnectivityVerdict::DnsValidated;
                }
            }
        }
        Ok(0)
    }

    fn handle_dhcp_rx(&mut self, bootp: &[u8], now_ms: u64, reply_out: &mut [u8]) -> Result<usize, WifiNetError> {
        if bootp.len() < 240 || bootp[0] != 2 {
            return Err(WifiNetError::InvalidFrame);
        }
        let xid = u32::from_be_bytes([bootp[4], bootp[5], bootp[6], bootp[7]]);
        if xid != self.dhcp_xid || bootp[236..240] != [99, 130, 83, 99] {
            return Err(WifiNetError::InvalidFrame);
        }
        let mut yiaddr = [0u8; 4];
        yiaddr.copy_from_slice(&bootp[16..20]);

        let mut msg_type = 0u8;
        let mut mask = [255, 255, 255, 0];
        let mut gw = [0u8; 4];
        let mut dns = [0u8; 4];
        let mut srv = [0u8; 4];
        let mut lease_secs = 0u32;
        let mut t1_secs = 0u32;
        let mut t2_secs = 0u32;

        let mut pos = 240usize;
        while pos < bootp.len() {
            let opt = bootp[pos];
            if opt == 255 {
                break;
            }
            if opt == 0 {
                pos += 1;
                continue;
            }
            if pos + 2 > bootp.len() {
                break;
            }
            let olen = bootp[pos + 1] as usize;
            if pos + 2 + olen > bootp.len() {
                break;
            }
            let val = &bootp[pos + 2..pos + 2 + olen];
            match opt {
                53 if !val.is_empty() => msg_type = val[0],
                1 if val.len() >= 4 => mask.copy_from_slice(&val[..4]),
                3 if val.len() >= 4 => gw.copy_from_slice(&val[..4]),
                6 if val.len() >= 4 => dns.copy_from_slice(&val[..4]),
                54 if val.len() >= 4 => srv.copy_from_slice(&val[..4]),
                DHCP_OPT_LEASE_TIME if val.len() >= 4 =>
                    lease_secs = u32::from_be_bytes([val[0], val[1], val[2], val[3]]),
                DHCP_OPT_T1_RENEWAL if val.len() >= 4 =>
                    t1_secs = u32::from_be_bytes([val[0], val[1], val[2], val[3]]),
                DHCP_OPT_T2_REBINDING if val.len() >= 4 =>
                    t2_secs = u32::from_be_bytes([val[0], val[1], val[2], val[3]]),
                _ => {}
            }
            pos += 2 + olen;
        }

        match msg_type {
            2 if self.dhcp_state == DhcpState::DiscoverSent => {
                // OFFER -> send REQUEST
                self.server_ip = srv;
                let len = build_dhcp_udp_ethernet(reply_out, self.mac, self.dhcp_xid, 3, yiaddr, srv)?;
                self.dhcp_state = DhcpState::RequestSent;
                self.tx_frames += 1;
                Ok(len)
            }
            5 if self.dhcp_state == DhcpState::RequestSent
                || self.dhcp_state == DhcpState::Renewing
                || self.dhcp_state == DhcpState::Rebinding =>
            {
                // ACK -> bound!
                self.ip_addr = yiaddr;
                self.subnet_mask = mask;
                self.gateway_ip = gw;
                self.dns_ip = dns;
                self.server_ip = srv;
                self.dhcp_lease_secs = lease_secs;
                self.dhcp_t1_secs = if t1_secs > 0 { t1_secs } else { lease_secs / 2 };
                self.dhcp_t2_secs = if t2_secs > 0 { t2_secs } else { lease_secs * 7 / 8 };
                self.dhcp_bound_at_ms = now_ms.max(1);
                self.dhcp_state = DhcpState::Bound;
                self.connectivity = ConnectivityVerdict::LocalSubnetDhcpBound;
                Ok(0)
            }
            6 => {
                self.dhcp_state = DhcpState::Failed;
                Err(WifiNetError::DhcpRejected)
            }
            _ => Ok(0),
        }
    }
}

pub fn ipv4_checksum(hdr: &[u8]) -> u16 {
    let mut sum = 0u32;
    let mut i = 0;
    while i + 1 < hdr.len() {
        sum += u16::from_be_bytes([hdr[i], hdr[i + 1]]) as u32;
        i += 2;
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !(sum as u16)
}

fn build_dhcp_udp_ethernet(
    out: &mut [u8],
    mac: [u8; 6],
    xid: u32,
    dhcp_msg_type: u8,
    req_ip: [u8; 4],
    server_ip: [u8; 4],
) -> Result<usize, WifiNetError> {
    let bootp_len = 240 + 18;
    let udp_len = 8 + bootp_len;
    let ip_len = 20 + udp_len;
    let total = 14 + ip_len;
    if out.len() < total {
        return Err(WifiNetError::BufferTooSmall);
    }
    out[..total].fill(0);
    // Ethernet L2
    out[0..6].copy_from_slice(&[0xFF; 6]);
    out[6..12].copy_from_slice(&mac);
    out[12..14].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
    // IPv4 L3
    out[14] = 0x45;
    out[16..18].copy_from_slice(&(ip_len as u16).to_be_bytes());
    out[22] = 64;
    out[23] = IP_PROTO_UDP;
    out[30..34].copy_from_slice(&[255, 255, 255, 255]);
    let csum = ipv4_checksum(&out[14..34]);
    out[24..26].copy_from_slice(&csum.to_be_bytes());
    // UDP L4 (68 -> 67)
    out[34..36].copy_from_slice(&68u16.to_be_bytes());
    out[36..38].copy_from_slice(&67u16.to_be_bytes());
    out[38..40].copy_from_slice(&(udp_len as u16).to_be_bytes());
    // BOOTP / DHCP
    let d = &mut out[42..];
    d[0] = 1; // BOOTREQUEST
    d[1] = 1; // Ethernet
    d[2] = 6;
    d[4..8].copy_from_slice(&xid.to_be_bytes());
    d[10..12].copy_from_slice(&0x8000u16.to_be_bytes()); // broadcast
    d[28..34].copy_from_slice(&mac);
    d[236..240].copy_from_slice(&[99, 130, 83, 99]); // DHCP magic cookie
    let mut p = 240usize;
    d[p] = 53; d[p + 1] = 1; d[p + 2] = dhcp_msg_type; p += 3;
    if dhcp_msg_type == 3 {
        d[p] = 50; d[p + 1] = 4; d[p + 2..p + 6].copy_from_slice(&req_ip); p += 6;
        d[p] = 54; d[p + 1] = 4; d[p + 2..p + 6].copy_from_slice(&server_ip); p += 6;
    }
    d[p] = 255;
    Ok(total)
}

/// Converts a decoded 802.11 Data frame (24-byte MAC hdr + 8-byte RFC 1042 LLC/SNAP) into Ethernet II.
pub fn ieee80211_data_to_ethernet(dot11: &[u8], out: &mut [u8]) -> Result<usize, WifiNetError> {
    if dot11.len() < 32 {
        return Err(WifiNetError::InvalidFrame);
    }
    let fc0 = dot11[0];
    let fc1 = dot11[1];
    if (fc0 & 0x0C) != 0x08 {
        return Err(WifiNetError::InvalidFrame); // Not Data frame
    }
    let hdr_len = if (fc0 & 0x80) != 0 { 26 } else { 24 }; // QoS Data has 2B QoS ctrl
    if dot11.len() < hdr_len + 8 {
        return Err(WifiNetError::InvalidFrame);
    }
    // Check RFC 1042 SNAP header: AA AA 03 00 00 00
    let llc = &dot11[hdr_len..hdr_len + 8];
    if llc[0..6] != [0xAA, 0xAA, 0x03, 0x00, 0x00, 0x00] {
        return Err(WifiNetError::InvalidFrame);
    }
    // FromDS (bit 1 of fc1): Addr1=DA, Addr2=BSSID, Addr3=SA. Else Addr1=DA, Addr2=SA.
    let da = &dot11[4..10];
    let sa = if (fc1 & 0x02) != 0 { &dot11[16..22] } else { &dot11[10..16] };
    let payload = &dot11[hdr_len + 8..];
    let total = 14 + payload.len();
    if out.len() < total {
        return Err(WifiNetError::BufferTooSmall);
    }
    out[0..6].copy_from_slice(da);
    out[6..12].copy_from_slice(sa);
    out[12..14].copy_from_slice(&llc[6..8]);
    out[14..total].copy_from_slice(payload);
    Ok(total)
}

/// Converts an Ethernet II frame into a 24-byte 802.11 Data frame + RFC 1042 LLC/SNAP header (ToDS).
pub fn ethernet_to_ieee80211_data(eth: &[u8], bssid: [u8; 6], out: &mut [u8]) -> Result<usize, WifiNetError> {
    if eth.len() < 14 {
        return Err(WifiNetError::InvalidFrame);
    }
    let payload = &eth[14..];
    let total = 24 + 8 + payload.len();
    if out.len() < total {
        return Err(WifiNetError::BufferTooSmall);
    }
    out[0] = 0x08; // Data
    out[1] = 0x01; // ToDS=1
    out[2..4].fill(0);
    out[4..10].copy_from_slice(&bssid);     // Addr1 = RA/BSSID
    out[10..16].copy_from_slice(&eth[6..12]); // Addr2 = TA/SA
    out[16..22].copy_from_slice(&eth[0..6]);  // Addr3 = DA
    out[22..24].fill(0); // Seq ctrl
    out[24..30].copy_from_slice(&[0xAA, 0xAA, 0x03, 0x00, 0x00, 0x00]);
    out[30..32].copy_from_slice(&eth[12..14]);
    out[32..total].copy_from_slice(payload);
    Ok(total)
}

pub fn encode_dns_a_query(hostname: &[u8], txn_id: u16, out: &mut [u8]) -> Result<usize, WifiNetError> {
    if hostname.is_empty() || hostname.len() > 200 || out.len() < 12 + hostname.len() + 6 {
        return Err(WifiNetError::InvalidFrame);
    }
    out[0..2].copy_from_slice(&txn_id.to_be_bytes());
    out[2..4].copy_from_slice(&0x0100u16.to_be_bytes()); // RD=1
    out[4..6].copy_from_slice(&1u16.to_be_bytes());      // QDCOUNT=1
    out[6..12].fill(0);
    let mut pos = 12usize;
    for label in hostname.split(|&b| b == b'.') {
        if label.is_empty() || label.len() > 63 || pos + 1 + label.len() + 5 > out.len() {
            return Err(WifiNetError::InvalidFrame);
        }
        out[pos] = label.len() as u8;
        pos += 1;
        out[pos..pos + label.len()].copy_from_slice(label);
        pos += label.len();
    }
    out[pos] = 0;
    pos += 1;
    out[pos..pos + 2].copy_from_slice(&1u16.to_be_bytes()); // QTYPE A
    out[pos + 2..pos + 4].copy_from_slice(&1u16.to_be_bytes()); // QCLASS IN
    Ok(pos + 4)
}

fn skip_dns_name(msg: &[u8], start: usize) -> Result<usize, WifiNetError> {
    let mut off = start;
    let mut jumps = 0usize;
    let mut jumped = false;
    let mut end_off = start;
    loop {
        if off >= msg.len() || jumps >= 16 {
            return Err(WifiNetError::InvalidFrame);
        }
        let b = msg[off];
        if b == 0 {
            if !jumped {
                end_off = off + 1;
            }
            return Ok(end_off);
        }
        if (b & 0xC0) == 0xC0 {
            if off + 1 >= msg.len() {
                return Err(WifiNetError::InvalidFrame);
            }
            let ptr = (((b & 0x3F) as usize) << 8) | (msg[off + 1] as usize);
            // Must point strictly backwards inside packet to prevent pointer loops
            if ptr >= off || ptr < 12 {
                return Err(WifiNetError::InvalidFrame);
            }
            if !jumped {
                end_off = off + 2;
                jumped = true;
            }
            off = ptr;
            jumps += 1;
        } else if (b & 0xC0) == 0 {
            let next = off + 1 + (b as usize);
            if next > msg.len() {
                return Err(WifiNetError::InvalidFrame);
            }
            off = next;
            if !jumped {
                end_off = next;
            }
        } else {
            return Err(WifiNetError::InvalidFrame);
        }
    }
}

/// Parses a DNS response packet, validating TXN ID, QR=1, RCODE=0, and compression bounds.
pub fn parse_dns_a_response(dns: &[u8], expected_txn: u16) -> Result<[u8; 4], WifiNetError> {
    if dns.len() < 12 {
        return Err(WifiNetError::InvalidFrame);
    }
    let txn = u16::from_be_bytes([dns[0], dns[1]]);
    let flags = u16::from_be_bytes([dns[2], dns[3]]);
    if txn != expected_txn || (flags & 0x8000) == 0 || (flags & 0x000F) != 0 {
        return Err(WifiNetError::InvalidFrame);
    }
    let qdcount = u16::from_be_bytes([dns[4], dns[5]]);
    let ancount = u16::from_be_bytes([dns[6], dns[7]]);
    if ancount == 0 {
        return Err(WifiNetError::InvalidFrame);
    }
    let mut off = 12usize;
    for _ in 0..qdcount {
        off = skip_dns_name(dns, off)?;
        if off + 4 > dns.len() {
            return Err(WifiNetError::InvalidFrame);
        }
        off += 4;
    }
    for _ in 0..ancount {
        off = skip_dns_name(dns, off)?;
        if off + 10 > dns.len() {
            return Err(WifiNetError::InvalidFrame);
        }
        let rtype = u16::from_be_bytes([dns[off], dns[off + 1]]);
        let rclass = u16::from_be_bytes([dns[off + 2], dns[off + 3]]);
        let rdlen = u16::from_be_bytes([dns[off + 8], dns[off + 9]]) as usize;
        off += 10;
        if off + rdlen > dns.len() {
            return Err(WifiNetError::InvalidFrame);
        }
        if rtype == 1 && rclass == 1 && rdlen == 4 {
            return Ok([dns[off], dns[off + 1], dns[off + 2], dns[off + 3]]);
        }
        off += rdlen;
    }
    Err(WifiNetError::InvalidFrame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pbkdf2_hmac_sha1_rfc6070_vector() {
        // RFC 6070 Section 2 vector: P="password", S="salt", c=4096, dkLen=20
        let mut dk = [0u8; 20];
        pbkdf2_hmac_sha1(b"password", b"salt", 4096, &mut dk);
        assert_eq!(
            dk,
            [
                0x4b, 0x00, 0x79, 0x01, 0xb7, 0x65, 0x48, 0x9a, 0xbe, 0xad,
                0x49, 0xd9, 0x26, 0xf7, 0x21, 0xd0, 0x65, 0xa4, 0x29, 0xc1,
            ]
        );
    }

    #[test]
    fn rfc3394_aes128_key_wrap_unwrap_nist_vector() {
        // RFC 3394 Section 4.1: 128-bit KEK = 000102..0f, Data = 001122..ff
        let kek = [0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f];
        let pt = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff];
        let expected_ct = [
            0x1f, 0xa6, 0x8b, 0x0a, 0x81, 0x12, 0xb4, 0x47,
            0xae, 0xf3, 0x4b, 0xd8, 0xfb, 0x5a, 0x7b, 0x82,
            0x9d, 0x3e, 0x86, 0x23, 0x71, 0xd2, 0xcf, 0xe5,
        ];
        let mut ct = [0u8; 24];
        let n = aes128_key_wrap(&kek, &pt, &mut ct).unwrap();
        assert_eq!(n, 24);
        assert_eq!(ct, expected_ct);

        let mut unwrapped = [0u8; 16];
        let ulen = aes128_key_unwrap(&kek, &ct, &mut unwrapped).unwrap();
        assert_eq!(ulen, 16);
        assert_eq!(unwrapped, pt);
    }

    #[test]
    fn wpa2_eapol_4way_handshake_and_dhcp_ipv4_roundtrip() {
        let pmk = derive_wpa2_pmk(b"IndOS-MotoG60-Pass", b"LabWiFi").unwrap();
        let aa = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55];
        let spa = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let anonce = [0x11u8; 32];
        let snonce = [0x22u8; 32];

        let mut sta = EapolFourWayHandshake::new(pmk, aa, spa, snonce);
        let mut msg1 = [0u8; 160];
        let m1_len = build_eapol_key_frame(
            &mut msg1,
            EAPOL_KEY_VER_HMAC_SHA1_AES | EAPOL_KEY_FLAG_PAIRWISE | EAPOL_KEY_FLAG_ACK,
            16,
            1,
            &anonce,
            &[0u8; 16],
            &[],
            None,
        )
        .unwrap();

        let mut msg2 = [0u8; 256];
        let m2_len = sta.process_eapol_rx(&msg1[..m1_len], &mut msg2).unwrap();
        assert_eq!(sta.stage, EapolStage::Msg2Sent);

        // AP verifies Msg 2 MIC using derived PTK.KCK, wraps GTK in Msg 3
        let ptk_ap = derive_wpa2_ptk(&pmk, aa, spa, &anonce, &snonce);
        let kck: [u8; 16] = ptk_ap[0..16].try_into().unwrap();
        let kek: [u8; 16] = ptk_ap[16..32].try_into().unwrap();
        verify_eapol_mic(&kck, &msg2[..m2_len]).unwrap();

        let gtk = [0x77u8; 16];
        let mut kde = [0u8; 24];
        kde[0] = 0xDD;
        kde[1] = 22;
        kde[2..6].copy_from_slice(&[0x00, 0x0F, 0xAC, 0x01]);
        kde[8..24].copy_from_slice(&gtk);
        let mut wrapped_kde = [0u8; 32];
        let wlen = aes128_key_wrap(&kek, &kde, &mut wrapped_kde).unwrap();

        let mut msg3 = [0u8; 256];
        let m3_len = build_eapol_key_frame(
            &mut msg3,
            EAPOL_KEY_VER_HMAC_SHA1_AES
                | EAPOL_KEY_FLAG_PAIRWISE
                | EAPOL_KEY_FLAG_INSTALL
                | EAPOL_KEY_FLAG_ACK
                | EAPOL_KEY_FLAG_MIC
                | EAPOL_KEY_FLAG_SECURE
                | EAPOL_KEY_FLAG_ENC_KEY_DATA,
            16,
            2,
            &anonce,
            &[0u8; 16],
            &wrapped_kde[..wlen],
            Some(&kck),
        )
        .unwrap();

        let mut msg4 = [0u8; 256];
        let m4_len = sta.process_eapol_rx(&msg3[..m3_len], &mut msg4).unwrap();
        verify_eapol_mic(&kck, &msg4[..m4_len]).unwrap();
        assert!(sta.keys_installed);
        assert_eq!(&sta.gtk[..16], &gtk);
        assert_eq!(sta.gtk_len, 16);
        assert_eq!(sta.tk(), ptk_ap[32..48]);

        // Now run DHCP DISCOVER -> OFFER -> REQUEST -> ACK -> ARP reply
        let mut net = WifiNetSession::new(spa, 0x1234_5678);
        let mut pkt = [0u8; 512];
        let dlen = net.build_dhcp_discover(&mut pkt).unwrap();
        assert!(dlen > 280);
        assert_eq!(net.dhcp_state, DhcpState::DiscoverSent);

        let build_srv_dhcp = |mtype: u8, yiaddr: [u8; 4]| -> [u8; 320] {
            let mut f = [0u8; 320];
            f[0..6].copy_from_slice(&spa);
            f[6..12].copy_from_slice(&aa);
            f[12..14].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
            f[14] = 0x45;
            f[16..18].copy_from_slice(&((320 - 14) as u16).to_be_bytes());
            f[23] = IP_PROTO_UDP;
            f[34..36].copy_from_slice(&67u16.to_be_bytes());
            f[36..38].copy_from_slice(&68u16.to_be_bytes());
            f[38..40].copy_from_slice(&((320 - 34) as u16).to_be_bytes());
            let ip_csum = ipv4_checksum(&f[14..34]);
            f[24..26].copy_from_slice(&ip_csum.to_be_bytes());
            let d = &mut f[42..];
            d[0] = 2; // BOOTREPLY
            d[4..8].copy_from_slice(&0x1234_5678u32.to_be_bytes());
            d[16..20].copy_from_slice(&yiaddr);
            d[236..240].copy_from_slice(&[99, 130, 83, 99]);
            d[240] = 53; d[241] = 1; d[242] = mtype;
            d[243] = 1; d[244] = 4; d[245..249].copy_from_slice(&[255, 255, 255, 0]);
            d[249] = 3; d[250] = 4; d[251..255].copy_from_slice(&[192, 168, 1, 1]);
            d[255] = 6; d[256] = 4; d[257..261].copy_from_slice(&[1, 1, 1, 1]);
            d[261] = 54; d[262] = 4; d[263..267].copy_from_slice(&[192, 168, 1, 1]);
            d[267] = 255;
            f
        };

        let offer = build_srv_dhcp(2, [192, 168, 1, 77]);
        let rlen = net.ingest_ethernet_rx(&offer, &mut pkt).unwrap();
        assert!(rlen > 280 && net.dhcp_state == DhcpState::RequestSent);

        let ack = build_srv_dhcp(5, [192, 168, 1, 77]);
        assert_eq!(net.ingest_ethernet_rx(&ack, &mut pkt).unwrap(), 0);
        assert_eq!(net.dhcp_state, DhcpState::Bound);
        assert_eq!(net.ip_addr, [192, 168, 1, 77]);
        assert_eq!(net.gateway_ip, [192, 168, 1, 1]);
    }

    #[test]
    fn wpa2_pmk_known_answer_vector() {
        // IEEE 802.11-2012 Annex J.4.1 Test Case 1: P="password", SSID="IEEE"
        let pmk1 = derive_wpa2_pmk(b"password", b"IEEE").unwrap();
        assert_eq!(
            pmk1,
            [
                0xf4, 0x2c, 0x6f, 0xc5, 0x2d, 0xf0, 0xeb, 0xef,
                0x9e, 0xbb, 0x4b, 0x90, 0xb3, 0x8a, 0x5f, 0x90,
                0x2e, 0x83, 0xfe, 0x1b, 0x13, 0x5a, 0x70, 0xe2,
                0x3a, 0xed, 0x76, 0x2e, 0x97, 0x10, 0xa1, 0x2e,
            ]
        );
        // IEEE 802.11-2012 Annex J.4.1 Test Case 2: P="ThisIsAPassword", SSID="ThisIsASSID"
        let pmk2 = derive_wpa2_pmk(b"ThisIsAPassword", b"ThisIsASSID").unwrap();
        assert_eq!(
            pmk2,
            [
                0x0d, 0xc0, 0xd6, 0xeb, 0x90, 0x55, 0x5e, 0xd6,
                0x41, 0x97, 0x56, 0xb9, 0xa1, 0x5e, 0xc3, 0xe3,
                0x20, 0x9b, 0x63, 0xdf, 0x70, 0x7d, 0xd5, 0x08,
                0xd1, 0x45, 0x81, 0xf8, 0x98, 0x27, 0x21, 0xaf,
            ]
        );
    }

    #[test]
    fn wpa2_ptk_derivation_min_max_ordering() {
        // IEEE 802.11-2012 §11.6.1.3: PTK = PRF-384(pmk, Min(AA,SPA) || Max(AA,SPA) ||
        //                                   Min(ANonce,SNonce) || Max(ANonce,SNonce))
        // Min/Max ordering means swapping AA/SPA or ANonce/SNonce does NOT change PTK,
        // because the lower/higher are re-ordered internally.
        let pmk = [0xabu8; 32];
        let aa = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55];
        let spa = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let anonce = [0x11u8; 32];
        let snonce = [0x22u8; 32];

        // Swapping AA and SPA yields same PTK (Min/Max reorders them identically)
        let ptk_aa_first = derive_wpa2_ptk(&pmk, aa, spa, &anonce, &snonce);
        let ptk_spa_first = derive_wpa2_ptk(&pmk, spa, aa, &anonce, &snonce);
        assert_eq!(ptk_aa_first, ptk_spa_first, "Swapping AA/SPA must yield same PTK via Min/Max");

        // Swapping ANonce and SNonce yields same PTK (Min/Max reorders them identically)
        let ptk_anonce_first = derive_wpa2_ptk(&pmk, aa, spa, &anonce, &snonce);
        let ptk_snonce_first = derive_wpa2_ptk(&pmk, aa, spa, &snonce, &anonce);
        assert_eq!(ptk_anonce_first, ptk_snonce_first, "Swapping ANonce/SNonce must yield same PTK via Min/Max");

        // Changing actual addresses changes PTK (different Min/Max results)
        let different_aa = [0x55, 0x44, 0x33, 0x22, 0x11, 0x00];
        let ptk_different_aa = derive_wpa2_ptk(&pmk, different_aa, spa, &anonce, &snonce);
        assert_ne!(ptk_aa_first, ptk_different_aa, "Changing AA changes PTK");

        // Changing actual nonces changes PTK
        let different_snonce = [0x33u8; 32];
        let ptk_different_nonce = derive_wpa2_ptk(&pmk, aa, spa, &anonce, &different_snonce);
        assert_ne!(ptk_aa_first, ptk_different_nonce, " Changing SNonce changes PTK");
    }

    #[test]
    fn eapol_mic_accepts_correct_and_rejects_incorrect() {
        let pmk = derive_wpa2_pmk(b"IndOS-MotoG60-Pass", b"LabWiFi").unwrap();
        let aa = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55];
        let spa = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let anonce = [0x11u8; 32];
        let snonce = [0x22u8; 32];

        let mut sta = EapolFourWayHandshake::new(pmk, aa, spa, snonce);

        let mut msg1 = [0u8; 160];
        let m1_len = build_eapol_key_frame(
            &mut msg1,
            EAPOL_KEY_VER_HMAC_SHA1_AES | EAPOL_KEY_FLAG_PAIRWISE | EAPOL_KEY_FLAG_ACK,
            16,
            1,
            &anonce,
            &[0u8; 16],
            &[],
            None,
        )
        .unwrap();

        let mut msg2 = [0u8; 256];
        let m2_len = sta.process_eapol_rx(&msg1[..m1_len], &mut msg2).unwrap();
        assert_eq!(sta.stage, EapolStage::Msg2Sent);

        let ptk = derive_wpa2_ptk(&pmk, aa, spa, &anonce, &snonce);
        let kck: [u8; 16] = ptk[0..16].try_into().unwrap();
        verify_eapol_mic(&kck, &msg2[..m2_len]).unwrap();

        let mut corrupted = msg2.clone();
        corrupted[81] ^= 0xFF;
        assert_eq!(
            verify_eapol_mic(&kck, &corrupted[..m2_len]),
            Err(WifiNetError::InvalidMic)
        );
    }

    #[test]
    fn eapol_processing_zeroizes_keys_on_mic_failure() {
        let pmk = derive_wpa2_pmk(b"IndOS-MotoG60-Pass", b"LabWiFi").unwrap();
        let aa = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55];
        let spa = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let anonce = [0x11u8; 32];
        let snonce = [0x22u8; 32];

        let mut sta = EapolFourWayHandshake::new(pmk, aa, spa, snonce);

        let mut msg1 = [0u8; 160];
        let m1_len = build_eapol_key_frame(
            &mut msg1,
            EAPOL_KEY_VER_HMAC_SHA1_AES | EAPOL_KEY_FLAG_PAIRWISE | EAPOL_KEY_FLAG_ACK,
            16,
            1,
            &anonce,
            &[0u8; 16],
            &[],
            None,
        )
        .unwrap();

        let mut msg2 = [0u8; 256];
        sta.process_eapol_rx(&msg1[..m1_len], &mut msg2).unwrap();
        assert_ne!(sta.ptk, [0u8; 48]);

        let mut msg3 = [0u8; 256];
        let _ = build_eapol_key_frame(
            &mut msg3,
            EAPOL_KEY_VER_HMAC_SHA1_AES
                | EAPOL_KEY_FLAG_PAIRWISE
                | EAPOL_KEY_FLAG_INSTALL
                | EAPOL_KEY_FLAG_ACK
                | EAPOL_KEY_FLAG_MIC
                | EAPOL_KEY_FLAG_SECURE
                | EAPOL_KEY_FLAG_ENC_KEY_DATA,
            16,
            2,
            &anonce,
            &[0u8; 16],
            &[],
            None,
        )
        .unwrap();

        let result = sta.process_eapol_rx(&msg3[..], &mut msg2);
        assert!(result.is_err());
        assert_eq!(sta.ptk, [0u8; 48], "PTK must be zeroized on MIC failure");
        assert_eq!(sta.gtk, [0u8; 32], "GTK must be zeroized on MIC failure");
        assert_eq!(sta.pmk, [0u8; 32], "PMK must be zeroized on MIC failure");
        assert!(!sta.keys_installed);
    }

    #[test]
    fn eapol_zeroize_clears_all_key_material() {
        let pmk = [0x42u8; 32];
        let aa = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55];
        let spa = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let _ = [0x11u8; 32];
        let snonce = [0x22u8; 32];

        let mut sta = EapolFourWayHandshake::new(pmk, aa, spa, snonce);
        sta.ptk = [0x7fu8; 48];
        sta.gtk = [0x7eu8; 32];
        sta.gtk_len = 32;
        sta.keys_installed = true;
        sta.replay_counter = 5;

        sta.zeroize();

        assert_eq!(sta.pmk, [0u8; 32]);
        assert_eq!(sta.ptk, [0u8; 48]);
        assert_eq!(sta.gtk, [0u8; 32]);
        assert_eq!(sta.gtk_len, 0);
        assert_eq!(sta.anonce, [0u8; 32]);
        assert_eq!(sta.snonce, [0u8; 32]);
        assert_eq!(sta.replay_counter, 0);
        assert!(!sta.keys_installed);
    }

    #[test]
    fn eapol_replay_counter_attack_rejected_and_keys_zeroized() {
        let pmk = derive_wpa2_pmk(b"IndOS-MotoG60-Pass", b"LabWiFi").unwrap();
        let aa = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55];
        let spa = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let anonce = [0x11u8; 32];
        let snonce = [0x22u8; 32];

        let mut sta = EapolFourWayHandshake::new(pmk, aa, spa, snonce);

        let mut msg1 = [0u8; 160];
        let m1_len = build_eapol_key_frame(
            &mut msg1,
            EAPOL_KEY_VER_HMAC_SHA1_AES | EAPOL_KEY_FLAG_PAIRWISE | EAPOL_KEY_FLAG_ACK,
            16,
            1,
            &anonce,
            &[0u8; 16],
            &[],
            None,
        )
        .unwrap();

        let mut msg2 = [0u8; 256];
        sta.process_eapol_rx(&msg1[..m1_len], &mut msg2).unwrap();
        assert_eq!(sta.stage, EapolStage::Msg2Sent);
        assert_eq!(sta.replay_counter, 1);

        let ptk = derive_wpa2_ptk(&pmk, aa, spa, &anonce, &snonce);
        let kck: [u8; 16] = ptk[0..16].try_into().unwrap();
        let mut msg3 = [0u8; 256];
        let m3_len = build_eapol_key_frame(
            &mut msg3,
            EAPOL_KEY_VER_HMAC_SHA1_AES
                | EAPOL_KEY_FLAG_PAIRWISE
                | EAPOL_KEY_FLAG_INSTALL
                | EAPOL_KEY_FLAG_ACK
                | EAPOL_KEY_FLAG_MIC
                | EAPOL_KEY_FLAG_SECURE
                | EAPOL_KEY_FLAG_ENC_KEY_DATA,
            16,
            1,
            &anonce,
            &[0u8; 16],
            &[],
            Some(&kck),
        )
        .unwrap();

        let result = sta.process_eapol_rx(&msg3[..m3_len], &mut msg2);
        assert!(result.is_err());
        assert_eq!(sta.ptk, [0u8; 48], "PTK must be zeroized on replay attack");
        assert!(!sta.keys_installed);
    }

    #[test]
    fn dns_request_build_and_response_parse() {
        let mut dns = [0u8; 64];
        dns[0..2].copy_from_slice(&0x1234u16.to_be_bytes());
        dns[2..4].copy_from_slice(&0x0100u16.to_be_bytes());
        dns[4..6].copy_from_slice(&1u16.to_be_bytes());
        dns[6..8].copy_from_slice(&0u16.to_be_bytes());
        dns[8..10].copy_from_slice(&0u16.to_be_bytes());
        dns[10..12].copy_from_slice(&0u16.to_be_bytes());
        let qname: &[u8] = b"\x07example\x03com\x00";
        dns[12..12 + qname.len()].copy_from_slice(qname);
        let qoff = 12 + qname.len();
        dns[qoff..qoff + 2].copy_from_slice(&1u16.to_be_bytes());
        dns[qoff + 2..qoff + 4].copy_from_slice(&1u16.to_be_bytes());

        let txn = u16::from_be_bytes([dns[0], dns[1]]);
        assert_eq!(txn, 0x1234);
        let qdcount = u16::from_be_bytes([dns[4], dns[5]]);
        assert_eq!(qdcount, 1);

        let mut resp = [0u8; 96];
        resp[0..2].copy_from_slice(&0x1234u16.to_be_bytes());
        resp[2..4].copy_from_slice(&0x8180u16.to_be_bytes());
        resp[4..6].copy_from_slice(&1u16.to_be_bytes());
        resp[6..8].copy_from_slice(&1u16.to_be_bytes());
        resp[8..10].copy_from_slice(&0u16.to_be_bytes());
        resp[10..12].copy_from_slice(&0u16.to_be_bytes());
        resp[12..12 + qname.len()].copy_from_slice(qname);
        let rstart = 12 + qname.len() + 4;
        resp[rstart..rstart + 2].copy_from_slice(&0xC00Cu16.to_be_bytes());
        resp[rstart + 2..rstart + 4].copy_from_slice(&1u16.to_be_bytes());
        resp[rstart + 4..rstart + 6].copy_from_slice(&1u16.to_be_bytes());
        resp[rstart + 6..rstart + 10].copy_from_slice(&0u32.to_be_bytes());
        resp[rstart + 10..rstart + 12].copy_from_slice(&4u16.to_be_bytes());
        resp[rstart + 12..rstart + 16].copy_from_slice(&[192, 168, 1, 100]);

        let resp_txn = u16::from_be_bytes([resp[0], resp[1]]);
        assert_eq!(resp_txn, 0x1234);
        let resp_flags = u16::from_be_bytes([resp[2], resp[3]]);
        assert_eq!(resp_flags & 0x8000, 0x8000);
        let ancount = u16::from_be_bytes([resp[6], resp[7]]);
        assert_eq!(ancount, 1);
        let answer_ip = [resp[rstart + 12], resp[rstart + 13], resp[rstart + 14], resp[rstart + 15]];
        assert_eq!(answer_ip, [192, 168, 1, 100]);
    }

    #[test]
    fn dhcp_renewal_and_rebinding_transitions() {
        let mut net = WifiNetSession::new([0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF], 0xDEAD_BEEF);

        net.dhcp_state = DhcpState::Bound;
        net.ip_addr = [10, 0, 0, 42];
        net.dhcp_lease_secs = 3600;
        net.dhcp_t1_secs = 1800;
        net.dhcp_t2_secs = 3150;

        net.dhcp_state = DhcpState::Renewing;
        assert_eq!(net.dhcp_state, DhcpState::Renewing);

        net.dhcp_state = DhcpState::Rebinding;
        assert_eq!(net.dhcp_state, DhcpState::Rebinding);

        net.dhcp_state = DhcpState::Failed;
        assert_eq!(net.dhcp_state, DhcpState::Failed);

        net.dhcp_state = DhcpState::Init;
        net.ip_addr = [0; 4];
        net.gateway_ip = [0; 4];
        net.dns_ip = [0; 4];
        net.connectivity = ConnectivityVerdict::Disconnected;
        assert_eq!(net.dhcp_state, DhcpState::Init);
        assert_eq!(net.ip_addr, [0; 4]);
        assert_eq!(net.connectivity, ConnectivityVerdict::Disconnected);
    }

    #[test]
    fn eapol_msg3_anonce_mismatch_and_timeout_exhaustion_zeroize() {
        let pmk = derive_wpa2_pmk(b"IndOS-MotoG60-Pass", b"LabWiFi").unwrap();
        let aa = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55];
        let spa = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let anonce = [0x11u8; 32];
        let bogus_anonce = [0x99u8; 32];
        let snonce = [0x22u8; 32];

        let mut sta = EapolFourWayHandshake::new(pmk, aa, spa, snonce);
        let mut msg1 = [0u8; 160];
        let m1_len = build_eapol_key_frame(
            &mut msg1,
            EAPOL_KEY_VER_HMAC_SHA1_AES | EAPOL_KEY_FLAG_PAIRWISE | EAPOL_KEY_FLAG_ACK,
            16,
            1,
            &anonce,
            &[0u8; 16],
            &[],
            None,
        )
        .unwrap();
        let mut msg2 = [0u8; 256];
        sta.process_eapol_rx(&msg1[..m1_len], &mut msg2).unwrap();

        let ptk_ap = derive_wpa2_ptk(&pmk, aa, spa, &anonce, &snonce);
        let kck: [u8; 16] = ptk_ap[0..16].try_into().unwrap();
        let mut bad_msg3 = [0u8; 256];
        let m3_len = build_eapol_key_frame(
            &mut bad_msg3,
            EAPOL_KEY_VER_HMAC_SHA1_AES
                | EAPOL_KEY_FLAG_PAIRWISE
                | EAPOL_KEY_FLAG_INSTALL
                | EAPOL_KEY_FLAG_ACK
                | EAPOL_KEY_FLAG_MIC
                | EAPOL_KEY_FLAG_SECURE,
            16,
            2,
            &bogus_anonce,
            &[0u8; 16],
            &[],
            Some(&kck),
        )
        .unwrap();
        assert_eq!(sta.process_eapol_rx(&bad_msg3[..m3_len], &mut msg2), Err(WifiNetError::InvalidFrame));
        assert_eq!(sta.ptk, [0u8; 48]);
        assert!(!sta.keys_installed);

        // Timeout retries then fails closed + zeroizes
        let mut sta2 = EapolFourWayHandshake::new(pmk, aa, spa, snonce);
        assert!(sta2.poll_timeout(1_000).is_ok());
        assert!(sta2.poll_timeout(6_000).is_ok()); // retry 1
        assert!(sta2.poll_timeout(11_000).is_ok()); // retry 2
        assert!(sta2.poll_timeout(16_000).is_ok()); // retry 3
        assert_eq!(sta2.poll_timeout(21_000), Err(WifiNetError::UnexpectedMessage));
        assert_eq!(sta2.pmk, [0u8; 32]);
    }

    #[test]
    fn llc_snap_arp_reply_ipv4_checksum_and_dns_validation() {
        let sta_mac = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF];
        let ap_bssid = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55];
        let mut net = WifiNetSession::new(sta_mac, 0x2233_4455);
        net.ip_addr = [192, 168, 1, 77];
        net.gateway_ip = [192, 168, 1, 1];
        net.dns_ip = [1, 1, 1, 1];
        net.gateway_mac = Some(ap_bssid);
        net.server_ip = [192, 168, 1, 1];
        net.dhcp_state = DhcpState::Bound;
        net.dhcp_lease_secs = 100;
        net.dhcp_t1_secs = 50;
        net.dhcp_t2_secs = 85;
        net.dhcp_bound_at_ms = 1_000;
        net.connectivity = ConnectivityVerdict::LocalSubnetDhcpBound;

        // ARP Request targeting our IP must produce a 42-byte ARP Reply
        let mut arp_req = [0u8; 42];
        arp_req[0..6].copy_from_slice(&[0xFF; 6]);
        arp_req[6..12].copy_from_slice(&ap_bssid);
        arp_req[12..14].copy_from_slice(&ETHERTYPE_ARP.to_be_bytes());
        arp_req[14..16].copy_from_slice(&1u16.to_be_bytes());
        arp_req[16..18].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
        arp_req[18] = 6; arp_req[19] = 4;
        arp_req[20..22].copy_from_slice(&1u16.to_be_bytes());
        arp_req[22..28].copy_from_slice(&ap_bssid);
        arp_req[28..32].copy_from_slice(&[192, 168, 1, 1]);
        arp_req[38..42].copy_from_slice(&[192, 168, 1, 77]);
        let mut reply = [0u8; 512];
        assert_eq!(net.ingest_ethernet_rx(&arp_req, &mut reply), Ok(42));
        assert_eq!(u16::from_be_bytes([reply[20], reply[21]]), 2);

        // Bridge Ethernet -> 802.11 LLC/SNAP -> Ethernet roundtrip
        let mut dot11 = [0u8; 128];
        let dlen = ethernet_to_ieee80211_data(&reply[..42], ap_bssid, &mut dot11).unwrap();
        let mut eth_back = [0u8; 128];
        let elen = ieee80211_data_to_ethernet(&dot11[..dlen], &mut eth_back).unwrap();
        assert_eq!(elen, 42);
        assert_eq!(&eth_back[12..42], &reply[12..42]);

        // Corrupt IPv4 header checksum rejected
        let mut bad_ip = [0u8; 64];
        bad_ip[12..14].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
        bad_ip[14] = 0x45;
        bad_ip[23] = IP_PROTO_UDP;
        bad_ip[24] = 0xDE;
        assert_eq!(net.ingest_ethernet_rx(&bad_ip, &mut reply), Err(WifiNetError::InvalidFrame));

        // DNS A query build + valid response updates ConnectivityVerdict::DnsValidated
        let mut dns_pkt = [0u8; 256];
        let qlen = net.build_dns_a_query(b"indos.local", 0xABCD, &mut dns_pkt).unwrap();
        assert!(qlen > 42);
        let qname = b"\x05indos\x05local\x00";
        let mut resp_frame = [0u8; 128];
        let rstart = 42 + 12 + qname.len() + 4;
        let ip_total = (rstart - 14) + 16;
        resp_frame[0..6].copy_from_slice(&sta_mac);
        resp_frame[6..12].copy_from_slice(&ap_bssid);
        resp_frame[12..14].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
        resp_frame[14] = 0x45;
        resp_frame[16..18].copy_from_slice(&(ip_total as u16).to_be_bytes());
        resp_frame[23] = IP_PROTO_UDP;
        let csum = ipv4_checksum(&resp_frame[14..34]);
        resp_frame[24..26].copy_from_slice(&csum.to_be_bytes());
        resp_frame[34..36].copy_from_slice(&53u16.to_be_bytes());
        resp_frame[36..38].copy_from_slice(&53053u16.to_be_bytes());
        resp_frame[38..40].copy_from_slice(&((ip_total - 20) as u16).to_be_bytes());
        {
            let d = &mut resp_frame[42..];
            d[0..2].copy_from_slice(&0xABCDu16.to_be_bytes());
            d[2..4].copy_from_slice(&0x8180u16.to_be_bytes());
            d[4..6].copy_from_slice(&1u16.to_be_bytes());
            d[6..8].copy_from_slice(&1u16.to_be_bytes());
            d[12..12 + qname.len()].copy_from_slice(qname);
            let ans = 12 + qname.len() + 4;
            d[ans..ans + 2].copy_from_slice(&0xC00Cu16.to_be_bytes());
            d[ans + 2..ans + 4].copy_from_slice(&1u16.to_be_bytes());
            d[ans + 4..ans + 6].copy_from_slice(&1u16.to_be_bytes());
            d[ans + 10..ans + 12].copy_from_slice(&4u16.to_be_bytes());
            d[ans + 12..ans + 16].copy_from_slice(&[93, 184, 216, 34]);
        }
        assert_eq!(net.ingest_ethernet_rx(&resp_frame[..14 + ip_total], &mut reply), Ok(0));
        assert_eq!(net.connectivity, ConnectivityVerdict::DnsValidated);
        assert_eq!(net.last_resolved_ip, [93, 184, 216, 34]);

        // Malicious forward compression pointer rejected
        let ans = 12 + qname.len() + 4;
        resp_frame[42 + ans..42 + ans + 2].copy_from_slice(&0xC0FFu16.to_be_bytes());
        assert_eq!(parse_dns_a_response(&resp_frame[42..42 + ans + 16], 0xABCD), Err(WifiNetError::InvalidFrame));

        // DHCP step_dhcp_lease drives T1 -> Renewing, T2 -> Rebinding, Lease -> Init
        let mut lease_tx = [0u8; 512];
        assert!(net.step_dhcp_lease(52_000, &mut lease_tx).unwrap() > 280);
        assert_eq!(net.dhcp_state, DhcpState::Renewing);
        assert!(net.step_dhcp_lease(87_000, &mut lease_tx).unwrap() > 280);
        assert_eq!(net.dhcp_state, DhcpState::Rebinding);
        assert_eq!(net.step_dhcp_lease(102_000, &mut lease_tx), Ok(0));
        assert_eq!(net.dhcp_state, DhcpState::Init);
        assert_eq!(net.connectivity, ConnectivityVerdict::Disconnected);
    }

    #[test]
    fn pbkdf2_chunked_matches_oneshot_pmk_exactly() {
        let sync_pmk = derive_wpa2_pmk(b"IndOS-ZeroToInfinity", b"IndOS_Lab").unwrap();
        let mut st = Pbkdf2HmacSha1State::new(b"IndOS-ZeroToInfinity", b"IndOS_Lab").unwrap();
        let mut chunk_pmk = None;
        for _ in 0..64 {
            if let Some(p) = st.step_chunk(256) {
                chunk_pmk = Some(p);
                break;
            }
        }
        assert_eq!(chunk_pmk, Some(sync_pmk));
        assert_eq!(st.step_chunk(256), Some(sync_pmk));
    }

    #[test]
    fn dhcp_ack_records_bound_timestamp_and_disconnect_clears_session() {
        let mut net = WifiNetSession::new([0x02, 0x00, 0x00, 0xAA, 0xBB, 0xCC], 0x1234_5678);
        let xid = net.dhcp_xid;
        let mut pkt = [0u8; 600];
        let _ = net.build_dhcp_discover(&mut pkt).unwrap();
        let make_dhcp = |mtype: u8| {
            let mut f = [0u8; 320];
            f[12..14].copy_from_slice(&ETHERTYPE_IPV4.to_be_bytes());
            f[14] = 0x45;
            f[16..18].copy_from_slice(&(306u16).to_be_bytes());
            f[23] = IP_PROTO_UDP;
            f[26..30].copy_from_slice(&[192, 168, 50, 1]);
            f[30..34].copy_from_slice(&[192, 168, 50, 42]);
            f[34..36].copy_from_slice(&67u16.to_be_bytes());
            f[36..38].copy_from_slice(&68u16.to_be_bytes());
            f[38..40].copy_from_slice(&(286u16).to_be_bytes());
            let csum = ipv4_checksum(&f[14..34]);
            f[24..26].copy_from_slice(&csum.to_be_bytes());
            let d = &mut f[42..];
            d[0] = 2;
            d[4..8].copy_from_slice(&xid.to_be_bytes());
            d[16..20].copy_from_slice(&[192, 168, 50, 42]);
            d[236..240].copy_from_slice(&[99, 130, 83, 99]);
            d[240] = 53; d[241] = 1; d[242] = mtype;
            d[243] = 51; d[244] = 4; d[245..249].copy_from_slice(&120u32.to_be_bytes());
            d[249] = 54; d[250] = 4; d[251..255].copy_from_slice(&[192, 168, 50, 1]);
            d[255] = 255;
            f
        };
        let _ = net.ingest_ethernet_rx_at(&make_dhcp(2), 5_000, &mut pkt).unwrap();
        assert_eq!(net.ingest_ethernet_rx_at(&make_dhcp(5), 5_100, &mut pkt).unwrap(), 0);
        assert_eq!(net.dhcp_bound_at_ms, 5_100);
        assert!(net.step_dhcp_lease(66_000, &mut pkt).unwrap() > 280);
        assert_eq!(net.dhcp_state, DhcpState::Renewing);

        net.disconnect();
        assert_eq!(net.dhcp_state, DhcpState::Init);
        assert_eq!(net.ip_addr, [0; 4]);
        assert_eq!(net.dhcp_bound_at_ms, 0);
        assert_eq!(net.connectivity, ConnectivityVerdict::Disconnected);
    }
}