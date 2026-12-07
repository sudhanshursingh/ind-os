//! Native Music Player State, Playlist/Track Library & Persistence (`C1`)
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero heap allocation (`INV-COMP-002`).
//! Integrates with shared `AudioService` (focus preemption, Silent/Vibrate policy,
//! speaker/headset/BT routing), IndFS media scanning, Lock Screen & Quick Settings transport.

#![forbid(unsafe_code)]

use crate::ui::app_runtime::{seal_ui_block, verify_ui_block, UI_BLOCK_HDR_LEN};

pub const MAX_MUSIC_TRACKS: usize = 8;
pub const MUSIC_BLOCK_BYTES: usize = 4096;
pub const MUSIC_MAGIC: [u8; 4] = *b"IMUS";
pub const MUSIC_FORMAT_VER: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackFormat {
    SynthReference = 0,
    WavPcm = 1,
    FlacLossless = 2,
}

impl TrackFormat {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            1 => Self::WavPcm,
            2 => Self::FlacLossless,
            _ => Self::SynthReference,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::SynthReference => "PCM Synth",
            Self::WavPcm => "WAV PCM",
            Self::FlacLossless => "FLAC Lossless",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatMode {
    Off = 0,
    RepeatAll = 1,
    RepeatOne = 2,
}

impl RepeatMode {
    pub const fn code(self) -> u8 {
        self as u8
    }

