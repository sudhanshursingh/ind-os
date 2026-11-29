//! CRC32C (Castagnoli) Pure Safe Rust Implementation (`Rule N-01`, `Rule N-04`)
//! Polynomial: `0x82F63B78` (reflected `0x1EDC6F41`), `INV-FS-001`.
//!
//! Optimized in `SP-112` using a compile-time generated `const` Slicing-by-4 table
//! (`4 x 256` entries = 4 KiB `.rodata`), mathematically bit-identical to the bit-by-bit oracle.

const CRC32C_POLYNOMIAL: u32 = 0x82F6_3B78;

const fn build_crc32c_tables() -> [[u32; 256]; 4] {
    let mut tables = [[0u32; 256]; 4];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut bit = 0;
        while bit < 8 {
            if (c & 1) != 0 {
                c = (c >> 1) ^ CRC32C_POLYNOMIAL;
            } else {
                c >>= 1;
            }
            bit += 1;
        }
        tables[0][i] = c;
        i += 1;
    }

    let mut t = 1;
    while t < 4 {
        let mut k = 0;
        while k < 256 {
            let prev = tables[t - 1][k];
            tables[t][k] = (prev >> 8) ^ tables[0][(prev & 0xFF) as usize];
            k += 1;
        }
        t += 1;
    }
    tables
}

static CRC32C_TABLES: [[u32; 256]; 4] = build_crc32c_tables();

#[inline]
fn crc32c_accumulate(mut crc: u32, data: &[u8]) -> u32 {
    let t0 = &CRC32C_TABLES[0];
    let t1 = &CRC32C_TABLES[1];
    let t2 = &CRC32C_TABLES[2];
    let t3 = &CRC32C_TABLES[3];

    let chunks = data.chunks_exact(4);
    let rem = chunks.remainder();

    for c in chunks {
        crc ^= u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        crc = t3[(crc & 0xFF) as usize]
            ^ t2[((crc >> 8) & 0xFF) as usize]
            ^ t1[((crc >> 16) & 0xFF) as usize]
            ^ t0[((crc >> 24) & 0xFF) as usize];
    }

    for &byte in rem {
        crc = (crc >> 8) ^ t0[((crc ^ byte as u32) & 0xFF) as usize];
    }
    crc
}

/// Computes CRC32C checksum over a byte slice using the standard Castagnoli polynomial.
pub fn crc32c(data: &[u8]) -> u32 {
    !crc32c_accumulate(0xFFFF_FFFF, data)
}

/// Updates an existing CRC32C with additional bytes.
pub fn crc32c_update(initial: u32, data: &[u8]) -> u32 {
    !crc32c_accumulate(!initial, data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crc32c_bit_oracle(initial: u32, data: &[u8]) -> u32 {
        let mut crc = !initial;
        for &byte in data {
            crc ^= byte as u32;
            for _ in 0..8 {
                if (crc & 1) != 0 {
                    crc = (crc >> 1) ^ CRC32C_POLYNOMIAL;
                } else {
                    crc >>= 1;
                }
            }
        }
        !crc
    }

    #[test]
    fn test_crc32c_slicing4_matches_bit_oracle_and_rfc3720() {
        // Known iSCSI/RFC 3720 test vectors
        assert_eq!(crc32c(b""), 0x0000_0000);
        assert_eq!(crc32c(b"123456789"), 0xE306_9283);

        // Exhaustive length (0..=67) and offset (0..4) parity against bit-by-bit oracle
        let mut buf = [0u8; 75];
        for (idx, slot) in buf.iter_mut().enumerate() {
            *slot = (idx as u8).wrapping_mul(131).wrapping_add(17);
        }
        for off in 0..4 {
            for len in 0..=67 {
                let sl = &buf[off..off + len];
                assert_eq!(crc32c(sl), crc32c_bit_oracle(0, sl), "off={off} len={len}");
            }
        }

        // 4 KiB block + incremental update parity
        let blk = [0x5Au8; 4096];
        assert_eq!(crc32c(&blk), crc32c_bit_oracle(0, &blk));
        let part1 = crc32c(&blk[..1337]);
        let full_inc = crc32c_update(part1, &blk[1337..]);
        assert_eq!(full_inc, crc32c(&blk));
    }
}
