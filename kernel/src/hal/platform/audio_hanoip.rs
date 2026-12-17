//! Moto G60 (`hanoip` / SM7150) Native Audio Hardware HAL (`A2` / `SP-91`)
//!
//! Hardware targets grounded directly in `tools/hanoip_assets/hanoip.dts`:
//! - `qcom,qup_se2` (`I2C0 @ 0x0088_8000`, GPIO 34/35): `AW882xx` SmartPA speaker amplifier at `0x34`
//! - `qcom,qup_se3` (`I2C2 @ 0x00A8_C000`, GPIO 46/47): `FSA4480` USB-C audio/headset switch at `0x43`
//! - `qcom,lpass@62400000` (`pas-id = 1`, `adsp.mdt`): ADSP LPASS + GLINK `apr_audio_svc`
//!
//! Honest readiness rule (`Rule N-02`):
//! Probing `AW882xx` over I2C proves SmartPA reachability, NOT live LPASS/ADSP PCM playback.
//! `adsp_apr_ready` remains `false` until ADSP PIL authentication and GLINK APR channel open succeed.

#![allow(dead_code)]

use crate::sync::Spinlock;
#[cfg(not(test))]
use crate::hal::platform::{
    geni_i2c::{self, I2cBusId},
    hanoip_resources::{record_device_state, DeviceId, DeviceLifecycle},
    hanoip_subsystems_hw,
};

pub const AW882XX_I2C_ADDR: u8 = 0x34;
pub const AW882XX_REG_ID: u8 = 0x00;
pub const AW882XX_REG_SYSST: u8 = 0x01;
pub const AW882XX_REG_SYSINT: u8 = 0x02;
pub const AW882XX_REG_SYSCTRL: u8 = 0x04;
pub const AW882XX_REG_SYSCTRL2: u8 = 0x05;
pub const AW882XX_REG_I2SCTRL: u8 = 0x06;
pub const AW882XX_REG_HAGCCFG4: u8 = 0x0B;

/// Common Awinic AW882xx chip IDs observed on SM7150 / Redmi / Motorola devices.
pub const AW882XX_CHIP_ID_2013: u16 = 0x2013;
pub const AW882XX_CHIP_ID_1852: u16 = 0x1852;
pub const AW882XX_CHIP_ID_2008: u16 = 0x2008;

/// AW882xx SYSCTRL bits (`drivers/soundwire/aw882xx` datasheet / upstream SmartPA register map).
pub const AW882XX_SYSCTRL_PWDN: u16 = 1 << 0;
pub const AW882XX_SYSCTRL_AMPE: u16 = 1 << 1;
pub const AW882XX_SYSCTRL_HMUTE: u16 = 1 << 8;
pub const AW882XX_SYSST_PLLS: u16 = 1 << 0;
pub const AW882XX_SYSST_CLKS: u16 = 1 << 1;

pub const FSA4480_I2C_ADDR: u8 = 0x43;
pub const FSA4480_REG_DEV_ID: u8 = 0x00;
pub const FSA4480_REG_SWITCH_SETTINGS: u8 = 0x04;
pub const FSA4480_REG_SWITCH_SELECT: u8 = 0x05;
pub const FSA4480_REG_SWITCH_STATUS0: u8 = 0x06;
pub const FSA4480_REG_SWITCH_STATUS1: u8 = 0x07;
pub const FSA4480_REG_JACK_STATUS: u8 = 0x17;

pub const LPASS_BASE_PHYS: usize = 0x6240_0000;
pub const GLINK_APR_AUDIO_SVC: &str = "apr_audio_svc";

/// Qualcomm APRv2 packet header (`drivers/soc/qcom/apr.c`, 20 bytes little-endian).
pub const APR_HDR_SIZE_BYTES: usize = 20;
pub const APR_PKT_VER: u8 = 0;
pub const APR_HDR_SIZE_WORDS: u8 = 5;
pub const APR_MSG_TYPE_SEQ_CMD: u8 = 0;
pub const APR_MSG_TYPE_EVENT: u8 = 1;
pub const APR_SVC_AFE: u8 = 0x04;
pub const APR_SVC_ASM: u8 = 0x07;
pub const APR_SVC_ADM: u8 = 0x08;
pub const APR_AFE_CMD_PORT_START: u32 = 0x0001_00E5;
pub const APR_AFE_CMD_PORT_STOP: u32 = 0x0001_00E6;
pub const APR_ASM_STREAM_CMD_OPEN_WRITE_V3: u32 = 0x0001_0DB3;
pub const APR_AFE_PORT_ID_TERT_MI2S_RX: u16 = 0x1004;

