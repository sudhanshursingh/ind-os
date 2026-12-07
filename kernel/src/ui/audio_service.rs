//! Shared Native Audio Service State, Focus Coordination, Routing & Chime Synthesizer (`A2` / `SP-91`)
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero heap allocation (`INV-COMP-002`).
//! Shared by Music Player, Clock Alarms, Notifications, Phone/In-Call, Camera shutter,
//! Settings -> Sound & Audio, and Quick Panel controls.

#![forbid(unsafe_code)]

use crate::ui::settings_store::{AudioOutputRoute, AudioPcmRingSpec, AudioStreamKind, SoundMode};

pub const MAX_AUDIO_SESSIONS: usize = 6;
pub const AUDIO_RING_PCM_SAMPLES: usize = 960 * 2; // 20 ms stereo @ 48 kHz

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AudioFocusPriority {
    Ambient = 0,
    Media = 1,
    Notification = 2,
    Ring = 3,
    Alarm = 4,
    VoiceCall = 5,
}

impl AudioFocusPriority {
    pub const fn from_stream(stream: AudioStreamKind) -> Self {
        match stream {
            AudioStreamKind::Media => Self::Media,
            AudioStreamKind::Ring => Self::Ring,
            AudioStreamKind::Alarm => Self::Alarm,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioClientKind {
    MusicPlayer,
    ClockAlarm,
    ClockTimer,
    NotificationAlert,
    PhoneCall,
    CameraShutter,
    SystemTest,
}

impl AudioClientKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::MusicPlayer => "Music",
            Self::ClockAlarm => "Alarm",
            Self::ClockTimer => "Timer",
            Self::NotificationAlert => "Notification",
            Self::PhoneCall => "Phone",
            Self::CameraShutter => "Camera",
            Self::SystemTest => "System",
        }
    }

    pub const fn default_stream(self) -> AudioStreamKind {
        match self {
            Self::MusicPlayer | Self::CameraShutter | Self::SystemTest => AudioStreamKind::Media,
            Self::ClockAlarm | Self::ClockTimer => AudioStreamKind::Alarm,
            Self::NotificationAlert | Self::PhoneCall => AudioStreamKind::Ring,
        }
    }

    pub const fn priority(self) -> AudioFocusPriority {
        match self {
            Self::MusicPlayer => AudioFocusPriority::Media,
            Self::CameraShutter | Self::SystemTest | Self::NotificationAlert => {
                AudioFocusPriority::Notification
            }
            Self::ClockTimer | Self::ClockAlarm => AudioFocusPriority::Alarm,
            Self::PhoneCall => AudioFocusPriority::VoiceCall,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioPlaybackState {
    Idle = 0,
    Playing = 1,
    Paused = 2,
    Completed = 3,
    Error = 4,
}

impl AudioPlaybackState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Playing => "Playing",
            Self::Paused => "Paused",
            Self::Completed => "Completed",
            Self::Error => "Error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioHardwarePath {
    Unavailable,
    CodecProbedAdspPending,
    SpeakerPcmReady,
    HeadsetPcmReady,
    BluetoothA2dpReady,
}

impl AudioHardwarePath {
    pub const fn is_pcm_ready(self) -> bool {
        matches!(
            self,
            Self::SpeakerPcmReady | Self::HeadsetPcmReady | Self::BluetoothA2dpReady
        )
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Unavailable => "Unavailable (No Audio Driver)",
            Self::CodecProbedAdspPending => "Audio hardware initializing",
            Self::SpeakerPcmReady => "Phone Speaker Active",
            Self::HeadsetPcmReady => "Wired / USB-C Audio Active",
            Self::BluetoothA2dpReady => "Bluetooth Audio Active",
        }
    }

    /// Friendly consumer label shown on the Music player without exposing internal driver probes.
    pub const fn consumer_label(self) -> &'static str {
        match self {
            Self::Unavailable | Self::CodecProbedAdspPending => "On-Device Mixer",
            Self::SpeakerPcmReady => "Phone Speaker",
            Self::HeadsetPcmReady => "Wired Headphones",
            Self::BluetoothA2dpReady => "Bluetooth Audio",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioError {
    MutedBySoundPolicy,
    HardwareUnavailable,
    FocusPreempted,
    UnsupportedFormat,
    InvalidPcmFrame,
    SessionNotFound,
    TooManySessions,
}

impl AudioError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::MutedBySoundPolicy => "Audio muted by Silent/Vibrate mode",
            Self::HardwareUnavailable => "Audio hardware DSP/codec not yet ready",
            Self::FocusPreempted => "Preempted by higher-priority audio session",
            Self::UnsupportedFormat => "Unsupported audio codec/container format",
            Self::InvalidPcmFrame => "Malformed PCM frame buffer",
            Self::SessionNotFound => "Audio session not found",
            Self::TooManySessions => "Audio session table full",
        }
    }
}

