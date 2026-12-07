//! Shared Native Audio Service + WAV / FLAC Decoders (`A2` / `SP-91`)
//!
//! Coordinates playback focus, routing, volume/mute policy, hardware probe
//! telemetry (`audio_hanoip`), stereo 48 kHz PCM ring mixing, and real
//! lossless WAV + FLAC container/frame decoding in `#![no_std]` zero-heap Rust.

#![forbid(unsafe_code)]

use crate::sync::Spinlock;
use crate::ui::audio_service::{
    synthesize_tone_frame_s16_le, AudioClientKind, AudioCompletionEvent, AudioError,
    AudioPlaybackState, AudioServiceSnapshot, AudioServiceState, RingtoneId,
    AUDIO_RING_PCM_SAMPLES,
};
use crate::ui::settings_store::{AudioOutputRoute, AudioStreamKind, SoundMode};
use crate::hal::platform::audio_hanoip;

/// Decoded audio stream header metadata (shared by Music Player & media tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCodecKind {
    WavPcm,
    Flac,
}

impl AudioCodecKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::WavPcm => "WAV PCM",
            Self::Flac => "FLAC Lossless",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodedAudioMeta {
    pub codec: AudioCodecKind,
    pub sample_rate_hz: u32,
    pub channels: u8,
    pub bits_per_sample: u8,
    pub total_frames: u64,
    pub duration_ms: u32,
    pub stream_data_offset: usize,
    pub stream_data_len: usize,
    pub flac_min_block: u16,
    pub flac_max_block: u16,
    pub title: [u8; 48],
    pub title_len: u8,
    pub artist: [u8; 48],
    pub artist_len: u8,
}

impl DecodedAudioMeta {
    pub const fn empty(codec: AudioCodecKind) -> Self {
        Self {
            codec,
            sample_rate_hz: 0,
            channels: 0,
            bits_per_sample: 0,
            total_frames: 0,
            duration_ms: 0,
            stream_data_offset: 0,
            stream_data_len: 0,
            flac_min_block: 0,
            flac_max_block: 0,
            title: [0u8; 48],
            title_len: 0,
            artist: [0u8; 48],
            artist_len: 0,
        }
    }

    pub fn title_str(&self) -> &str {
        core::str::from_utf8(&self.title[..self.title_len as usize]).unwrap_or("Unknown Track")
    }