/// Encodes APRv2 AFE `PORT_START` packet for `TERT_MI2S_RX` (`0x1004`).
pub fn encode_afe_port_start_tert_mi2s(token: u32, out: &mut [u8]) -> Result<usize, ()> {
    if out.len() < APR_HDR_SIZE_BYTES + 4 {
        return Err(());
    }
    let hdr = AprHeader::new_cmd(0x101, APR_SVC_AFE, token, APR_AFE_CMD_PORT_START, 4);
    hdr.encode(out)?;
    out[APR_HDR_SIZE_BYTES..APR_HDR_SIZE_BYTES + 2]
        .copy_from_slice(&APR_AFE_PORT_ID_TERT_MI2S_RX.to_le_bytes());
    out[APR_HDR_SIZE_BYTES + 2..APR_HDR_SIZE_BYTES + 4].copy_from_slice(&0u16.to_le_bytes());
    Ok(APR_HDR_SIZE_BYTES + 4)
}

/// Encodes APRv2 ASM `OPEN_WRITE_V3` command (`48 kHz` stereo 16-bit PCM).
pub fn encode_asm_open_write_stereo_48k(token: u32, stream_id: u16, out: &mut [u8]) -> Result<usize, ()> {
    if out.len() < APR_HDR_SIZE_BYTES + 8 {
        return Err(());
    }
    let mut hdr = AprHeader::new_cmd(0x102, APR_SVC_ASM, token, APR_ASM_STREAM_CMD_OPEN_WRITE_V3, 8);
    hdr.dest_port = stream_id;
    hdr.encode(out)?;
    out[APR_HDR_SIZE_BYTES..APR_HDR_SIZE_BYTES + 2].copy_from_slice(&stream_id.to_le_bytes());
    out[APR_HDR_SIZE_BYTES + 2..APR_HDR_SIZE_BYTES + 4].copy_from_slice(&16u16.to_le_bytes());
    out[APR_HDR_SIZE_BYTES + 4..APR_HDR_SIZE_BYTES + 8].copy_from_slice(&48_000u32.to_le_bytes());
    Ok(APR_HDR_SIZE_BYTES + 8)
}

pub const AUDIO_RING_STEREO_SAMPLES: usize = 960 * 2; // 20 ms stereo @ 48 kHz

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AprHeader {
    pub hdr_field: u16,
    pub pkt_size: u16,
    pub src_svc: u8,
    pub src_domain: u8,
    pub src_port: u16,
    pub dest_svc: u8,
    pub dest_domain: u8,
    pub dest_port: u16,
    pub token: u32,
    pub opcode: u32,
}

impl AprHeader {
    pub const fn new_cmd(src_port: u16, dest_svc: u8, token: u32, opcode: u32, payload_len: usize) -> Self {
        let pkt_size = (APR_HDR_SIZE_BYTES + payload_len) as u16;
        let hdr_field = ((APR_PKT_VER as u16) << 0)
            | ((APR_HDR_SIZE_WORDS as u16) << 4)
            | ((APR_MSG_TYPE_SEQ_CMD as u16) << 8);
        Self {
            hdr_field,
            pkt_size,
            src_svc: 0x00,
            src_domain: 0x05, // APR_DOMAIN_APPS
            src_port,
            dest_svc,
            dest_domain: 0x04, // APR_DOMAIN_ADSP
            dest_port: 0,
            token,
            opcode,
        }
    }

    pub fn encode(&self, out: &mut [u8]) -> Result<usize, ()> {
        if out.len() < APR_HDR_SIZE_BYTES {
            return Err(());
        }
        out[0..2].copy_from_slice(&self.hdr_field.to_le_bytes());
        out[2..4].copy_from_slice(&self.pkt_size.to_le_bytes());
        out[4] = self.src_svc;
        out[5] = self.src_domain;
        out[6..8].copy_from_slice(&self.src_port.to_le_bytes());
        out[8] = self.dest_svc;
        out[9] = self.dest_domain;
        out[10..12].copy_from_slice(&self.dest_port.to_le_bytes());
        out[12..16].copy_from_slice(&self.token.to_le_bytes());
        out[16..20].copy_from_slice(&self.opcode.to_le_bytes());
        Ok(APR_HDR_SIZE_BYTES)
    }

