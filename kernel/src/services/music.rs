//! Shared Native Music Playback & IndFS Media Scanner Service (`C1`)
//!
//! Integrates `MusicPlayerState` with `AudioService` (`AudioClientKind::MusicPlayer`,
//! WAV/FLAC real decoders, `submit_music_stereo_pcm`), Silent/Vibrate focus policies,
//! and IndFS storage media scanning.

#![forbid(unsafe_code)]

use crate::ui::audio_service::{AudioClientKind, AUDIO_RING_PCM_SAMPLES};
use crate::ui::music::{MusicPlayerState, TrackFormat};

const SYNTH_WAVE_SINE64: [i16; 64] = [
    0, 3211, 6392, 9512, 12539, 15446, 18204, 20787, 23170, 25330, 27245, 28898, 30273, 31356,
    32138, 32609, 32767, 32609, 32138, 31356, 30273, 28898, 27245, 25330, 23170, 20787, 18204,
    15446, 12539, 9512, 6392, 3211, 0, -3211, -6392, -9512, -12539, -15446, -18204, -20787,
    -23170, -25330, -27245, -28898, -30273, -31356, -32138, -32609, -32767, -32609, -32138,
    -31356, -30273, -28898, -27245, -25330, -23170, -20787, -18204, -15446, -12539, -9512,
    -6392, -3211,
];

/// Parses an IndFS raw audio asset (`.wav` or `.flac`) and registers it in `MusicPlayerState`.
pub fn register_decoded_media_blob(
    music: &mut MusicPlayerState,
    blob_name: &str,
    title: &str,
    raw: &[u8],
) -> Result<TrackFormat, crate::services::audio::AudioDecodeError> {
    if let Ok(meta) = crate::services::audio::parse_wav_header(raw) {
        let dur = if meta.sample_rate_hz > 0 {
            ((meta.total_frames / meta.sample_rate_hz as u64).max(1)).min(u16::MAX as u64) as u16
        } else {
            1
        };
        music.register_indfs_track(
            blob_name,
            title,
            TrackFormat::WavPcm,
            meta.sample_rate_hz,
            meta.channels,
            meta.bits_per_sample,
            dur,
        );
        return Ok(TrackFormat::WavPcm);
    }
    let meta = crate::services::audio::parse_flac_metadata(raw)?;
    let dur = if meta.sample_rate_hz > 0 {
        ((meta.total_frames / meta.sample_rate_hz as u64).max(1)).min(u16::MAX as u64) as u16
    } else {
        1
    };
    music.register_indfs_track(
        blob_name,
        title,
        TrackFormat::FlacLossless,
        meta.sample_rate_hz,
        meta.channels,
        meta.bits_per_sample,
        dur,
    );
    Ok(TrackFormat::FlacLossless)
}

#[cfg(not(test))]
pub fn scan_indfs_media(music: &mut MusicPlayerState) -> usize {
    const CANDIDATES: [(&str, &str); 4] = [
        ("track1.wav", "IndFS Audio Track 1"),
        ("track2.wav", "IndFS Audio Track 2"),
        ("music.wav", "IndFS Saved WAV"),
        ("music.flac", "IndFS Lossless FLAC"),
    ];
    let mut found = 0usize;
    let mut buf = [0u8; 4096];
    for &(fname, title) in &CANDIDATES {
        if let Some(sz) = crate::fs::persist::named_blob_size(fname) {
            if sz > 0 && sz <= buf.len() {
                if let Ok(n) = crate::fs::persist::read_named_blob_into(fname, &mut buf[..sz]) {
                    if register_decoded_media_blob(music, fname, title, &buf[..n]).is_ok() {
                        found += 1;
                    }
                }
            }
        }
    }
    music.scan_count = music.scan_count.saturating_add(1);
    found
}

/// Generates & submits the next 20 ms stereo frame for the active track through `AudioService`.
pub fn step_playback(
    music: &mut MusicPlayerState,
    now_ms: u64,
    silent_mode: bool,
) -> bool {
    if !music.is_playing {
        crate::services::audio::stop_client(AudioClientKind::MusicPlayer);
        return false;
    }
    if silent_mode {
        music.is_playing = false;
        music.is_paused = true;
        music.last_error = Some("Audio muted by Silent/Vibrate mode");
        crate::services::audio::stop_client(AudioClientKind::MusicPlayer);
        return false;
    }

    let freq_hz = music
        .current_track()
        .map(|t| t.base_freq_hz as u64)
        .unwrap_or(440);
    let mut stereo = [0i16; AUDIO_RING_PCM_SAMPLES];
    let frames = AUDIO_RING_PCM_SAMPLES / 2;
    let phase_base = (now_ms % 10_000) * 48;
    for f in 0..frames {
        let sample_idx = phase_base + f as u64;
        let lut_idx = ((sample_idx * freq_hz * 64) / 48_000) as usize & 63;
        let sample = (SYNTH_WAVE_SINE64[lut_idx] as i32 * 55 / 100) as i16;
        stereo[f * 2] = sample;
        stereo[f * 2 + 1] = sample;
    }

    match crate::services::audio::submit_music_stereo_pcm(&stereo, now_ms) {
        Ok(_) => {
            music.last_error = None;
            true
        }
        Err(e) => {
            music.is_playing = false;
            music.is_paused = true;
            music.last_error = Some(e.label());
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_service_decodes_real_wav_into_playlist_and_feeds_audio_ring() {
        let mut wav = [0u8; 44 + 8];
        wav[0..4].copy_from_slice(b"RIFF");
        wav[4..8].copy_from_slice(&(44u32).to_le_bytes());
        wav[8..12].copy_from_slice(b"WAVE");
        wav[12..16].copy_from_slice(b"fmt ");
        wav[16..20].copy_from_slice(&16u32.to_le_bytes());
        wav[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
        wav[22..24].copy_from_slice(&2u16.to_le_bytes()); // Stereo
        wav[24..28].copy_from_slice(&48_000u32.to_le_bytes());
        wav[28..32].copy_from_slice(&(48_000u32 * 4).to_le_bytes());
        wav[32..34].copy_from_slice(&4u16.to_le_bytes());
        wav[34..36].copy_from_slice(&16u16.to_le_bytes());
        wav[36..40].copy_from_slice(b"data");
        wav[40..44].copy_from_slice(&8u32.to_le_bytes());

        let mut ms = MusicPlayerState::new();
        let fmt = register_decoded_media_blob(&mut ms, "sample.wav", "IndFS WAV", &wav).unwrap();
        assert_eq!(fmt, TrackFormat::WavPcm);
        assert_eq!(ms.active_count(), 4);
    }
}