    pub fn artist_str(&self) -> &str {
        core::str::from_utf8(&self.artist[..self.artist_len as usize]).unwrap_or("Unknown Artist")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioDecodeError {
    Truncated,
    InvalidMagic,
    UnsupportedCodec,
    UnsupportedChannels,
    UnsupportedBitDepth,
    UnsupportedSampleRate,
    MalformedFrame,
    BufferTooSmall,
}

fn copy_ascii_meta(dst: &mut [u8; 48], src: &[u8]) -> u8 {
    let n = src.len().min(48);
    let mut out = 0usize;
    for &b in &src[..n] {
        dst[out] = if (0x20..=0x7E).contains(&b) { b } else { b'?' };
        out += 1;
    }
    out as u8
}

/// Parses a RIFF/WAVE container (`fmt ` PCM `0x0001` or `WAVE_FORMAT_EXTENSIBLE` `0xFFFE` PCM).
pub fn parse_wav_header(raw: &[u8]) -> Result<DecodedAudioMeta, AudioDecodeError> {
    if raw.len() < 44 {
        return Err(AudioDecodeError::Truncated);
    }
    if &raw[0..4] != b"RIFF" || &raw[8..12] != b"WAVE" {
        return Err(AudioDecodeError::InvalidMagic);
    }

    let mut pos = 12usize;
    let mut fmt_found = false;
    let mut meta = DecodedAudioMeta::empty(AudioCodecKind::WavPcm);

    while pos + 8 <= raw.len() {
        let id = &raw[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([raw[pos + 4], raw[pos + 5], raw[pos + 6], raw[pos + 7]]) as usize;
        let payload_start = pos + 8;
        let payload_end = payload_start.checked_add(chunk_size).ok_or(AudioDecodeError::MalformedFrame)?;
        if payload_end > raw.len() {
            return Err(AudioDecodeError::Truncated);
        }
        let payload = &raw[payload_start..payload_end];

        if id == b"fmt " {
            if payload.len() < 16 {
                return Err(AudioDecodeError::Truncated);
            }
            let fmt_tag = u16::from_le_bytes([payload[0], payload[1]]);
            let channels = u16::from_le_bytes([payload[2], payload[3]]);
            let rate = u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
            let bps = u16::from_le_bytes([payload[14], payload[15]]);

            let is_pcm = if fmt_tag == 0x0001 {
                true
            } else if fmt_tag == 0xFFFE && payload.len() >= 40 {
                // KSDATAFORMAT_SUBTYPE_PCM = {00000001-0000-0010-8000-00aa00389b71}
                &payload[24..28] == &[0x01, 0x00, 0x00, 0x00]
            } else {
                false
            };
            if !is_pcm {
                return Err(AudioDecodeError::UnsupportedCodec);
            }
            if channels == 0 || channels > 2 {
                return Err(AudioDecodeError::UnsupportedChannels);
            }
            if !(8_000..=192_000).contains(&rate) {
                return Err(AudioDecodeError::UnsupportedSampleRate);
            }
            if !matches!(bps, 8 | 16 | 24 | 32) {
                return Err(AudioDecodeError::UnsupportedBitDepth);
            }

            meta.channels = channels as u8;
            meta.sample_rate_hz = rate;
            meta.bits_per_sample = bps as u8;
            fmt_found = true;
        } else if id == b"data" && fmt_found {
            meta.stream_data_offset = payload_start;
            meta.stream_data_len = chunk_size;
            let bytes_per_frame = (meta.channels as usize) * ((meta.bits_per_sample as usize) / 8);
            if bytes_per_frame == 0 {
                return Err(AudioDecodeError::MalformedFrame);
            }
            let total_frames = (chunk_size / bytes_per_frame) as u64;
            meta.total_frames = total_frames;
            meta.duration_ms = ((total_frames.saturating_mul(1000)) / meta.sample_rate_hz as u64)
                .min(u32::MAX as u64) as u32;
            return Ok(meta);
        }

        // RIFF chunks are word-aligned (padded to even byte boundary)
        pos = payload_end + (chunk_size & 1);
    }

    Err(AudioDecodeError::Truncated)
}

/// Decodes PCM frames starting at `start_frame` from validated WAV data into stereo `i16` pairs.
/// Returns the number of stereo frames written (`samples_written / 2`).
pub fn decode_wav_pcm_stereo_slice(
    raw: &[u8],
    meta: &DecodedAudioMeta,
    start_frame: usize,
    out_stereo: &mut [i16],
) -> Result<usize, AudioDecodeError> {
    if meta.codec != AudioCodecKind::WavPcm || out_stereo.len() < 2 {
        return Err(AudioDecodeError::UnsupportedCodec);
    }
    let ch = meta.channels as usize;
    let bytes_per_sample = (meta.bits_per_sample as usize) / 8;
    let bpf = ch * bytes_per_sample;
    if bpf == 0 || start_frame as u64 >= meta.total_frames {
        return Ok(0);
    }
    let data = raw
        .get(meta.stream_data_offset..meta.stream_data_offset + meta.stream_data_len)
        .ok_or(AudioDecodeError::Truncated)?;
    let max_out_frames = out_stereo.len() / 2;
    let avail_frames = (meta.total_frames as usize).saturating_sub(start_frame);
    let frames = avail_frames.min(max_out_frames);

    for f in 0..frames {
        let base = (start_frame + f) * bpf;
        let left = decode_wav_sample_s16(&data[base..base + bytes_per_sample], meta.bits_per_sample);
        let right = if ch == 2 {
            decode_wav_sample_s16(&data[base + bytes_per_sample..base + bpf], meta.bits_per_sample)
        } else {
            left
        };
        out_stereo[f * 2] = left;
        out_stereo[f * 2 + 1] = right;
    }
    Ok(frames)
}

#[inline]
fn decode_wav_sample_s16(bytes: &[u8], bps: u8) -> i16 {
    match bps {
        8 => ((bytes[0] as i16) - 128) << 8,
        16 => i16::from_le_bytes([bytes[0], bytes[1]]),
        24 => i16::from_le_bytes([bytes[1], bytes[2]]),
        32 => i16::from_le_bytes([bytes[2], bytes[3]]),
        _ => 0,
    }
}

/// Parses `"fLaC"` container headers (`STREAMINFO` + optional `VORBIS_COMMENT` metadata).
pub fn parse_flac_metadata(raw: &[u8]) -> Result<DecodedAudioMeta, AudioDecodeError> {
    if raw.len() < 42 {
        return Err(AudioDecodeError::Truncated);
    }
    if &raw[0..4] != b"fLaC" {
        return Err(AudioDecodeError::InvalidMagic);
    }
    let mut pos = 4usize;
    let mut streaminfo_seen = false;
    let mut meta = DecodedAudioMeta::empty(AudioCodecKind::Flac);

    loop {
        if pos + 4 > raw.len() {
            return Err(AudioDecodeError::Truncated);
        }
        let header = raw[pos];
        let is_last = (header & 0x80) != 0;
        let block_type = header & 0x7F;
        let block_len = ((raw[pos + 1] as usize) << 16)
            | ((raw[pos + 2] as usize) << 8)
            | (raw[pos + 3] as usize);
        pos += 4;
        if pos + block_len > raw.len() {
            return Err(AudioDecodeError::Truncated);
        }
        let block = &raw[pos..pos + block_len];

        if block_type == 0 {
            // STREAMINFO (RFC 9639 Section 8.2): exact 34 bytes
            if block.len() < 34 {
                return Err(AudioDecodeError::MalformedFrame);
            }
            meta.flac_min_block = u16::from_be_bytes([block[0], block[1]]);
            meta.flac_max_block = u16::from_be_bytes([block[2], block[3]]);
            let packed = ((block[10] as u64) << 56)
                | ((block[11] as u64) << 48)
                | ((block[12] as u64) << 40)
                | ((block[13] as u64) << 32)
                | ((block[14] as u64) << 24)
                | ((block[15] as u64) << 16)
                | ((block[16] as u64) << 8)
                | (block[17] as u64);
            let sample_rate = ((packed >> 44) & 0xF_FFFF) as u32;
            let channels = (((packed >> 41) & 0x07) as u8) + 1;
            let bps = (((packed >> 36) & 0x1F) as u8) + 1;
            let total_samples = packed & 0xF_FFFF_FFFF;

            if !(8_000..=192_000).contains(&sample_rate) {
                return Err(AudioDecodeError::UnsupportedSampleRate);
            }
            if channels == 0 || channels > 2 {
                return Err(AudioDecodeError::UnsupportedChannels);
            }
            if !matches!(bps, 8 | 12 | 16 | 20 | 24) {
                return Err(AudioDecodeError::UnsupportedBitDepth);
            }

            meta.sample_rate_hz = sample_rate;
            meta.channels = channels;
            meta.bits_per_sample = bps;
            meta.total_frames = total_samples;
            meta.duration_ms = if sample_rate > 0 {
                ((total_samples.saturating_mul(1000)) / sample_rate as u64).min(u32::MAX as u64) as u32
            } else {
                0
            };
            streaminfo_seen = true;
        } else if block_type == 4 && block.len() >= 8 {
            parse_vorbis_comment_block(block, &mut meta);
        }

        pos += block_len;
        if is_last {
            break;
        }
    }

    if !streaminfo_seen {
        return Err(AudioDecodeError::MalformedFrame);
    }
    meta.stream_data_offset = pos;
    meta.stream_data_len = raw.len().saturating_sub(pos);
    Ok(meta)
}

fn parse_vorbis_comment_block(block: &[u8], meta: &mut DecodedAudioMeta) {
    let mut p = 0usize;
    if p + 4 > block.len() {
        return;
    }
    let vendor_len = u32::from_le_bytes([block[p], block[p + 1], block[p + 2], block[p + 3]]) as usize;
    p = p.saturating_add(4).saturating_add(vendor_len);
    if p + 4 > block.len() {
        return;
    }
    let count = u32::from_le_bytes([block[p], block[p + 1], block[p + 2], block[p + 3]]) as usize;
    p += 4;
    for _ in 0..count.min(32) {
        if p + 4 > block.len() {
            break;
        }
        let len = u32::from_le_bytes([block[p], block[p + 1], block[p + 2], block[p + 3]]) as usize;
        p += 4;
        if p + len > block.len() {
            break;
        }
        let kv = &block[p..p + len];
        p += len;
        if let Some(eq_pos) = kv.iter().position(|&b| b == b'=') {
            let key = &kv[..eq_pos];
            let val = &kv[eq_pos + 1..];
            if key.eq_ignore_ascii_case(b"TITLE") {
                meta.title_len = copy_ascii_meta(&mut meta.title, val);
            } else if key.eq_ignore_ascii_case(b"ARTIST") {
                meta.artist_len = copy_ascii_meta(&mut meta.artist, val);
            }
        }
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
}

impl<'a> BitReader<'a> {
    const fn new(data: &'a [u8]) -> Self {
        Self { data, bit_pos: 0 }
    }

    fn read_bits_u32(&mut self, count: usize) -> Result<u32, AudioDecodeError> {
        if count > 32 || self.bit_pos + count > self.data.len() * 8 {
            return Err(AudioDecodeError::Truncated);
        }
        let mut val = 0u32;
        for _ in 0..count {
            let byte_idx = self.bit_pos >> 3;
            let bit_in_byte = 7 - (self.bit_pos & 7);
            val = (val << 1) | (((self.data[byte_idx] >> bit_in_byte) & 1) as u32);
            self.bit_pos += 1;
        }
        Ok(val)
    }

    fn read_bits_i32(&mut self, count: usize) -> Result<i32, AudioDecodeError> {
        if count == 0 {
            return Ok(0);
        }
        let raw = self.read_bits_u32(count)?;
        let shift = 32 - count;
        Ok(((raw << shift) as i32) >> shift)
    }

    fn read_unary_zeros(&mut self) -> Result<u32, AudioDecodeError> {
        let mut zeros = 0u32;
        loop {
            if self.bit_pos >= self.data.len() * 8 {
                return Err(AudioDecodeError::Truncated);
            }
            let byte_idx = self.bit_pos >> 3;
            let bit_in_byte = 7 - (self.bit_pos & 7);
            let b = (self.data[byte_idx] >> bit_in_byte) & 1;
            self.bit_pos += 1;
            if b == 1 {
                return Ok(zeros);
            }
            zeros = zeros.saturating_add(1);
            if zeros > 65_535 {
                return Err(AudioDecodeError::MalformedFrame);
            }
        }
    }

    fn align_to_byte(&mut self) {
        let rem = self.bit_pos & 7;
        if rem != 0 {
            self.bit_pos += 8 - rem;
        }
    }

    fn bytes_consumed(&self) -> usize {
        (self.bit_pos + 7) >> 3
    }
}

fn read_utf8_varint(br: &mut BitReader<'_>) -> Result<u64, AudioDecodeError> {
    let first = br.read_bits_u32(8)? as u64;
    if (first & 0x80) == 0 {
        return Ok(first);
    }
    let leading_ones = (!((first as u8) << 0)).leading_zeros() as usize;
    if leading_ones < 2 || leading_ones > 7 {
        return Err(AudioDecodeError::MalformedFrame);
    }
    let mut val = first & ((1u64 << (8 - leading_ones)) - 1);
    for _ in 1..leading_ones {
        let cont = br.read_bits_u32(8)? as u64;
        if (cont & 0xC0) != 0x80 {
            return Err(AudioDecodeError::MalformedFrame);
        }
        val = (val << 6) | (cont & 0x3F);
    }
    Ok(val)
}

pub const MAX_FLAC_DECODE_BLOCK: usize = 512;

/// Decodes one FLAC audio frame starting at `frame_bytes` into stereo `i16` pairs.
/// Returns `(frames_decoded, bytes_consumed)` so streaming callers can walk frame by frame.
pub fn decode_flac_frame_stereo(
    frame_bytes: &[u8],
    stream_meta: &DecodedAudioMeta,
    out_stereo: &mut [i16],
) -> Result<(usize, usize), AudioDecodeError> {
    if stream_meta.codec != AudioCodecKind::Flac {
        return Err(AudioDecodeError::UnsupportedCodec);
    }
    let mut br = BitReader::new(frame_bytes);
    let sync = br.read_bits_u32(14)?;
    if sync != 0x3FFE {
        return Err(AudioDecodeError::MalformedFrame);
    }
    let _reserved = br.read_bits_u32(1)?;
    let _blocking_strategy = br.read_bits_u32(1)?;
    let bs_code = br.read_bits_u32(4)? as usize;
    let sr_code = br.read_bits_u32(4)? as usize;
    let ch_assign = br.read_bits_u32(4)? as usize;
    let bps_code = br.read_bits_u32(3)? as usize;
    let _reserved2 = br.read_bits_u32(1)?;
    let _frame_or_sample_idx = read_utf8_varint(&mut br)?;

    let block_size = match bs_code {
        1 => 192,
        2..=5 => 576 << (bs_code - 2),
        6 => (br.read_bits_u32(8)? as usize) + 1,
        7 => (br.read_bits_u32(16)? as usize) + 1,
        8..=15 => 256 << (bs_code - 8),
        _ => return Err(AudioDecodeError::MalformedFrame),
    };
    if block_size == 0 || block_size > MAX_FLAC_DECODE_BLOCK || out_stereo.len() < block_size * 2 {
        return Err(AudioDecodeError::BufferTooSmall);
    }

    let _rate_hz = match sr_code {
        0 => stream_meta.sample_rate_hz,
        1 => 88_200,
        2 => 176_400,
        3 => 192_000,
        4 => 8_000,
        5 => 16_000,
        6 => 22_050,
        7 => 24_000,
        8 => 32_000,
        9 => 44_100,
        10 => 48_000,
        11 => 96_000,
        12 => br.read_bits_u32(8)? * 1000,
        13 => br.read_bits_u32(16)?,
        14 => br.read_bits_u32(16)? * 10,
        _ => return Err(AudioDecodeError::MalformedFrame),
    };

    let channels = match ch_assign {
        0 => 1usize,
        1 | 8 | 9 | 10 => 2usize,
        _ => return Err(AudioDecodeError::UnsupportedChannels),
    };
    let frame_bps = match bps_code {
        0 => stream_meta.bits_per_sample as usize,
        1 => 8,
        2 => 12,
        4 => 16,
        5 => 20,
        6 => 24,
        _ => return Err(AudioDecodeError::UnsupportedBitDepth),
    };
    let _crc8 = br.read_bits_u32(8)?;

    let mut ch0 = [0i32; MAX_FLAC_DECODE_BLOCK];
    let mut ch1 = [0i32; MAX_FLAC_DECODE_BLOCK];

    for c in 0..channels {
        // Side channel carries 1 extra bit in Left-Side(8), Right-Side(9), and Mid-Side(10)
        let extra_side_bit = match (ch_assign, c) {
            (8, 1) | (9, 0) | (10, 1) => 1,
            _ => 0,
        };
        let sub_bps = frame_bps + extra_side_bit;
        let dst = if c == 0 { &mut ch0[..block_size] } else { &mut ch1[..block_size] };
        decode_flac_subframe(&mut br, sub_bps, block_size, dst)?;
    }

    br.align_to_byte();
    let _crc16 = br.read_bits_u32(16)?;

    // Channel decorrelation per RFC 9639 Section 9.1.4
    match ch_assign {
        0 => {
            for i in 0..block_size {
                let s = scale_flac_sample_to_i16(ch0[i], frame_bps);
                out_stereo[i * 2] = s;
                out_stereo[i * 2 + 1] = s;
            }
        }
        1 => {
            for i in 0..block_size {
                out_stereo[i * 2] = scale_flac_sample_to_i16(ch0[i], frame_bps);
                out_stereo[i * 2 + 1] = scale_flac_sample_to_i16(ch1[i], frame_bps);
            }
        }
        8 => {
            // Left-Side: L = ch0, R = L - side
            for i in 0..block_size {
                let l = ch0[i];
                let r = l.wrapping_sub(ch1[i]);
                out_stereo[i * 2] = scale_flac_sample_to_i16(l, frame_bps);
                out_stereo[i * 2 + 1] = scale_flac_sample_to_i16(r, frame_bps);
            }
        }
        9 => {
            // Right-Side: L = side + R, R = ch1
            for i in 0..block_size {
                let r = ch1[i];
                let l = ch0[i].wrapping_add(r);
                out_stereo[i * 2] = scale_flac_sample_to_i16(l, frame_bps);
                out_stereo[i * 2 + 1] = scale_flac_sample_to_i16(r, frame_bps);
            }
        }
        10 => {
            // Mid-Side: mid = (ch0 << 1) | (side & 1); L = (mid + side) >> 1; R = (mid - side) >> 1
            for i in 0..block_size {
                let side = ch1[i];
                let mid = (ch0[i] << 1) | (side & 1);
                let l = (mid.wrapping_add(side)) >> 1;
                let r = (mid.wrapping_sub(side)) >> 1;
                out_stereo[i * 2] = scale_flac_sample_to_i16(l, frame_bps);
                out_stereo[i * 2 + 1] = scale_flac_sample_to_i16(r, frame_bps);
            }
        }
        _ => return Err(AudioDecodeError::UnsupportedChannels),
    }

    Ok((block_size, br.bytes_consumed()))
}

#[inline]
fn scale_flac_sample_to_i16(s: i32, bps: usize) -> i16 {
    let shifted = if bps > 16 {
        s >> (bps - 16)
    } else if bps < 16 {
        s << (16 - bps)
    } else {
        s
    };
    shifted.clamp(i16::MIN as i32, i16::MAX as i32) as i16
}

fn decode_flac_subframe(
    br: &mut BitReader<'_>,
    bps: usize,
    block_size: usize,
    out: &mut [i32],
) -> Result<(), AudioDecodeError> {
    let zero_pad = br.read_bits_u32(1)?;
    if zero_pad != 0 {
        return Err(AudioDecodeError::MalformedFrame);
    }
    let sf_type = br.read_bits_u32(6)? as u8;
    let has_wasted = br.read_bits_u32(1)? != 0;
    let wasted_bits = if has_wasted {
        (br.read_unary_zeros()? as usize) + 1
    } else {
        0
    };
    let eff_bps = bps.saturating_sub(wasted_bits);

    match sf_type {
        0 => {
            let v = br.read_bits_i32(eff_bps)?;
            out[..block_size].fill(v);
        }
        1 => {
            for item in out[..block_size].iter_mut() {
                *item = br.read_bits_i32(eff_bps)?;
            }
        }
        8..=12 => {
            let order = (sf_type - 8) as usize;
            if order > block_size {
                return Err(AudioDecodeError::MalformedFrame);
            }
            for item in out[..order].iter_mut() {
                *item = br.read_bits_i32(eff_bps)?;
            }
            decode_flac_residual(br, block_size, order, out)?;
            for i in order..block_size {
                let pred = match order {
                    0 => 0i64,
                    1 => out[i - 1] as i64,
                    2 => 2 * (out[i - 1] as i64) - (out[i - 2] as i64),
                    3 => 3 * (out[i - 1] as i64) - 3 * (out[i - 2] as i64) + (out[i - 3] as i64),
                    4 => {
                        4 * (out[i - 1] as i64)
                            - 6 * (out[i - 2] as i64)
                            + 4 * (out[i - 3] as i64)
                            - (out[i - 4] as i64)
                    }
                    _ => 0,
                };
                out[i] = pred.wrapping_add(out[i] as i64) as i32;
            }
        }
        32..=63 => {
            let order = (sf_type - 31) as usize;
            if order > block_size || order > 32 {
                return Err(AudioDecodeError::MalformedFrame);
            }
            for item in out[..order].iter_mut() {
                *item = br.read_bits_i32(eff_bps)?;
            }
            let prec = (br.read_bits_u32(4)? as usize) + 1;
            if prec == 16 {
                return Err(AudioDecodeError::MalformedFrame);
            }
            let shift_raw = br.read_bits_i32(5)?;
            let shift = if shift_raw < 0 { 0u32 } else { shift_raw as u32 };
            let mut coeffs = [0i32; 32];
            for c in coeffs[..order].iter_mut() {
                *c = br.read_bits_i32(prec)?;
            }
            decode_flac_residual(br, block_size, order, out)?;
            for i in order..block_size {
                let mut sum = 0i64;
                for j in 0..order {
                    sum += (coeffs[j] as i64) * (out[i - 1 - j] as i64);
                }
                let pred = sum >> shift;
                out[i] = pred.wrapping_add(out[i] as i64) as i32;
            }
        }
        _ => return Err(AudioDecodeError::UnsupportedCodec),
    }

    if wasted_bits > 0 {
        for sample in out[..block_size].iter_mut() {
            *sample <<= wasted_bits;
        }
    }
    Ok(())
}

fn decode_flac_residual(
    br: &mut BitReader<'_>,
    block_size: usize,
    predictor_order: usize,
    out: &mut [i32],
) -> Result<(), AudioDecodeError> {
    let method = br.read_bits_u32(2)?;
    let (param_bits, esc_param) = match method {
        0 => (4usize, 15u32),
        1 => (5usize, 31u32),
        _ => return Err(AudioDecodeError::UnsupportedCodec),
    };
    let partition_order = br.read_bits_u32(4)? as usize;
    let partitions = 1usize << partition_order;
    if block_size % partitions != 0 || (block_size >> partition_order) < predictor_order {
        return Err(AudioDecodeError::MalformedFrame);
    }

    let mut idx = predictor_order;
    for part in 0..partitions {
        let count = if part == 0 {
            (block_size >> partition_order) - predictor_order
        } else {
            block_size >> partition_order
        };
        let rice_param = br.read_bits_u32(param_bits)?;
        if rice_param == esc_param {
            let unencoded_bps = br.read_bits_u32(5)? as usize;
            for _ in 0..count {
                out[idx] = if unencoded_bps == 0 {
                    0
                } else {
                    br.read_bits_i32(unencoded_bps)?
                };
                idx += 1;
            }
        } else {
            let rp = rice_param as usize;
            for _ in 0..count {
                let q = br.read_unary_zeros()?;
                let r = if rp > 0 { br.read_bits_u32(rp)? } else { 0 };
                let u = (q << rp) | r;
                // Folded unsigned Rice integer -> signed (zigzag: even => n>>1, odd => -(n>>1)-1)
                let signed = if (u & 1) == 0 {
                    (u >> 1) as i32
                } else {
                    -((u >> 1) as i32) - 1
                };
                out[idx] = signed;
                idx += 1;
            }
        }
    }
    Ok(())
}

static AUDIO_STATE: Spinlock<AudioServiceState> = Spinlock::new(AudioServiceState::new());

pub fn sync_policy(
    sound_mode: SoundMode,
    media_vol: u8,
    ring_vol: u8,
    alarm_vol: u8,
    preferred_route: AudioOutputRoute,
    bt_connected: bool,
) {
    let hw = audio_hanoip::status();
    {
        let mut st = AUDIO_STATE.lock();
        st.update_hardware_probe(
            hw.aw882xx_chip_id,
            hw.fsa4480_dev_id,
            hw.wired_headset_present,
            bt_connected,
            hw.adsp_fw_present,
            hw.adsp_apr_ready,
        );
        st.sync_policy(sound_mode, media_vol, ring_vol, alarm_vol, preferred_route);
    }
    let muted = sound_mode != SoundMode::Sound;
    let _ = audio_hanoip::apply_aw882xx_volume(media_vol, muted);
}

pub fn probe_hardware_and_sync(
    sound_mode: SoundMode,
    media_vol: u8,
    ring_vol: u8,
    alarm_vol: u8,
    preferred_route: AudioOutputRoute,
    bt_connected: bool,
) -> AudioServiceSnapshot {
    let hw = audio_hanoip::probe_and_init_audio();
    {
        let mut st = AUDIO_STATE.lock();
        st.update_hardware_probe(
            hw.aw882xx_chip_id,
            hw.fsa4480_dev_id,
            hw.wired_headset_present,
            bt_connected,
            hw.adsp_fw_present,
            hw.adsp_apr_ready,
        );
        st.sync_policy(sound_mode, media_vol, ring_vol, alarm_vol, preferred_route);
    }
    snapshot()
}

pub fn request_chime(
    client: AudioClientKind,
    stream: AudioStreamKind,
    ringtone: RingtoneId,
    now_ms: u64,
    duration_override_ms: Option<u32>,
) -> Result<u32, AudioError> {
    let dur = duration_override_ms.unwrap_or_else(|| ringtone.tone_params().2);
    let (id, gain_pct, hw_path) = {
        let mut st = AUDIO_STATE.lock();
        let id = st.request_playback(client, stream, Some(ringtone), now_ms, dur)?;
        let gain = st.effective_gain_pct(client, stream);
        (id, gain, st.hw_path)
    };
    let mut frame = [0i16; AUDIO_RING_PCM_SAMPLES];
    let frames = synthesize_tone_frame_s16_le(ringtone, 0, 48_000, gain_pct, &mut frame);
    let mixed = audio_hanoip::submit_stereo_pcm(&frame[..frames * 2]) as u64;
    let mut st = AUDIO_STATE.lock();
    st.pcm_frames_mixed = st.pcm_frames_mixed.saturating_add(mixed);
    if !hw_path.is_pcm_ready() {
        st.last_error = Some(AudioError::HardwareUnavailable);
    }
    Ok(id)
}

pub fn submit_music_stereo_pcm(
    samples_stereo: &[i16],
    now_ms: u64,
) -> Result<u64, AudioError> {
    let (active_client, gain_pct) = {
        let mut st = AUDIO_STATE.lock();
        if st.active_session().map(|s| s.client) != Some(AudioClientKind::MusicPlayer) {
            st.request_playback(AudioClientKind::MusicPlayer, AudioStreamKind::Media, None, now_ms, 0)?;
        }
        (
            st.active_session().map(|s| s.client),
            st.effective_gain_pct(AudioClientKind::MusicPlayer, AudioStreamKind::Media),
        )
    };
    let _ = active_client;
    let mut scaled = [0i16; AUDIO_RING_PCM_SAMPLES];
    let n = (samples_stereo.len() & !1).min(AUDIO_RING_PCM_SAMPLES);
    for i in 0..n {
        scaled[i] = ((samples_stereo[i] as i32 * gain_pct as i32) / 100)
            .clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    }
    let mixed = audio_hanoip::submit_stereo_pcm(&scaled[..n]) as u64;
    let mut st = AUDIO_STATE.lock();
    st.pcm_frames_mixed = st.pcm_frames_mixed.saturating_add(mixed);
    Ok(mixed)
}

pub fn stop_session(session_id: u32, completed_normally: bool) -> Result<(), AudioError> {
    let res = AUDIO_STATE.lock().stop_session(session_id, completed_normally);
    if AUDIO_STATE.lock().active_session().is_none() {
        audio_hanoip::silence_pcm_ring();
    }
    res
}

pub fn stop_client(client: AudioClientKind) {
    AUDIO_STATE.lock().stop_client(client);
    if AUDIO_STATE.lock().active_session().is_none() {
        audio_hanoip::silence_pcm_ring();
    }
}

pub fn tick(now_ms: u64) -> Option<AudioCompletionEvent> {
    let active_ringtone = {
        let st = AUDIO_STATE.lock();
        st.active_session().and_then(|s| {
            if s.state == AudioPlaybackState::Playing {
                s.ringtone.map(|rt| {
                    let phase = now_ms.saturating_sub(s.started_ms) * 48;
                    let gain = st.effective_gain_pct(s.client, s.stream);
                    (rt, phase, gain)
                })
            } else {
                None
            }
        })
    };

    if let Some((rt, phase, gain)) = active_ringtone {
        let mut frame = [0i16; AUDIO_RING_PCM_SAMPLES];
        let frames = synthesize_tone_frame_s16_le(rt, phase, 48_000, gain, &mut frame);
        let mixed = audio_hanoip::submit_stereo_pcm(&frame[..frames * 2]) as u64;
        let mut st = AUDIO_STATE.lock();
        st.pcm_frames_mixed = st.pcm_frames_mixed.saturating_add(mixed);
    }

    let ev = AUDIO_STATE.lock().tick(now_ms);
    if AUDIO_STATE.lock().active_session().is_none() {
        audio_hanoip::silence_pcm_ring();
    }
    ev
}

pub fn snapshot() -> AudioServiceSnapshot {
    let st = AUDIO_STATE.lock();
    st.snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_pcm_16bit_stereo_header_and_samples_decode() {
        // Minimal 44-byte RIFF/WAVE header + 2 stereo 16-bit PCM frames (8 bytes)
        let mut wav = [0u8; 52];
        wav[0..4].copy_from_slice(b"RIFF");
        wav[4..8].copy_from_slice(&(44u32).to_le_bytes());
        wav[8..12].copy_from_slice(b"WAVE");
        wav[12..16].copy_from_slice(b"fmt ");
        wav[16..20].copy_from_slice(&(16u32).to_le_bytes());
        wav[20..22].copy_from_slice(&(1u16).to_le_bytes()); // PCM
        wav[22..24].copy_from_slice(&(2u16).to_le_bytes()); // 2 ch
        wav[24..28].copy_from_slice(&(48_000u32).to_le_bytes());
        wav[28..32].copy_from_slice(&(192_000u32).to_le_bytes());
        wav[32..34].copy_from_slice(&(4u16).to_le_bytes());
        wav[34..36].copy_from_slice(&(16u16).to_le_bytes());
        wav[36..40].copy_from_slice(b"data");
        wav[40..44].copy_from_slice(&(8u32).to_le_bytes());
        wav[44..46].copy_from_slice(&1234i16.to_le_bytes());
        wav[46..48].copy_from_slice(&(-5678i16).to_le_bytes());
        wav[48..50].copy_from_slice(&20_000i16.to_le_bytes());
        wav[50..52].copy_from_slice(&(-20_000i16).to_le_bytes());

        let meta = parse_wav_header(&wav).expect("valid wav");
        assert_eq!(meta.sample_rate_hz, 48_000);
        assert_eq!(meta.channels, 2);
        assert_eq!(meta.bits_per_sample, 16);
        assert_eq!(meta.total_frames, 2);

        let mut out = [0i16; 8];
        let frames = decode_wav_pcm_stereo_slice(&wav, &meta, 0, &mut out).unwrap();
        assert_eq!(frames, 2);
        assert_eq!(&out[0..4], &[1234, -5678, 20_000, -20_000]);
    }

    #[test]
    fn flac_streaminfo_and_constant_fixed_frame_decode() {
        // Construct real fLaC STREAMINFO (34 bytes, is_last=1) + CONSTANT stereo frame (blocksize=192)
        let mut flac = [0u8; 64];
        flac[0..4].copy_from_slice(b"fLaC");
        flac[4] = 0x80; // is_last=1, type=0 (STREAMINFO)
        flac[5] = 0;
        flac[6] = 0;
        flac[7] = 34;
        flac[8..10].copy_from_slice(&192u16.to_be_bytes());
        flac[10..12].copy_from_slice(&192u16.to_be_bytes());
        // Packed 64b at offset 18: 44100 Hz (20b) | (2-1)=1 (3b) | (16-1)=15 (5b) | total=192 (36b)
        let packed: u64 = (44_100u64 << 44) | (1u64 << 41) | (15u64 << 36) | 192u64;
        flac[18..26].copy_from_slice(&packed.to_be_bytes());

        let meta = parse_flac_metadata(&flac[..42]).expect("valid flac streaminfo");
        assert_eq!(meta.sample_rate_hz, 44_100);
        assert_eq!(meta.channels, 2);
        assert_eq!(meta.bits_per_sample, 16);
        assert_eq!(meta.total_frames, 192);

        // Append a real FLAC frame: sync=0x3FFE, bs=1 (192), sr=0, ch=1 (stereo), bps=0, frame=0, crc8=0
        // Subframe0 CONSTANT = 0x1234 -> header byte: 0 (pad) | 000000 (CONST) | 0 (wasted) = 0x00, + 16b 0x1234
        // Subframe1 CONSTANT = -0x0100 (0xFF00) -> 0x00, + 16b 0xFF00 + 2-byte CRC16
        let f0 = 42usize;
        flac[f0] = 0xFF;
        flac[f0 + 1] = 0xF8;
        flac[f0 + 2] = 0x10; // bs=1 (192), sr=0
        flac[f0 + 3] = 0x10; // ch=1 (stereo), bps=0
        flac[f0 + 4] = 0x00; // frame 0 UTF8
        flac[f0 + 5] = 0x00; // crc8 placeholder
        flac[f0 + 6] = 0x00; // subframe 0 CONSTANT
        flac[f0 + 7] = 0x12;
        flac[f0 + 8] = 0x34;
        flac[f0 + 9] = 0x00; // subframe 1 CONSTANT
        flac[f0 + 10] = 0xFF;
        flac[f0 + 11] = 0x00;
        flac[f0 + 12] = 0x00; // crc16 hi
        flac[f0 + 13] = 0x00; // crc16 lo

        let mut stereo = [0i16; 192 * 2];
        let (decoded_frames, consumed) = decode_flac_frame_stereo(&flac[f0..56], &meta, &mut stereo).unwrap();
        assert_eq!(decoded_frames, 192);
        assert_eq!(consumed, 14);
        assert_eq!(stereo[0], 0x1234);
        assert_eq!(stereo[1], -0x0100);
        assert_eq!(stereo[382], 0x1234);
        assert_eq!(stereo[383], -0x0100);
    }

    #[test]
    fn flac_fixed_order1_and_rice_residual_decodes() {
        // Test FIXED order=1, blocksize=4 (bs code 6 -> explicit 4-1=3, wait use bs_code=1=192? No, custom bs=4 via bs=6!)
        // Pack bits cleanly for: mono, 16-bit, bs=6 (val 3 -> 4 samples), sr=10 (48kHz), ch=0, frame=0, crc8=0
        // Subframe: 0 | 001001 (FIXED order=1 -> sf_type=9) | 0 -> header byte = 0x12
        // Warmup sample0 = 100 (0x0064)
        // Residual: method=0 (00), part_order=0 (0000), rice_param=0 (0000) -> unary 0s then 1 bit for each of 3 samples:
        // Let's encode zigzag residuals [+1, -1, +2] => unsigned [2, 1, 4]:
        //   u=2 -> unary 2 zeros + '1' = 001
        //   u=1 -> unary 1 zero + '1'  = 01
        //   u=4 -> unary 4 zeros + '1' = 00001
        // With order=1 predictor (p[i]=s[i-1]):
        //   s[0]=100, s[1]=101, s[2]=100, s[3]=102
        let meta = DecodedAudioMeta {
            codec: AudioCodecKind::Flac,
            sample_rate_hz: 48_000,
            channels: 1,
            bits_per_sample: 16,
            total_frames: 4,
            duration_ms: 0,
            stream_data_offset: 0,
            stream_data_len: 0,
            flac_min_block: 4,
            flac_max_block: 4,
            title: [0; 48],
            title_len: 0,
            artist: [0; 48],
            artist_len: 0,
        };
        // Bitstream assembly:
        // Header: 0xFF, 0xF8, 0x6A, 0x00, 0x00, 0x03 (bs_8=3 -> 4), 0x00 (crc8)
        // Subframe: 0x12 (FIXED order=1), 0x00, 0x64 (s0=100)
        // Residual bits: method(00) part(0000) rice_p(0000) + 001 + 01 + 00001 = 10 + 10 = 20 bits -> 0x00, 0x0A, 0x88 (aligned? 00000000_00001010_0001xxxx)
        // Bits count: 0000_0000_00 (10 zeros) + 001 (13) + 01 (15) + 00001 (20) = bytes:
        // byte0: 0000_0000 = 0x00
        // byte1: 0000_1010 = 0x0A (bits 8..15: 00 + 001 + 01 + 0)
        // byte2: 0001_0000 = 0x10 (bits 16..19: 0001 + 4 pad zeros)
        // + 2-byte CRC16 (0x00, 0x00)
        let frame = [
            0xFF, 0xF8, 0x6A, 0x00, 0x00, 0x03, 0x00,
            0x12, 0x00, 0x64,
            0x00, 0x0A, 0x10,
            0x00, 0x00,
        ];
        let mut out = [0i16; 8];
        let (frames, _) = decode_flac_frame_stereo(&frame, &meta, &mut out).unwrap();
        assert_eq!(frames, 4);
        assert_eq!(out, [100, 100, 101, 101, 100, 100, 102, 102]);
    }
}