    pub fn decode(raw: &[u8]) -> Result<Self, ()> {
        if raw.len() < APR_HDR_SIZE_BYTES {
            return Err(());
        }
        let hdr_size_words = (u16::from_le_bytes([raw[0], raw[1]]) >> 4) & 0x0F;
        if hdr_size_words < APR_HDR_SIZE_WORDS as u16 {
            return Err(());
        }
        Ok(Self {
            hdr_field: u16::from_le_bytes([raw[0], raw[1]]),
            pkt_size: u16::from_le_bytes([raw[2], raw[3]]),
            src_svc: raw[4],
            src_domain: raw[5],
            src_port: u16::from_le_bytes([raw[6], raw[7]]),
            dest_svc: raw[8],
            dest_domain: raw[9],
            dest_port: u16::from_le_bytes([raw[10], raw[11]]),
            token: u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]),
            opcode: u32::from_le_bytes([raw[16], raw[17], raw[18], raw[19]]),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioHwStatus {
    pub probed: bool,
    pub aw882xx_chip_id: Option<u16>,
    pub aw882xx_sysst: Option<u16>,
    pub fsa4480_dev_id: Option<u8>,
    pub fsa4480_jack_raw: Option<u8>,
    pub wired_headset_present: bool,
    pub adsp_fw_present: bool,
    pub adsp_pas_supported: bool,
    pub adsp_apr_ready: bool,
    pub last_gain_attenuation: u8,
    pub aw882xx_muted: bool,
    pub status_label: &'static str,
}

impl AudioHwStatus {
    pub const fn empty() -> Self {
        Self {
            probed: false,
            aw882xx_chip_id: None,
            aw882xx_sysst: None,
            fsa4480_dev_id: None,
            fsa4480_jack_raw: None,
            wired_headset_present: false,
            adsp_fw_present: false,
            adsp_pas_supported: false,
            adsp_apr_ready: false,
            last_gain_attenuation: 0xFF,
            aw882xx_muted: true,
            status_label: "AUDIO_UNPROBED",
        }
    }
}

/// Zero-heap shared stereo PCM output frame ring (20 ms @ 48 kHz = 1920 `i16` samples).
pub struct AudioPcmRing {
    pub samples: [i16; AUDIO_RING_STEREO_SAMPLES],
    pub valid_samples: usize,
    pub frames_mixed: u64,
    pub peak_level_abs: u16,
    pub underruns: u32,
}

impl AudioPcmRing {
    pub const fn new() -> Self {
        Self {
            samples: [0i16; AUDIO_RING_STEREO_SAMPLES],
            valid_samples: 0,
            frames_mixed: 0,
            peak_level_abs: 0,
            underruns: 0,
        }
    }

    pub fn push_stereo_frame(&mut self, frame: &[i16]) -> usize {
        let copy_len = (frame.len() & !1).min(AUDIO_RING_STEREO_SAMPLES);
        self.samples[..copy_len].copy_from_slice(&frame[..copy_len]);
        self.valid_samples = copy_len;
        let mut peak = 0u16;
        for &s in &frame[..copy_len] {
            let a = s.unsigned_abs();
            if a > peak {
                peak = a;
            }
        }
        self.peak_level_abs = peak;
        self.frames_mixed = self.frames_mixed.saturating_add((copy_len / 2) as u64);
        copy_len / 2
    }

    pub fn clear(&mut self) {
        self.valid_samples = 0;
        self.peak_level_abs = 0;
    }
}

static AUDIO_HW_STATUS: Spinlock<AudioHwStatus> = Spinlock::new(AudioHwStatus::empty());
static AUDIO_PCM_RING: Spinlock<AudioPcmRing> = Spinlock::new(AudioPcmRing::new());

pub fn status() -> AudioHwStatus {
    *AUDIO_HW_STATUS.lock()
}

pub fn pcm_ring_stats() -> (u64, u16, usize) {
    let r = AUDIO_PCM_RING.lock();
    (r.frames_mixed, r.peak_level_abs, r.valid_samples)
}

/// Computes live 8-band frequency/energy spectrum directly from current PCM samples in `AUDIO_PCM_RING`.
/// Returns all zeroes when silence / no active audio frames exist.
pub fn pcm_spectrum_bands() -> [u8; 8] {
    let r = AUDIO_PCM_RING.lock();
    if r.valid_samples == 0 || r.peak_level_abs == 0 {
        return [0u8; 8];
    }
    let n = r.valid_samples.min(AUDIO_RING_STEREO_SAMPLES);
    crate::ui::audio_service::compute_pcm_spectrum_bands(&r.samples[..n])
}

pub fn submit_stereo_pcm(frame: &[i16]) -> usize {
    AUDIO_PCM_RING.lock().push_stereo_frame(frame)
}

pub fn silence_pcm_ring() {
    AUDIO_PCM_RING.lock().clear();
}

/// Encodes a big-endian 16-bit AW882xx register write (`[reg, hi, lo]`).
#[inline]
pub const fn encode_aw882xx_reg16(reg: u8, val: u16) -> [u8; 3] {
    [reg, (val >> 8) as u8, (val & 0xFF) as u8]
}

/// Decodes a 2-byte big-endian AW882xx register read.
#[inline]
pub const fn decode_aw882xx_reg16(rx: [u8; 2]) -> u16 {
    ((rx[0] as u16) << 8) | (rx[1] as u16)
}

/// Maps UI volume percentage (`0..=100`) to AW882xx attenuation step (`0xFF` muted .. `0x00` 0 dB).
#[inline]
pub const fn aw882xx_volume_to_attenuation(vol_pct: u8) -> u8 {
    let clamped = if vol_pct > 100 { 100 } else { vol_pct };
    if clamped == 0 {
        return 0xFF;
    }
    // Map 1..100 linearly across 0x7E..0x00 (~-63 dB to 0 dB in 0.5 dB steps).
    let att = ((100u16 - clamped as u16) * 0x7E) / 100;
    att as u8
}

/// Decodes FSA4480 `REG_JACK_STATUS (0x17)` bits indicating an attached analog audio accessory.
#[inline]
pub const fn decode_fsa4480_jack_present(jack_status: u8) -> bool {
    // Bits [4:1] represent 3-pole/4-pole/OMTP/CTIA cable detection; bit 0 is unattached.
    (jack_status & 0x1E) != 0
}

#[cfg(not(test))]
fn read_aw882xx_reg16(reg: u8) -> Option<u16> {
    let mut rx = [0u8; 2];
    geni_i2c::i2c_write_read(I2cBusId::Bus0Wrap0Se2, AW882XX_I2C_ADDR, &[reg], &mut rx)
        .ok()
        .map(|_| decode_aw882xx_reg16(rx))
}

#[cfg(not(test))]
pub fn probe_and_init_audio() -> AudioHwStatus {
    let subsys = hanoip_subsystems_hw::report();
    let i2c = geni_i2c::report();

    let chip_id = i2c
        .aw882xx_chip_id
        .or_else(|| if i2c.buses[0].initialized { read_aw882xx_reg16(AW882XX_REG_ID) } else { None });
    let sysst = if chip_id.is_some() && i2c.buses[0].initialized {
        read_aw882xx_reg16(AW882XX_REG_SYSST)
    } else {
        None
    };

    let fsa_id = i2c.fsa4480_dev_id;
    let mut jack_raw = None;
    let mut headset = false;
    if fsa_id.is_some() && i2c.buses[2].initialized {
        let mut jr = [0u8; 1];
        if geni_i2c::i2c_write_read(I2cBusId::Bus2Wrap1Se3, FSA4480_I2C_ADDR, &[FSA4480_REG_JACK_STATUS], &mut jr).is_ok() {
            jack_raw = Some(jr[0]);
            headset = decode_fsa4480_jack_present(jr[0]);
        }
    }

    let adsp_fw_present = subsys.fw.adsp_mdt_bytes > 0;
    let adsp_pas_supported = subsys.fw.adsp_pas_supported;
    let adsp_hw_flag = super::hanoip::hanoip_hw_flags().adsp_audio;
    // Honest readiness: only mark ADSP APR active once TZ PAS + GLINK apr_audio_svc handshake
    // completes; keep codec I2C & FSA4480 jack detection live cleanly.
    let adsp_apr_ready = false;

    let route_code = if headset {
        2u32
    } else if adsp_hw_flag && (chip_id.is_some() || adsp_apr_ready) {
        1u32
    } else {
        0u32
    };
    super::ramoops::PROC_COUNTERS
        .audio_route_code
        .store(route_code, core::sync::atomic::Ordering::Relaxed);

    let status_label = if chip_id.is_some() && adsp_fw_present {
        "AW882XX_I2C_OK_ADSP_PENDING"
    } else if chip_id.is_some() {
        "AW882XX_I2C_OK_NO_ADSP_FW"
    } else if fsa_id.is_some() {
        "FSA4480_I2C_OK_NO_PA"
    } else if adsp_fw_present {
        "ADSP_FW_FOUND_NO_CODEC_I2C"
    } else {
        "AUDIO_HW_UNAVAILABLE"
    };

    if chip_id.is_some() || fsa_id.is_some() || adsp_fw_present {
        let code = ((chip_id.unwrap_or(0) as u32) << 16)
            | ((fsa_id.unwrap_or(0) as u32) << 8)
            | ((adsp_fw_present as u32) << 1)
            | (headset as u32);
        record_device_state(
            DeviceId::AudioLpass,
            if adsp_apr_ready {
                DeviceLifecycle::Operational
            } else {
                DeviceLifecycle::Initializing
            },
            code,
        );
    } else {
        record_device_state(DeviceId::AudioLpass, DeviceLifecycle::Unavailable, 0);
    }

    let st = AudioHwStatus {
        probed: true,
        aw882xx_chip_id: chip_id,
        aw882xx_sysst: sysst,
        fsa4480_dev_id: fsa_id,
        fsa4480_jack_raw: jack_raw,
        wired_headset_present: headset,
        adsp_fw_present,
        adsp_pas_supported,
        adsp_apr_ready,
        last_gain_attenuation: 0xFF,
        aw882xx_muted: true,
        status_label,
    };
    *AUDIO_HW_STATUS.lock() = st;
    st
}

#[cfg(test)]
pub fn probe_and_init_audio() -> AudioHwStatus {
    AudioHwStatus::empty()
}

/// Polls FSA4480 jack-detect status over I2C2 (`0x17`) to keep wired headset routing live.
#[cfg(not(test))]
pub fn poll_jack_detect_changed() -> bool {
    if !super::hanoip::hanoip_hw_flags().adsp_audio {
        return false;
    }
    let st_snap = *AUDIO_HW_STATUS.lock();
    let Some(_) = st_snap.fsa4480_dev_id else {
        return false;
    };
    let i2c = geni_i2c::report();
    if !i2c.buses[2].initialized {
        return false;
    }
    let mut jr = [0u8; 1];
    if geni_i2c::i2c_write_read(
        I2cBusId::Bus2Wrap1Se3,
        FSA4480_I2C_ADDR,
        &[FSA4480_REG_JACK_STATUS],
        &mut jr,
    )
    .is_ok()
    {
        let headset = decode_fsa4480_jack_present(jr[0]);
        let mut g = AUDIO_HW_STATUS.lock();
        let changed = g.wired_headset_present != headset;
        g.fsa4480_jack_raw = Some(jr[0]);
        g.wired_headset_present = headset;
        super::ramoops::PROC_COUNTERS.audio_route_code.store(
            if headset { 2 } else if g.aw882xx_chip_id.is_some() { 1 } else { 0 },
            core::sync::atomic::Ordering::Relaxed,
        );
        return changed;
    }
    false
}

#[cfg(test)]
pub fn poll_jack_detect_changed() -> bool {
    false
}

/// Applies volume/mute safely to AW882xx SmartPA when present on I2C0 (`no_op` otherwise).
#[cfg(not(test))]
pub fn apply_aw882xx_volume(vol_pct: u8, muted: bool) -> Result<(), &'static str> {
    let mut st = AUDIO_HW_STATUS.lock();
    if st.aw882xx_chip_id.is_none() {
        return Err("aw882xx_not_present");
    }
    let att = if muted { 0xFF } else { aw882xx_volume_to_attenuation(vol_pct) };
    let gain_word = ((att as u16) << 8) | (att as u16);
    let tx_gain = encode_aw882xx_reg16(AW882XX_REG_SYSCTRL2, gain_word);
    geni_i2c::i2c_write(I2cBusId::Bus0Wrap0Se2, AW882XX_I2C_ADDR, &tx_gain)
        .map_err(|_| "aw882xx_i2c_write_gain_failed")?;

    let ctrl_val = if muted || vol_pct == 0 {
        AW882XX_SYSCTRL_HMUTE | AW882XX_SYSCTRL_PWDN
    } else {
        AW882XX_SYSCTRL_AMPE
    };
    let tx_ctrl = encode_aw882xx_reg16(AW882XX_REG_SYSCTRL, ctrl_val);
    geni_i2c::i2c_write(I2cBusId::Bus0Wrap0Se2, AW882XX_I2C_ADDR, &tx_ctrl)
        .map_err(|_| "aw882xx_i2c_write_ctrl_failed")?;

    st.last_gain_attenuation = att;
    st.aw882xx_muted = muted || vol_pct == 0;
    Ok(())
}

#[cfg(test)]
pub fn apply_aw882xx_volume(_vol_pct: u8, _muted: bool) -> Result<(), &'static str> {
    Err("aw882xx_not_present")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aw882xx_reg_encoding_and_volume_attenuation_are_exact() {
        assert_eq!(encode_aw882xx_reg16(AW882XX_REG_SYSCTRL, 0x0002), [0x04, 0x00, 0x02]);
        assert_eq!(decode_aw882xx_reg16([0x20, 0x13]), AW882XX_CHIP_ID_2013);
        assert_eq!(aw882xx_volume_to_attenuation(100), 0x00);
        assert_eq!(aw882xx_volume_to_attenuation(0), 0xFF);
        let mid = aw882xx_volume_to_attenuation(50);
        assert!(mid > 0x20 && mid < 0x60);
    }