    pub const fn from_code(v: u8) -> Self {
        match v {
            1 => Self::RepeatAll,
            2 => Self::RepeatOne,
            _ => Self::Off,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::RepeatAll,
            Self::RepeatAll => Self::RepeatOne,
            Self::RepeatOne => Self::Off,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Repeat: Off",
            Self::RepeatAll => "Repeat: All",
            Self::RepeatOne => "Repeat: One",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicTab {
    NowPlaying = 0,
    Library = 1,
    Playlists = 2,
    Queue = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicPlaylistFilter {
    AllTracks = 0,
    Favorites = 1,
    IndFsMedia = 2,
}

impl MusicPlaylistFilter {
    pub const fn next(self) -> Self {
        match self {
            Self::AllTracks => Self::Favorites,
            Self::Favorites => Self::IndFsMedia,
            Self::IndFsMedia => Self::AllTracks,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::AllTracks => "All Tracks",
            Self::Favorites => "Favorites",
            Self::IndFsMedia => "IndFS Media",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MusicTrack {
    pub id: u32,
    pub active: bool,
    pub title: [u8; 32],
    pub title_len: u8,
    pub artist: [u8; 24],
    pub artist_len: u8,
    pub blob_name: [u8; 24],
    pub blob_name_len: u8,
    pub format: TrackFormat,
    pub duration_sec: u16,
    pub sample_rate_hz: u32,
    pub channels: u8,
    pub bits_per_sample: u8,
    pub favorite: bool,
    pub from_indfs: bool,
    pub base_freq_hz: u16,
}

impl MusicTrack {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            active: false,
            title: [0; 32],
            title_len: 0,
            artist: [0; 24],
            artist_len: 0,
            blob_name: [0; 24],
            blob_name_len: 0,
            format: TrackFormat::SynthReference,
            duration_sec: 0,
            sample_rate_hz: 48_000,
            channels: 2,
            bits_per_sample: 16,
            favorite: false,
            from_indfs: false,
            base_freq_hz: 440,
        }
    }

    pub const fn builtin(id: u32, title_s: &str, artist_s: &str, dur_sec: u16, freq: u16) -> Self {
        let mut t = Self::empty();
        t.id = id;
        t.active = true;
        let tb = title_s.as_bytes();
        let tl = if tb.len() > 32 { 32 } else { tb.len() };
        let mut i = 0;
        while i < tl {
            t.title[i] = tb[i];
            i += 1;
        }
        t.title_len = tl as u8;
        let ab = artist_s.as_bytes();
        let al = if ab.len() > 24 { 24 } else { ab.len() };
        let mut j = 0;
        while j < al {
            t.artist[j] = ab[j];
            j += 1;
        }
        t.artist_len = al as u8;
        t.duration_sec = dur_sec;
        t.base_freq_hz = freq;
        t
    }

    pub fn title_str(&self) -> &str {
        core::str::from_utf8(&self.title[..self.title_len as usize]).unwrap_or("Untitled")
    }

    pub fn artist_str(&self) -> &str {
        core::str::from_utf8(&self.artist[..self.artist_len as usize]).unwrap_or("Ind OS")
    }

    pub fn blob_name_str(&self) -> &str {
        core::str::from_utf8(&self.blob_name[..self.blob_name_len as usize]).unwrap_or("")
    }
}

pub struct MusicPlayerState {
    pub tab: MusicTab,
    pub playlist_filter: MusicPlaylistFilter,
    pub tracks: [MusicTrack; MAX_MUSIC_TRACKS],
    pub selected_idx: usize,
    pub is_playing: bool,
    pub is_paused: bool,
    pub position_sec: u16,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub scan_count: u32,
    pub last_error: Option<&'static str>,
    pub saved_crc32c: u32,
}

impl MusicPlayerState {
    pub const fn new() -> Self {
        let mut tracks = [MusicTrack::empty(); MAX_MUSIC_TRACKS];
        tracks[0] = MusicTrack::builtin(1, "Zero to Infinity Theme", "Ind OS Audio", 24, 440);
        tracks[1] = MusicTrack::builtin(2, "Saffron Horizon", "Ind OS Studio", 18, 523);
        tracks[2] = MusicTrack::builtin(3, "Midnight Pulse 48k", "Ind OS Synth", 20, 392);
        Self {
            tab: MusicTab::NowPlaying,
            playlist_filter: MusicPlaylistFilter::AllTracks,
            tracks,
            selected_idx: 0,
            is_playing: false,
            is_paused: false,
            position_sec: 0,
            shuffle: false,
            repeat: RepeatMode::RepeatAll,
            scan_count: 0,
            last_error: None,
            saved_crc32c: 0,
        }
    }

    pub fn active_count(&self) -> usize {
        self.tracks.iter().filter(|t| t.active).count()
    }

    pub fn current_track(&self) -> Option<&MusicTrack> {
        let t = self.tracks.get(self.selected_idx)?;
        if t.active { Some(t) } else { self.tracks.iter().find(|x| x.active) }
    }

    pub fn select_track_by_id(&mut self, id: u32) -> bool {
        if let Some(idx) = self.tracks.iter().position(|t| t.active && t.id == id) {
            self.selected_idx = idx;
            self.position_sec = 0;
            true
        } else {
            false
        }
    }

    pub fn toggle_play_pause(&mut self, silent_mode: bool) -> Result<bool, &'static str> {
        if silent_mode && !self.is_playing {
            self.last_error = Some("Audio muted by Silent/Vibrate mode");
            return Err("Audio muted by Silent/Vibrate mode");
        }
        if self.current_track().is_none() {
            self.last_error = Some("No audio track selected");
            return Err("No audio track selected");
        }
        self.last_error = None;
        if self.is_playing {
            self.is_playing = false;
            self.is_paused = true;
        } else {
            self.is_playing = true;
            self.is_paused = false;
        }
        Ok(self.is_playing)
    }

    pub fn stop(&mut self) {
        self.is_playing = false;
        self.is_paused = false;
        self.position_sec = 0;
    }

    pub fn step_track(&mut self, forward: bool) {
        let mut active_indices = [0usize; MAX_MUSIC_TRACKS];
        let mut cnt = 0usize;
        for (i, t) in self.tracks.iter().enumerate() {
            if !t.active {
                continue;
            }
            let match_filter = match self.playlist_filter {
                MusicPlaylistFilter::AllTracks => true,
                MusicPlaylistFilter::Favorites => t.favorite,
                MusicPlaylistFilter::IndFsMedia => t.from_indfs,
            };
            if match_filter {
                active_indices[cnt] = i;
                cnt += 1;
            }
        }
        if cnt == 0 {
            return;
        }
        let cur_pos = active_indices[..cnt]
            .iter()
            .position(|&i| i == self.selected_idx)
            .unwrap_or(0);
        let next_pos = if self.shuffle && cnt > 1 {
            (cur_pos + 2) % cnt
        } else if forward {
            (cur_pos + 1) % cnt
        } else if cur_pos == 0 {
            cnt - 1
        } else {
            cur_pos - 1
        };
        self.selected_idx = active_indices[next_pos];
        self.position_sec = 0;
        self.last_error = None;
    }

    pub fn tick_1s(&mut self) {
        if !self.is_playing {
            return;
        }
        let dur = self.current_track().map(|t| t.duration_sec).unwrap_or(20).max(1);
        if self.position_sec + 1 < dur {
            self.position_sec += 1;
        } else {
            match self.repeat {
                RepeatMode::RepeatOne => self.position_sec = 0,
                RepeatMode::RepeatAll => {
                    self.position_sec = 0;
                    self.step_track(true);
                }
                RepeatMode::Off => {
                    self.position_sec = dur;
                    self.is_playing = false;
                    self.is_paused = false;
                }
            }
        }
    }

    pub fn toggle_favorite_current(&mut self) -> bool {
        if let Some(t) = self.tracks.get_mut(self.selected_idx) {
            if t.active {
                t.favorite = !t.favorite;
                return t.favorite;
            }
        }
        false
    }

    pub fn register_indfs_track(
        &mut self,
        blob_name: &str,
        title: &str,
        fmt: TrackFormat,
        rate_hz: u32,
        channels: u8,
        bps: u8,
        duration_sec: u16,
    ) -> bool {
        if let Some(existing) = self
            .tracks
            .iter_mut()
            .find(|t| t.active && t.from_indfs && t.blob_name_str() == blob_name)
        {
            existing.format = fmt;
            existing.sample_rate_hz = rate_hz;
            existing.channels = channels;
            existing.bits_per_sample = bps;
            existing.duration_sec = duration_sec;
            return true;
        }
        let Some(slot) = self.tracks.iter().position(|t| !t.active) else {
            return false;
        };
        let next_id = self.tracks.iter().filter(|t| t.active).map(|t| t.id).max().unwrap_or(0) + 1;
        let mut tr = MusicTrack::builtin(next_id, title, "IndFS Storage", duration_sec.max(1), 440);
        let bb = blob_name.as_bytes();
        let bl = bb.len().min(tr.blob_name.len());
        tr.blob_name[..bl].copy_from_slice(&bb[..bl]);
        tr.blob_name_len = bl as u8;
        tr.format = fmt;
        tr.sample_rate_hz = rate_hz;
        tr.channels = channels;
        tr.bits_per_sample = bps;
        tr.from_indfs = true;
        self.tracks[slot] = tr;
        true
    }

    /// Seeks cleanly within the active track bounds by `delta_sec` seconds (e.g. -10 / +10).
    pub fn seek_delta_sec(&mut self, delta_sec: i32) {
        let dur = self
            .current_track()
            .map(|t| t.duration_sec.max(1))
            .unwrap_or(1);
        let cur = self.position_sec as i32;
        let next = (cur + delta_sec).clamp(0, dur as i32) as u16;
        self.position_sec = next;
    }

    pub fn favorite_count(&self) -> usize {
        self.tracks.iter().filter(|t| t.active && t.favorite).count()
    }

    pub fn serialize_block(&mut self, out: &mut [u8; MUSIC_BLOCK_BYTES]) -> u32 {
        out.fill(0);
        let p = UI_BLOCK_HDR_LEN;
        let sel_id = self.current_track().map(|t| t.id).unwrap_or(1);
        out[p..p + 4].copy_from_slice(&sel_id.to_le_bytes());
        out[p + 4] = self.repeat.code();
        out[p + 5] = self.shuffle as u8;
        let mut fav_mask = 0u16;
        for (i, t) in self.tracks.iter().enumerate() {
            if t.active && t.favorite {
                fav_mask |= 1u16 << i;
            }
        }
        out[p + 6..p + 8].copy_from_slice(&fav_mask.to_le_bytes());
        out[p + 8..p + 12].copy_from_slice(&self.scan_count.to_le_bytes());
        let _ = seal_ui_block(MUSIC_MAGIC, MUSIC_FORMAT_VER, 16, out);
        self.saved_crc32c = u32::from_le_bytes([out[12], out[13], out[14], out[15]]);
        self.saved_crc32c
    }

    pub fn deserialize_block(&mut self, blk: &[u8; MUSIC_BLOCK_BYTES]) -> Result<(), &'static str> {
        let p = verify_ui_block(MUSIC_MAGIC, MUSIC_FORMAT_VER, blk)
            .ok_or("music_crc_or_magic_mismatch")?;
        if p.len() < 16 {
            return Err("music_truncated");
        }
        let sel_id = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
        self.repeat = RepeatMode::from_code(p[4]);
        self.shuffle = p[5] != 0;
        let fav_mask = u16::from_le_bytes([p[6], p[7]]);
        for (i, t) in self.tracks.iter_mut().enumerate() {
            if t.active {
                t.favorite = (fav_mask & (1u16 << i)) != 0;
            }
        }
        self.scan_count = u32::from_le_bytes([p[8], p[9], p[10], p[11]]);
        let _ = self.select_track_by_id(sel_id);
        self.is_playing = false;
        self.is_paused = false;
        self.last_error = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_state_transport_playlists_and_persistence_roundtrip() {
        let mut m = MusicPlayerState::new();
        assert_eq!(m.toggle_play_pause(true), Err("Audio muted by Silent/Vibrate mode"));
        assert_eq!(m.toggle_play_pause(false), Ok(true));
        m.tick_1s();
        assert_eq!(m.position_sec, 1);

        assert!(m.toggle_favorite_current());
        m.step_track(true);
        assert_eq!(m.current_track().unwrap().id, 2);

        m.repeat = RepeatMode::RepeatOne;
        m.shuffle = true;
        let mut blk = [0u8; MUSIC_BLOCK_BYTES];
        m.serialize_block(&mut blk);

        let mut restored = MusicPlayerState::new();
        restored.deserialize_block(&blk).unwrap();
        assert_eq!(restored.current_track().unwrap().id, 2);
        assert_eq!(restored.repeat, RepeatMode::RepeatOne);
        assert!(restored.shuffle);
        assert!(restored.tracks[0].favorite);
    }
}