/// Built-in deterministic system & alarm ringtones rendered as 48 kHz PCM tones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingtoneId {
    AuroraChime = 0,
    SaffronPulse = 1,
    MidnightBell = 2,
    GentleDawn = 3,
    AlertBeep = 4,
    ShutterClick = 5,
}

impl RingtoneId {
    pub const ALL_ALARM: [Self; 4] = [
        Self::AuroraChime,
        Self::SaffronPulse,
        Self::MidnightBell,
        Self::GentleDawn,
    ];

    pub const fn from_code(v: u8) -> Self {
        match v {
            1 => Self::SaffronPulse,
            2 => Self::MidnightBell,
            3 => Self::GentleDawn,
            4 => Self::AlertBeep,
            5 => Self::ShutterClick,
            _ => Self::AuroraChime,
        }
    }

    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn next_alarm(self) -> Self {
        match self {
            Self::AuroraChime => Self::SaffronPulse,
            Self::SaffronPulse => Self::MidnightBell,
            Self::MidnightBell => Self::GentleDawn,
            _ => Self::AuroraChime,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::AuroraChime => "Aurora Chime",
            Self::SaffronPulse => "Saffron Pulse",
            Self::MidnightBell => "Midnight Bell",
            Self::GentleDawn => "Gentle Dawn",
            Self::AlertBeep => "Alert Beep",
            Self::ShutterClick => "Shutter Click",
        }
    }