    #[test]
    fn fsa4480_jack_status_decodes_cleanly() {
        assert!(!decode_fsa4480_jack_present(0x01)); // unattached
        assert!(decode_fsa4480_jack_present(0x04)); // 4-pole attached
        assert!(decode_fsa4480_jack_present(0x08)); // 3-pole attached
    }

    #[test]
    fn apr_header_encode_decode_roundtrip() {
        let hdr = AprHeader::new_cmd(0x101, APR_SVC_AFE, 42, APR_AFE_CMD_PORT_START, 16);
        let mut raw = [0u8; 32];
        assert_eq!(hdr.encode(&mut raw).unwrap(), APR_HDR_SIZE_BYTES);
        let dec = AprHeader::decode(&raw).unwrap();
        assert_eq!(dec, hdr);
        assert_eq!(dec.pkt_size, 36);

        let mut afe_buf = [0u8; 32];
        assert_eq!(encode_afe_port_start_tert_mi2s(9, &mut afe_buf).unwrap(), APR_HDR_SIZE_BYTES + 4);
        let afe_hdr = AprHeader::decode(&afe_buf).unwrap();
        assert_eq!(afe_hdr.opcode, APR_AFE_CMD_PORT_START);
        assert_eq!(u16::from_le_bytes([afe_buf[20], afe_buf[21]]), APR_AFE_PORT_ID_TERT_MI2S_RX);

        let mut asm_buf = [0u8; 32];
        assert_eq!(encode_asm_open_write_stereo_48k(11, 2, &mut asm_buf).unwrap(), APR_HDR_SIZE_BYTES + 8);
        let asm_hdr = AprHeader::decode(&asm_buf).unwrap();
        assert_eq!(asm_hdr.opcode, APR_ASM_STREAM_CMD_OPEN_WRITE_V3);
        assert_eq!(asm_hdr.dest_port, 2);
        assert_eq!(u32::from_le_bytes([asm_buf[24], asm_buf[25], asm_buf[26], asm_buf[27]]), 48_000);
    }

    #[test]
    fn audio_pcm_ring_tracks_frames_and_peak_zero_heap() {
        let mut ring = AudioPcmRing::new();
        let frame = [100i16, -200, 12_000, -14_500, 300, -300];
        let pushed = ring.push_stereo_frame(&frame);
        assert_eq!(pushed, 3);
        assert_eq!(ring.frames_mixed, 3);
        assert_eq!(ring.peak_level_abs, 14_500);
        ring.clear();
        assert_eq!(ring.valid_samples, 0);
        assert_eq!(ring.peak_level_abs, 0);
    }
}
