//! Ilitek ILI7807S Firmware Conversion Tool
//! Converts stock Intel HEX firmware into a verified, deterministic blocked binary format.

use std::convert::TryInto;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

pub const EXPECTED_SHA256: &str = "2be3ce9836bfe1ff90a32ad7b081389c0126cac47a0b058c8ecf3446248335e7";
pub const EXPECTED_SRC_SIZE: usize = 358_761;
pub const EXPECTED_TOTAL_PAYLOAD: usize = 127_488;
pub const EXPECTED_AP_CRC: u32 = 0xFEA9_BCBD;

/// CRC-32/MPEG-2 (Poly: 0x04C11DB7, Init: 0xFFFFFFFF, RefIn: false, RefOut: false, XorOut: 0)
pub fn crc32_mpeg2(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= (byte as u32) << 24;
        for _ in 0..8 {
            if (crc & 0x8000_0000) != 0 {
                crc = (crc << 1) ^ 0x04C1_1DB7;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// Pure Rust SHA-256 implementation (zero external dependencies)
pub fn sha256_digest(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5,
        0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
        0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc,
        0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
        0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5,
        0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }

        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut h_val = h[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h_val.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h_val = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(h_val);
    }

    let mut out = [0u8; 32];
    for (i, val) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&val.to_be_bytes());
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryBlockDescriptor {
    pub block_id: u8,
    pub start_addr: u32,
    pub end_addr: u32,
    pub target_addr: u32,
    pub length: usize,
}

#[derive(Debug)]
pub struct ConvertedFirmware {
    pub blocks: Vec<(MemoryBlockDescriptor, Vec<u8>)>,
    pub ap_crc: u32,
    pub core_version: u32,
    pub protocol_version: u32,
    pub mp_version: u32,
    pub fw_version: u32,
    pub panel_width: u16,
    pub panel_height: u16,
}

pub fn convert_intel_hex(hex_str: &str) -> Result<ConvertedFirmware, String> {
    let mut block_descs: Vec<MemoryBlockDescriptor> = Vec::new();
    let mut b0_targets: Vec<(u8, u32)> = Vec::new();
    let mut ext_addr: u32 = 0;
    
    // Virtual sparse memory map up to 128KB (0x20000)
    let mut memory = vec![None; 0x20000];

    for (line_idx, raw_line) in hex_str.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if !line.starts_with(':') {
            return Err(format!("Line {}: missing leading ':'", line_idx + 1));
        }

        let hex_bytes = hex_decode(&line[1..])
            .map_err(|e| format!("Line {}: invalid hex ({})", line_idx + 1, e))?;

        if hex_bytes.len() < 5 {
            return Err(format!("Line {}: record too short", line_idx + 1));
        }

        // Validate checksum: sum of all bytes modulo 256 must be 0
        let sum: u8 = hex_bytes.iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
        if sum != 0 {
            return Err(format!("Line {}: checksum mismatch (sum = {:#02X})", line_idx + 1, sum));
        }

        let length = hex_bytes[0] as usize;
        let addr = ((hex_bytes[1] as u32) << 8) | (hex_bytes[2] as u32);
        let rtype = hex_bytes[3];
        let payload = &hex_bytes[4..4 + length];

        if payload.len() != length {
            return Err(format!("Line {}: payload length mismatch", line_idx + 1));
        }

        match rtype {
            0x00 => {
                // Data Record
                let full_addr = ext_addr + addr;
                for (offset, &byte) in payload.iter().enumerate() {
                    let target = (full_addr as usize) + offset;
                    if target >= memory.len() {
                        return Err(format!("Line {}: target address {:#06X} out of bounds", line_idx + 1, target));
                    }
                    if memory[target].is_some() {
                        return Err(format!("Line {}: duplicate write to address {:#06X}", line_idx + 1, target));
                    }
                    memory[target] = Some(byte);
                }
            }
            0x01 => {
                // End of File Record
                break;
            }
            0x02 => {
                // Extended Segment Address Record
                if length != 2 {
                    return Err(format!("Line {}: invalid rtype 0x02 length {}", line_idx + 1, length));
                }
                let seg = ((payload[0] as u32) << 8) | (payload[1] as u32);
                ext_addr = seg << 4;
            }
            0x04 => {
                // Extended Linear Address Record
                if length != 2 {
                    return Err(format!("Line {}: invalid rtype 0x04 length {}", line_idx + 1, length));
                }
                let lin = ((payload[0] as u32) << 8) | (payload[1] as u32);
                ext_addr = lin << 16;
            }
            0x03 => {
                // Start Segment Address Record (specifies execution start address / CS:IP)
            }
            0xAF => {
                // Custom Ilitek Block Descriptor: [start: 3 bytes][end: 3 bytes][block_id: 1 byte]
                if length != 7 {
                    return Err(format!("Line {}: invalid 0xAF record length {}", line_idx + 1, length));
                }
                let start = ((payload[0] as u32) << 16) | ((payload[1] as u32) << 8) | (payload[2] as u32);
                let end = ((payload[3] as u32) << 16) | ((payload[4] as u32) << 8) | (payload[5] as u32);
                let block_id = payload[6];

                if end < start {
                    return Err(format!("Line {}: invalid block range {:#06X}..{:#06X}", line_idx + 1, start, end));
                }
                let block_len = (end - start + 1) as usize;
                block_descs.push(MemoryBlockDescriptor {
                    block_id,
                    start_addr: start,
                    end_addr: end,
                    target_addr: start,
                    length: block_len,
                });
            }
            0xB0 => {
                // Custom Ilitek Target Configuration Descriptor: [target_addr: 3 bytes BE][block_id: 1 byte]
                // Verified against stock ilitek_tddi_fw_hex_convert (`:040000B002087002D0` -> Block 2 DLM 0x020870,
                // `:040000B002067003D1` -> Block 3 TUNING DLM 0x020670).
                if length != 4 {
                    return Err(format!("Line {}: invalid 0xB0 record length {}", line_idx + 1, length));
                }
                let target_addr = ((payload[0] as u32) << 16) | ((payload[1] as u32) << 8) | (payload[2] as u32);
                let block_id = payload[3];
                b0_targets.push((block_id, target_addr));
            }
            other => {
                return Err(format!("Line {}: unsupported record type {:#02X}", line_idx + 1, other));
            }
        }
    }

    // Verify block descriptors
    if block_descs.len() != 4 {
        return Err(format!("Expected 4 block descriptors, found {}", block_descs.len()));
    }

    // Apply Tag 0xB0 target IRAM/DLM relocations (matched by block_id)
    for (bid, tgt) in &b0_targets {
        let mut matched = false;
        for desc in &mut block_descs {
            if desc.block_id == *bid {
                desc.target_addr = *tgt;
                matched = true;
            }
        }
        if !matched {
            return Err(format!("0xB0 relocation references unknown block_id {}", bid));
        }
    }

    // Verify non-overlapping source HEX regions AND non-overlapping target IRAM/DLM regions
    for i in 0..block_descs.len() {
        for j in (i + 1)..block_descs.len() {
            let b1 = &block_descs[i];
            let b2 = &block_descs[j];
            if !(b1.end_addr < b2.start_addr || b2.end_addr < b1.start_addr) {
                return Err(format!("Overlapping HEX blocks detected: Block {} ({:#06X}..{:#06X}) and Block {} ({:#06X}..{:#06X})",
                    b1.block_id, b1.start_addr, b1.end_addr, b2.block_id, b2.start_addr, b2.end_addr));
            }
            let b1_tgt_end = b1.target_addr + (b1.length as u32) - 1;
            let b2_tgt_end = b2.target_addr + (b2.length as u32) - 1;
            if !(b1_tgt_end < b2.target_addr || b2_tgt_end < b1.target_addr) {
                return Err(format!("Overlapping target blocks detected: Block {} ({:#06X}..{:#06X}) and Block {} ({:#06X}..{:#06X})",
                    b1.block_id, b1.target_addr, b1_tgt_end, b2.block_id, b2.target_addr, b2_tgt_end));
            }
        }
    }

    // Extract payloads for each block strictly from its designated address range
    let mut total_payload_bytes = 0;
    let mut blocks = Vec::new();

    for desc in &block_descs {
        let mut block_bytes = Vec::with_capacity(desc.length);
        for addr in desc.start_addr..=desc.end_addr {
            let b = memory[addr as usize].ok_or_else(|| {
                format!("Uninitialized byte in declared block {} at address {:#06X}", desc.block_id, addr)
            })?;
            block_bytes.push(b);
        }
        total_payload_bytes += block_bytes.len();
        blocks.push((desc.clone(), block_bytes));
    }

    if total_payload_bytes != EXPECTED_TOTAL_PAYLOAD {
        return Err(format!("Total payload size mismatch: expected {} bytes, got {}", EXPECTED_TOTAL_PAYLOAD, total_payload_bytes));
    }

    // Verify Block 1 AP CRC (calculation len: 0x13FFC = 81916 bytes)
    let block1 = &blocks[0].1;
    if block1.len() < 0x14000 {
        return Err(format!("Block 1 size smaller than 0x14000: {}", block1.len()));
    }
    let ap_code = &block1[0..0x13FFC];
    let computed_crc = crc32_mpeg2(ap_code);
    let stored_crc = u32::from_be_bytes(block1[0x13FFC..0x14000].try_into().unwrap());

    if computed_crc != EXPECTED_AP_CRC {
        return Err(format!("Computed AP CRC mismatch: {:#08X} != expected {:#08X}", computed_crc, EXPECTED_AP_CRC));
    }
    if stored_crc != EXPECTED_AP_CRC {
        return Err(format!("Stored AP CRC mismatch: {:#08X} != expected {:#08X}", stored_crc, EXPECTED_AP_CRC));
    }

    // Extract embedded metadata
    let panel_width = u16::from_le_bytes(memory[0x13FC0..0x13FC2].iter().map(|b| b.unwrap()).collect::<Vec<_>>().try_into().unwrap());
    let panel_height = u16::from_le_bytes(memory[0x13FC2..0x13FC4].iter().map(|b| b.unwrap()).collect::<Vec<_>>().try_into().unwrap());
    let fw_version = u32::from_be_bytes(memory[0x13FE0..0x13FE4].iter().map(|b| b.unwrap()).collect::<Vec<_>>().try_into().unwrap());
    let mp_version = u32::from_be_bytes(memory[0x1CFE0..0x1CFE4].iter().map(|b| b.unwrap()).collect::<Vec<_>>().try_into().unwrap());
    let core_version = u32::from_be_bytes(memory[0x1CFF4..0x1CFF8].iter().map(|b| b.unwrap()).collect::<Vec<_>>().try_into().unwrap());
    let protocol_version = u32::from_be_bytes(memory[0x1CFF8..0x1CFFC].iter().map(|b| b.unwrap()).collect::<Vec<_>>().try_into().unwrap());

    Ok(ConvertedFirmware {
        blocks,
        ap_crc: computed_crc,
        core_version,
        protocol_version,
        mp_version,
        fw_version,
        panel_width,
        panel_height,
    })
}

fn hex_decode(s: &str) -> Result<Vec<u8>, String> {
    if s.len() % 2 != 0 {
        return Err("Odd length hex string".into());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

fn main() {
    let src_path = Path::new("tools/hanoip_assets/FW_ILITEK_TDDI_TM.bin");
    println!("Step 1: Reading stock firmware from {:?}...", src_path);
    let mut file = File::open(src_path).expect("Failed to open source firmware");
    let mut contents = String::new();
    file.read_to_string(&mut contents).expect("Failed to read firmware");

    println!("  Read {} bytes.", contents.len());
    assert_eq!(contents.len(), EXPECTED_SRC_SIZE, "Firmware size mismatch");

    println!("Step 2: Validating SHA-256 of source asset...");
    let digest = sha256_digest(contents.as_bytes());
    let hex_digest: String = digest.iter().map(|b| format!("{:02x}", b)).collect();
    println!("  Computed SHA-256: {}", hex_digest);
    assert_eq!(hex_digest, EXPECTED_SHA256, "Cryptographic hash mismatch");
    println!("  ✓ SHA-256 matches verified ground truth!");

    println!("Step 3: Parsing Intel HEX records and block descriptors...");
    let fw = convert_intel_hex(&contents).expect("Conversion failed");

    println!("  ✓ Parsed 4 non-overlapping blocks:");
    for (desc, data) in &fw.blocks {
        println!("    Block {}: hex={:#08X}..{:#08X} -> target={:#08X}..{:#08X}, len={} bytes (CRC={:#010X})",
            desc.block_id, desc.start_addr, desc.end_addr,
            desc.target_addr, desc.target_addr + (data.len() as u32) - 1,
            data.len(), crc32_mpeg2(&data[..data.len() - 4]));
    }

    println!("Step 4: Validating firmware metadata and AP CRC...");
    println!("  Panel resolution: {}x{}", fw.panel_width, fw.panel_height);
    println!("  Firmware version: {:#08X}", fw.fw_version);
    println!("  Core version:     {:#08X}", fw.core_version);
    println!("  Protocol version: {:#08X}", fw.protocol_version);
    println!("  MP version:       {:#08X}", fw.mp_version);
    println!("  AP CRC-32/MPEG-2: {:#08X} (Expected: {:#08X})", fw.ap_crc, EXPECTED_AP_CRC);

    assert_eq!(fw.panel_width, 1080);
    assert_eq!(fw.panel_height, 2460);
    assert_eq!(fw.core_version, 0x01040608);
    assert_eq!(fw.protocol_version, 0x05060000);
    assert_eq!(fw.ap_crc, EXPECTED_AP_CRC);
    println!("  ✓ All metadata assertions passed!");

    println!("Step 5: Emitting deterministic blocked binary container...");
    // Serialization format:
    // Header (32 bytes):
    //   [0..8]   Magic: b"ILIFWBLK"
    //   [8..12]  Version: 1u32
    //   [12..16] Total Payload Len: 127488u32
    //   [16..20] AP CRC: 0xFEA9BCBDu32
    //   [20..24] Num Blocks: 4u32
    //   [24..28] Core Version: 0x01040608u32
    //   [28..32] Protocol Version: 0x05060000u32
    // Descriptors (4 * 16 bytes = 64 bytes):
    //   Each: [block_id: u32][target_addr: u32][length: u32][data_offset: u32]
    // Payload (127,488 bytes):
    //   Contiguous block data matching descriptors
    let out_bin_path = Path::new("tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin");
    let mut out_file = File::create(out_bin_path).expect("Failed to create output file");

    let mut header = [0u8; 32];
    header[0..8].copy_from_slice(b"ILIFWBLK");
    header[8..12].copy_from_slice(&1u32.to_le_bytes());
    header[12..16].copy_from_slice(&(EXPECTED_TOTAL_PAYLOAD as u32).to_le_bytes());
    header[16..20].copy_from_slice(&EXPECTED_AP_CRC.to_le_bytes());
    header[20..24].copy_from_slice(&(fw.blocks.len() as u32).to_le_bytes());
    header[24..28].copy_from_slice(&fw.core_version.to_le_bytes());
    header[28..32].copy_from_slice(&fw.protocol_version.to_le_bytes());
    out_file.write_all(&header).expect("Failed to write header");

    let mut cur_offset = 0u32;
    for (desc, data) in &fw.blocks {
        let mut desc_bytes = [0u8; 16];
        desc_bytes[0..4].copy_from_slice(&(desc.block_id as u32).to_le_bytes());
        desc_bytes[4..8].copy_from_slice(&desc.target_addr.to_le_bytes());
        desc_bytes[8..12].copy_from_slice(&(data.len() as u32).to_le_bytes());
        desc_bytes[12..16].copy_from_slice(&cur_offset.to_le_bytes());
        out_file.write_all(&desc_bytes).expect("Failed to write block descriptor");
        cur_offset += data.len() as u32;
    }

    for (_, data) in &fw.blocks {
        out_file.write_all(data).expect("Failed to write block data");
    }

    println!("  ✓ Generated {:?} ({} bytes).", out_bin_path, 32 + 64 + EXPECTED_TOTAL_PAYLOAD);

    let out_rs_path = Path::new("kernel/src/hal/touch/firmware_asset.rs");
    if out_rs_path.parent().map_or(false, |p| p.is_dir()) {
        let mut rs_file = File::create(out_rs_path).expect("Failed to create firmware_asset.rs");
        writeln!(rs_file, "//! Automatically generated from stock FW_ILITEK_TDDI_TM.bin by tools/convert_fw.rs").unwrap();
        writeln!(rs_file, "//! Total payload: {} bytes across {} blocks. AP CRC: {:#08X}\n", EXPECTED_TOTAL_PAYLOAD, fw.blocks.len(), EXPECTED_AP_CRC).unwrap();
        writeln!(rs_file, "pub static FIRMWARE_CONTAINER_RAW: &[u8] = include_bytes!(\"../../../../tools/hanoip_assets/FW_ILITEK_TDDI_TM_BLOCKED.bin\");\n").unwrap();
        writeln!(rs_file, "pub const FIRMWARE_TOTAL_PAYLOAD: usize = {};", EXPECTED_TOTAL_PAYLOAD).unwrap();
        writeln!(rs_file, "pub const FIRMWARE_EXPECTED_CRC: u32 = {:#08X};", EXPECTED_AP_CRC).unwrap();
        writeln!(rs_file, "pub const FIRMWARE_CORE_VERSION: u32 = {:#08X};", fw.core_version).unwrap();
        writeln!(rs_file, "pub const FIRMWARE_PROTOCOL_VERSION: u32 = {:#08X};", fw.protocol_version).unwrap();
        println!("  ✓ Generated {:?}", out_rs_path);
    }
    println!("\nSUCCESS: All firmware conversion and validation tasks completed.");
}