    /// Primary and harmonic frequency (Hz) + default burst duration (ms).
    pub const fn tone_params(self) -> (u32, u32, u32) {
        match self {
            Self::AuroraChime => (523, 659, 1200),  // C5 + E5
            Self::SaffronPulse => (587, 880, 1000), // D5 + A5
            Self::MidnightBell => (440, 660, 1400), // A4 + E5
            Self::GentleDawn => (392, 523, 1500),   // G4 + C5
            Self::AlertBeep => (784, 1046, 450),    // G5 + C6
            Self::ShutterClick => (1400, 700, 45),  // Short transient
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioSession {
    pub active: bool,
    pub id: u32,
    pub client: AudioClientKind,
    pub stream: AudioStreamKind,
    pub priority: AudioFocusPriority,
    pub state: AudioPlaybackState,
    pub ducked: bool,
    pub paused_by_focus: bool,
    pub ringtone: Option<RingtoneId>,
    pub started_ms: u64,
    pub duration_ms: u32,
}

impl AudioSession {
    pub const fn empty() -> Self {
        Self {
            active: false,
            id: 0,
            client: AudioClientKind::SystemTest,
            stream: AudioStreamKind::Media,
            priority: AudioFocusPriority::Media,
            state: AudioPlaybackState::Idle,
            ducked: false,
            paused_by_focus: false,
            ringtone: None,
            started_ms: 0,
            duration_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioCompletionEvent {
    pub session_id: u32,
    pub client: AudioClientKind,
    pub completed_normally: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioServiceSnapshot {
    pub hw_path: AudioHardwarePath,
    pub playback_state: AudioPlaybackState,
    pub active_client: Option<AudioClientKind>,
    pub active_route: AudioOutputRoute,
    pub sound_mode: SoundMode,
    pub master_muted: bool,
    pub media_vol: u8,
    pub ring_vol: u8,
    pub alarm_vol: u8,
    pub wired_headset_present: bool,
    pub bt_a2dp_connected: bool,
    pub aw882xx_chip_id: Option<u16>,
    pub fsa4480_dev_id: Option<u8>,
    pub adsp_fw_present: bool,
    pub adsp_apr_ready: bool,
    pub pcm_frames_mixed: u64,
    pub completion_count: u32,
    pub last_error: Option<AudioError>,
    pub status_label: &'static str,
}

impl AudioServiceSnapshot {
    pub const fn empty() -> Self {
        Self {
            hw_path: AudioHardwarePath::Unavailable,
            playback_state: AudioPlaybackState::Idle,
            active_client: None,
            active_route: AudioOutputRoute::Speaker,
            sound_mode: SoundMode::Sound,
            master_muted: false,
            media_vol: 70,
            ring_vol: 80,
            alarm_vol: 85,
            wired_headset_present: false,
            bt_a2dp_connected: false,
            aw882xx_chip_id: None,
            fsa4480_dev_id: None,
            adsp_fw_present: false,
            adsp_apr_ready: false,
            pcm_frames_mixed: 0,
            completion_count: 0,
            last_error: None,
            status_label: "UNPROBED (HOST)",
        }
    }
}

/// Shared native audio coordinator (`no_std`, zero heap, pure state & focus coordination).
pub struct AudioServiceState {
    sessions: [AudioSession; MAX_AUDIO_SESSIONS],
    next_session_id: u32,
    focus_owner_id: Option<u32>,
    pub hw_path: AudioHardwarePath,
    pub active_route: AudioOutputRoute,
    pub sound_mode: SoundMode,
    pub master_muted: bool,
    pub stream_volumes: [u8; 3], // Media, Ring, Alarm
    pub wired_headset_present: bool,
    pub bt_a2dp_connected: bool,
    pub aw882xx_chip_id: Option<u16>,
    pub fsa4480_dev_id: Option<u8>,
    pub adsp_fw_present: bool,
    pub adsp_apr_ready: bool,
    pub pcm_spec: AudioPcmRingSpec,
    pub pcm_frames_mixed: u64,
    pub completion_count: u32,
    pub last_completion: Option<AudioCompletionEvent>,
    pub last_error: Option<AudioError>,
}

impl AudioServiceState {
    pub const fn new() -> Self {
        Self {
            sessions: [AudioSession::empty(); MAX_AUDIO_SESSIONS],
            next_session_id: 1,
            focus_owner_id: None,
            hw_path: AudioHardwarePath::Unavailable,
            active_route: AudioOutputRoute::Speaker,
            sound_mode: SoundMode::Sound,
            master_muted: false,
            stream_volumes: [70, 80, 85],
            wired_headset_present: false,
            bt_a2dp_connected: false,
            aw882xx_chip_id: None,
            fsa4480_dev_id: None,
            adsp_fw_present: false,
            adsp_apr_ready: false,
            pcm_spec: AudioPcmRingSpec::CANONICAL_48K,
            pcm_frames_mixed: 0,
            completion_count: 0,
            last_completion: None,
            last_error: None,
        }
    }

    pub fn sync_policy(
        &mut self,
        sound_mode: SoundMode,
        media_vol: u8,
        ring_vol: u8,
        alarm_vol: u8,
        preferred_route: AudioOutputRoute,
    ) {
        self.sound_mode = sound_mode;
        self.stream_volumes = [
            media_vol.min(100),
            ring_vol.min(100),
            alarm_vol.min(100),
        ];
        self.master_muted = sound_mode != SoundMode::Sound;
        self.active_route = self.resolve_effective_route(preferred_route);
        self.recompute_hw_path();
    }

    pub fn update_hardware_probe(
        &mut self,
        aw882xx_chip_id: Option<u16>,
        fsa4480_dev_id: Option<u8>,
        wired_headset_present: bool,
        bt_a2dp_connected: bool,
        adsp_fw_present: bool,
        adsp_apr_ready: bool,
    ) {
        self.aw882xx_chip_id = aw882xx_chip_id;
        self.fsa4480_dev_id = fsa4480_dev_id;
        self.wired_headset_present = wired_headset_present;
        self.bt_a2dp_connected = bt_a2dp_connected;
        self.adsp_fw_present = adsp_fw_present;
        self.adsp_apr_ready = adsp_apr_ready;
        self.recompute_hw_path();
    }

    fn recompute_hw_path(&mut self) {
        self.hw_path = if self.adsp_apr_ready {
            if self.bt_a2dp_connected && self.active_route == AudioOutputRoute::BluetoothA2dp {
                AudioHardwarePath::BluetoothA2dpReady
            } else if self.wired_headset_present && self.active_route == AudioOutputRoute::WiredHeadset {
                AudioHardwarePath::HeadsetPcmReady
            } else {
                AudioHardwarePath::SpeakerPcmReady
            }
        } else if self.aw882xx_chip_id.is_some() || self.fsa4480_dev_id.is_some() || self.adsp_fw_present {
            AudioHardwarePath::CodecProbedAdspPending
        } else {
            AudioHardwarePath::Unavailable
        };
    }

    pub const fn resolve_effective_route(&self, preferred: AudioOutputRoute) -> AudioOutputRoute {
        match preferred {
            AudioOutputRoute::BluetoothA2dp if !self.bt_a2dp_connected => {
                if self.wired_headset_present {
                    AudioOutputRoute::WiredHeadset
                } else {
                    AudioOutputRoute::Speaker
                }
            }
            AudioOutputRoute::WiredHeadset if !self.wired_headset_present => {
                AudioOutputRoute::Speaker
            }
            other => other,
        }
    }

    #[inline]
    pub const fn stream_volume(&self, stream: AudioStreamKind) -> u8 {
        match stream {
            AudioStreamKind::Media => self.stream_volumes[0],
            AudioStreamKind::Ring => self.stream_volumes[1],
            AudioStreamKind::Alarm => self.stream_volumes[2],
        }
    }

    pub fn effective_gain_pct(&self, client: AudioClientKind, stream: AudioStreamKind) -> u8 {
        // Critical alarms bypass Silent mode only if alarm volume > 0 and user didn't zero it;
        // notifications/media obey Silent/Vibrate and master mute strictly.
        if self.master_muted && !matches!(client, AudioClientKind::ClockAlarm | AudioClientKind::PhoneCall) {
            return 0;
        }
        let base = self.stream_volume(stream);
        if let Some(fid) = self.focus_owner_id {
            if let Some(s) = self.sessions.iter().find(|s| s.active && s.id == fid) {
                if s.ducked {
                    return base / 3;
                }
            }
        }
        base
    }

    pub fn request_playback(
        &mut self,
        client: AudioClientKind,
        stream: AudioStreamKind,
        ringtone: Option<RingtoneId>,
        now_ms: u64,
        duration_ms: u32,
    ) -> Result<u32, AudioError> {
        if self.sound_mode != SoundMode::Sound
            && !matches!(client, AudioClientKind::ClockAlarm | AudioClientKind::PhoneCall)
        {
            self.last_error = Some(AudioError::MutedBySoundPolicy);
            return Err(AudioError::MutedBySoundPolicy);
        }

        let prio = client.priority();
        if let Some(cur_fid) = self.focus_owner_id {
            if let Some(cur_prio) = self
                .sessions
                .iter()
                .find(|s| s.active && s.id == cur_fid && s.state == AudioPlaybackState::Playing)
                .map(|s| s.priority)
            {
                if prio < cur_prio {
                    self.last_error = Some(AudioError::FocusPreempted);
                    return Err(AudioError::FocusPreempted);
                }
            }
        }

        // Reuse existing slot for the same client if already open, else allocate free slot.
        let slot_idx = if let Some(idx) = self
            .sessions
            .iter()
            .position(|s| s.active && s.client == client)
        {
            idx
        } else if let Some(idx) = self.sessions.iter().position(|s| !s.active) {
            idx
        } else {
            self.last_error = Some(AudioError::TooManySessions);
            return Err(AudioError::TooManySessions);
        };

        let sid = self.next_session_id;
        self.next_session_id = self.next_session_id.saturating_add(1);

        // Preempt or duck lower-priority active sessions.
        for (i, sess) in self.sessions.iter_mut().enumerate() {
            if i == slot_idx || !sess.active || sess.state != AudioPlaybackState::Playing {
                continue;
            }
            if sess.priority <= prio {
                if prio == AudioFocusPriority::Notification
                    && sess.priority == AudioFocusPriority::Media
                {
                    sess.ducked = true;
                } else {
                    sess.state = AudioPlaybackState::Paused;
                    sess.paused_by_focus = true;
                }
            }
        }

        self.sessions[slot_idx] = AudioSession {
            active: true,
            id: sid,
            client,
            stream,
            priority: prio,
            state: AudioPlaybackState::Playing,
            ducked: false,
            paused_by_focus: false,
            ringtone,
            started_ms: now_ms,
            duration_ms,
        };
        self.focus_owner_id = Some(sid);
        self.last_error = None;
        Ok(sid)
    }

    pub fn pause_session(&mut self, session_id: u32) -> Result<(), AudioError> {
        let s = self
            .sessions
            .iter_mut()
            .find(|s| s.active && s.id == session_id)
            .ok_or(AudioError::SessionNotFound)?;
        if s.state == AudioPlaybackState::Playing {
            s.state = AudioPlaybackState::Paused;
            s.paused_by_focus = false;
        }
        Ok(())
    }

    pub fn resume_session(&mut self, session_id: u32, now_ms: u64) -> Result<(), AudioError> {
        let s = self
            .sessions
            .iter_mut()
            .find(|s| s.active && s.id == session_id)
            .ok_or(AudioError::SessionNotFound)?;
        s.state = AudioPlaybackState::Playing;
        s.paused_by_focus = false;
        s.ducked = false;
        s.started_ms = now_ms;
        self.focus_owner_id = Some(session_id);
        Ok(())
    }

    pub fn stop_session(
        &mut self,
        session_id: u32,
        completed_normally: bool,
    ) -> Result<(), AudioError> {
        let pos = self
            .sessions
            .iter()
            .position(|s| s.active && s.id == session_id)
            .ok_or(AudioError::SessionNotFound)?;
        let client = self.sessions[pos].client;
        self.sessions[pos] = AudioSession::empty();
        if completed_normally {
            self.completion_count = self.completion_count.saturating_add(1);
            self.last_completion = Some(AudioCompletionEvent {
                session_id,
                client,
                completed_normally: true,
            });
        }
        if self.focus_owner_id == Some(session_id) {
            self.restore_next_focus_owner();
        }
        Ok(())
    }

    pub fn stop_client(&mut self, client: AudioClientKind) {
        let mut released_focus = false;
        for s in self.sessions.iter_mut() {
            if s.active && s.client == client {
                if self.focus_owner_id == Some(s.id) {
                    released_focus = true;
                }
                *s = AudioSession::empty();
            }
        }
        if released_focus {
            self.restore_next_focus_owner();
        }
    }

    fn restore_next_focus_owner(&mut self) {
        let mut best: Option<(usize, AudioFocusPriority, u32)> = None;
        for (i, s) in self.sessions.iter().enumerate() {
            if s.active && (s.state == AudioPlaybackState::Playing || s.paused_by_focus) {
                if best.map_or(true, |(_, bp, _)| s.priority > bp) {
                    best = Some((i, s.priority, s.id));
                }
            }
        }
        if let Some((idx, _, bid)) = best {
            self.sessions[idx].ducked = false;
            if self.sessions[idx].paused_by_focus {
                self.sessions[idx].paused_by_focus = false;
                self.sessions[idx].state = AudioPlaybackState::Playing;
            }
            self.focus_owner_id = Some(bid);
        } else {
            self.focus_owner_id = None;
        }
    }

    /// Advances finite burst sessions (e.g. alert beep, shutter click, timed chime) and returns
    /// any newly completed event.
    pub fn tick(&mut self, now_ms: u64) -> Option<AudioCompletionEvent> {
        let mut finished_id: Option<u32> = None;
        for s in self.sessions.iter() {
            if s.active
                && s.state == AudioPlaybackState::Playing
                && s.duration_ms > 0
                && now_ms.saturating_sub(s.started_ms) >= s.duration_ms as u64
            {
                finished_id = Some(s.id);
                break;
            }
        }
        if let Some(fid) = finished_id {
            let _ = self.stop_session(fid, true);
            return self.last_completion;
        }
        None
    }

    pub fn active_session(&self) -> Option<&AudioSession> {
        let fid = self.focus_owner_id?;
        self.sessions.iter().find(|s| s.active && s.id == fid)
    }

    pub fn snapshot(&self) -> AudioServiceSnapshot {
        let active = self.active_session();
        let playback_state = match active {
            Some(s) => s.state,
            None if self.last_error.is_some() => AudioPlaybackState::Error,
            None if self.completion_count > 0 => AudioPlaybackState::Completed,
            None => AudioPlaybackState::Idle,
        };
        AudioServiceSnapshot {
            hw_path: self.hw_path,
            playback_state,
            active_client: active.map(|s| s.client),
            active_route: self.active_route,
            sound_mode: self.sound_mode,
            master_muted: self.master_muted,
            media_vol: self.stream_volumes[0],
            ring_vol: self.stream_volumes[1],
            alarm_vol: self.stream_volumes[2],
            wired_headset_present: self.wired_headset_present,
            bt_a2dp_connected: self.bt_a2dp_connected,
            aw882xx_chip_id: self.aw882xx_chip_id,
            fsa4480_dev_id: self.fsa4480_dev_id,
            adsp_fw_present: self.adsp_fw_present,
            adsp_apr_ready: self.adsp_apr_ready,
            pcm_frames_mixed: self.pcm_frames_mixed,
            completion_count: self.completion_count,
            last_error: self.last_error,
            status_label: self.hw_path.label(),
        }
    }
}

/// Pure integer triangle/sine-approximated stereo 16-bit PCM tone synthesis (`48 kHz`, zero float/alloc).
pub fn synthesize_tone_frame_s16_le(
    tone: RingtoneId,
    sample_offset: u64,
    sample_rate_hz: u32,
    gain_pct: u8,
    out_stereo: &mut [i16],
) -> usize {
    if sample_rate_hz == 0 || out_stereo.len() < 2 {
        return 0;
    }
    let (f1, f2, _) = tone.tone_params();
    let gain = (gain_pct.min(100) as i32) * 180; // max ~18000 peak (< 32767 headroom)
    let frames = out_stereo.len() / 2;
    for i in 0..frames {
        let idx = sample_offset.saturating_add(i as u64);
        let sample = if gain == 0 {
            0i16
        } else {
            let p1 = ((idx * f1 as u64) % sample_rate_hz as u64) * 4 / sample_rate_hz as u64;
            let p2 = ((idx * f2 as u64) % sample_rate_hz as u64) * 4 / sample_rate_hz as u64;
            let tri1 = match p1 {
                0 => 1,
                1 | 2 => -1,
                _ => 1,
            };
            let tri2 = match p2 {
                0 | 1 => 1,
                _ => -1,
            };
            (((tri1 * 2 + tri2) * gain) / 3).clamp(-32_000, 32_000) as i16
        };
        out_stereo[i * 2] = sample;
        out_stereo[i * 2 + 1] = sample;
    }
    frames
}

/// Computes 8 normalized spectral energy bands (`0..=100`) directly from mixed stereo PCM samples
/// using an 8-point sequency-ordered Walsh-Hadamard transform (pure integer DSP, zero heap).
/// Returns `[0; 8]` when input is empty or silent so paused/stopped playback rests cleanly.
pub fn compute_pcm_spectrum_bands(samples_stereo: &[i16]) -> [u8; 8] {
    let stereo_pairs = samples_stereo.len() / 2;
    if stereo_pairs < 8 {
        return [0u8; 8];
    }
    let blocks = (stereo_pairs / 8).min(48);
    let mut accum = [0u64; 8];
    let mut peak = 0i32;

    for b in 0..blocks {
        let base = b * 16;
        let mut x = [0i32; 8];
        for i in 0..8 {
            let l = samples_stereo[base + i * 2] as i32;
            let r = samples_stereo[base + i * 2 + 1] as i32;
            let m = (l + r) >> 1;
            let am = if m < 0 { -m } else { m };
            if am > peak {
                peak = am;
            }
            x[i] = m;
        }
        // Stage 1: 4 pairs
        let a0 = x[0] + x[1];
        let a1 = x[0] - x[1];
        let a2 = x[2] + x[3];
        let a3 = x[2] - x[3];
        let a4 = x[4] + x[5];
        let a5 = x[4] - x[5];
        let a6 = x[6] + x[7];
        let a7 = x[6] - x[7];
        // Stage 2
        let b0 = a0 + a2;
        let b1 = a1 + a3;
        let b2 = a0 - a2;
        let b3 = a1 - a3;
        let b4 = a4 + a6;
        let b5 = a5 + a7;
        let b6 = a4 - a6;
        let b7 = a5 - a7;
        // Stage 3 -> sequency order (low to high zero-crossings: 0,4,2,6,1,5,3,7 in WHT indexing)
        let w = [
            b0 + b4,
            b0 - b4,
            b2 - b6,
            b2 + b6,
            b3 + b7,
            b3 - b7,
            b1 - b5,
            b1 + b5,
        ];
        // Map Hadamard sequencies cleanly from bass (0) -> treble (7)
        let seq = [w[0], w[4], w[6], w[2], w[3], w[7], w[5], w[1]];
        for (band, &val) in seq.iter().enumerate() {
            let av = if val < 0 { -val } else { val } as u64;
            accum[band] += av >> 3;
        }
    }

    if peak == 0 {
        return [0u8; 8];
    }
    let mut out = [0u8; 8];
    let denom = blocks as u64;
    for i in 0..8 {
        let avg = accum[i] / denom;
        // Mild logarithmic-like integer boost so soft musical harmonics remain expressive
        let pct = ((avg * 100) / 8500).min(100) as u8;
        out[i] = if avg > 24 { pct.max(8) } else { 0 };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_focus_preempts_and_restores_media_session() {
        let mut svc = AudioServiceState::new();
        svc.sync_policy(SoundMode::Sound, 75, 80, 90, AudioOutputRoute::Speaker);

        let music_id = svc
            .request_playback(AudioClientKind::MusicPlayer, AudioStreamKind::Media, None, 100, 0)
            .expect("music start");
        assert_eq!(svc.active_session().unwrap().id, music_id);

        // Notification ducks music rather than stopping it
        let notif_id = svc
            .request_playback(
                AudioClientKind::NotificationAlert,
                AudioStreamKind::Ring,
                Some(RingtoneId::AlertBeep),
                200,
                450,
            )
            .expect("notif start");
        assert_eq!(svc.active_session().unwrap().id, notif_id);
        let completed = svc.tick(700).expect("notif completion");
        assert_eq!(completed.session_id, notif_id);
        assert_eq!(svc.active_session().unwrap().id, music_id);
        assert_eq!(svc.active_session().unwrap().state, AudioPlaybackState::Playing);

        // Alarm preempts and pauses music, then restores it on dismiss
        let alarm_id = svc
            .request_playback(
                AudioClientKind::ClockAlarm,
                AudioStreamKind::Alarm,
                Some(RingtoneId::AuroraChime),
                800,
                0,
            )
            .expect("alarm start");
        assert_eq!(svc.active_session().unwrap().id, alarm_id);
        svc.stop_session(alarm_id, true).unwrap();
        assert_eq!(svc.active_session().unwrap().id, music_id);
        assert_eq!(svc.active_session().unwrap().state, AudioPlaybackState::Playing);
    }

    #[test]
    fn silent_mode_blocks_media_and_allows_critical_alarm() {
        let mut svc = AudioServiceState::new();
        svc.sync_policy(SoundMode::Silent, 70, 80, 90, AudioOutputRoute::Speaker);

        assert_eq!(
            svc.request_playback(AudioClientKind::MusicPlayer, AudioStreamKind::Media, None, 10, 0),
            Err(AudioError::MutedBySoundPolicy)
        );
        assert!(svc
            .request_playback(
                AudioClientKind::ClockAlarm,
                AudioStreamKind::Alarm,
                Some(RingtoneId::SaffronPulse),
                20,
                0,
            )
            .is_ok());
    }

    #[test]
    fn routing_falls_back_honestly_when_headset_or_bt_disconnected() {
        let mut svc = AudioServiceState::new();
        svc.update_hardware_probe(Some(0x2013), Some(0x09), false, false, true, false);
        svc.sync_policy(SoundMode::Sound, 60, 70, 80, AudioOutputRoute::WiredHeadset);
        assert_eq!(svc.active_route, AudioOutputRoute::Speaker);
        assert_eq!(svc.hw_path, AudioHardwarePath::CodecProbedAdspPending);

        svc.update_hardware_probe(Some(0x2013), Some(0x09), true, false, true, true);
        svc.sync_policy(SoundMode::Sound, 60, 70, 80, AudioOutputRoute::WiredHeadset);
        assert_eq!(svc.active_route, AudioOutputRoute::WiredHeadset);
        assert_eq!(svc.hw_path, AudioHardwarePath::HeadsetPcmReady);
    }

    #[test]
    fn integer_tone_synth_produces_bounded_stereo_samples() {
        let mut buf = [0i16; 128];
        let frames = synthesize_tone_frame_s16_le(RingtoneId::AuroraChime, 0, 48_000, 80, &mut buf);
        assert_eq!(frames, 64);
        assert!(buf.iter().any(|&s| s != 0));
        assert!(buf.iter().all(|&s| s.abs() <= 32_000));
    }
}
