use mp3lame_encoder::{Builder, DualPcm, FlushNoGap, Mode, MonoPcm, Quality, VbrMode};
use std::fs::{self, File};
use std::io::ErrorKind;
use std::num::NonZeroU32;
use std::path::Path;
use symphonia::core::audio::{Channels, Position};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

const DT_FACTOR: f64 = 1.5;
const UNITY_EPS: f64 = 1e-4;
const ENCODE_CHUNK_FRAMES: usize = 1152 * 16;

/// Planar floating-point PCM audio (1 channel = mono, 2 channels = stereo).
#[derive(Debug, Clone)]
struct AudioData {
    sample_rate: u32,
    channels: Vec<Vec<f32>>,
}

/// Generates a speed- and/or pitch-adjusted MP3 file from `in_file` to `out_file`.
///
/// Replaces `SongSpeedChanger.cs` with an entirely in-process Rust pipeline:
/// decode (symphonia) -> DSP (Catmull-Rom resample and/or stereo-locked WSOLA) -> encode (LAME).
///
/// Supported input formats: `.mp3`, `.ogg`, `.wav`, `.flac`.
pub fn generate_audio_file(
    in_file: &Path,
    out_file: &Path,
    effective_multiplier: f64,
    change_pitch: bool,
    pre_dt: bool,
    high_quality: bool,
) -> Result<(), String> {
    if !effective_multiplier.is_finite() || effective_multiplier <= 0.0 {
        return Err(format!(
            "Invalid speed multiplier: {effective_multiplier} (must be finite and > 0)"
        ));
    }

    let ext = in_file
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "mp3" | "ogg" | "wav" | "flac") {
        return Err(format!("Unsupported audio format: .{ext}"));
    }

    let audio = decode_audio(in_file, &ext)?;
    let processed = process_audio(audio, effective_multiplier, change_pitch, pre_dt, high_quality);
    encode_mp3(&processed, out_file, high_quality)
}

/// Applies the tempo/pitch transform matching osu! DoubleTime semantics:
/// - `osu!` DT plays at 1.5x speed while preserving pitch.
/// - `change_pitch == false`: time-stretch only by `multiplier`.
/// - `change_pitch == true && !pre_dt`: pure Catmull-Rom resample by `effective_multiplier`.
/// - `change_pitch == true && pre_dt`: time-stretch by `1 / 1.5` (length x1.5, pitch preserved),
///   then resample by `effective_multiplier` (net length = `1.5 / effective_multiplier`,
///   net pitch = `effective_multiplier`).
fn process_audio(
    mut audio: AudioData,
    effective_multiplier: f64,
    change_pitch: bool,
    pre_dt: bool,
    high_quality: bool,
) -> AudioData {
    let dt_compensated_multiplier = effective_multiplier / DT_FACTOR;
    let multiplier = if pre_dt {
        dt_compensated_multiplier
    } else {
        effective_multiplier
    };

    if !change_pitch {
        audio.channels = wsola_stretch(&audio.channels, audio.sample_rate, multiplier, high_quality);
    } else if !pre_dt {
        audio.channels = resample_channels(&audio.channels, effective_multiplier);
    } else {
        // Stretch first to expand duration by 1.5x while keeping pitch intact,
        // then resample by effective_multiplier to shift pitch by effective_multiplier
        // and land at exact duration 1 / (effective_multiplier / 1.5).
        let stretched = wsola_stretch(
            &audio.channels,
            audio.sample_rate,
            1.0 / DT_FACTOR,
            high_quality,
        );
        audio.channels = resample_channels(&stretched, effective_multiplier);
    }

    audio
}

fn decode_audio(path: &Path, ext: &str) -> Result<AudioData, String> {
    let file = File::open(path)
        .map_err(|e| format!("Failed to open audio file '{}': {e}", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    hint.with_extension(ext);

    let fmt_opts: FormatOptions = Default::default();
    let meta_opts: MetadataOptions = Default::default();
    let dec_opts: AudioDecoderOptions = Default::default();

    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, fmt_opts, meta_opts)
        .map_err(|e| format!("Failed to probe audio file '{}': {e}", path.display()))?;

    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| format!("No audio track found in '{}'", path.display()))?;
    let track_id = track.id;

    let audio_params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| format!("Missing audio codec parameters in '{}'", path.display()))?;

    let mut sample_rate = audio_params.sample_rate.unwrap_or(0);
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(audio_params, &dec_opts)
        .map_err(|e| format!("Failed to create audio decoder: {e}"))?;

    let mut interleaved_scratch: Vec<f32> = Vec::new();
    let mut out_channels: Vec<Vec<f32>> = Vec::new();
    let mut target_ch_count: usize = 0;

    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(Error::ResetRequired) => break,
            Err(Error::IoError(ref e)) if e.kind() == ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(format!("Error reading audio packet: {e}")),
        };

        if packet.track_id != track_id {
            continue;
        }

        let audio_buf = match decoder.decode(&packet) {
            Ok(buf) => buf,
            Err(Error::IoError(_)) | Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(format!("Error decoding audio packet: {e}")),
        };

        let frames = audio_buf.frames();
        if frames == 0 {
            continue;
        }

        let spec = audio_buf.spec();
        if sample_rate == 0 {
            sample_rate = spec.rate();
        }
        let src_ch = audio_buf.num_planes();
        if src_ch == 0 {
            continue;
        }

        if target_ch_count == 0 {
            target_ch_count = if src_ch == 1 { 1 } else { 2 };
            out_channels = (0..target_ch_count).map(|_| Vec::new()).collect();
        }

        interleaved_scratch.resize(audio_buf.samples_interleaved(), 0.0f32);
        audio_buf.copy_to_slice_interleaved(&mut interleaved_scratch);

        let downmix_weights = if src_ch > 2 {
            Some(build_downmix_weights(spec.channels(), src_ch))
        } else {
            None
        };

        match target_ch_count {
            1 => {
                let dst = &mut out_channels[0];
                dst.reserve(frames);
                if src_ch == 1 {
                    for &s in &interleaved_scratch {
                        dst.push(sanitize(s));
                    }
                } else {
                    let inv = 1.0 / src_ch as f32;
                    for frame in interleaved_scratch.chunks_exact(src_ch) {
                        let sum: f32 = frame.iter().copied().map(sanitize).sum();
                        dst.push(sum * inv);
                    }
                }
            }
            2 => {
                let (left_slice, right_slice) = out_channels.split_at_mut(1);
                let left = &mut left_slice[0];
                let right = &mut right_slice[0];
                left.reserve(frames);
                right.reserve(frames);

                if src_ch == 2 {
                    for frame in interleaved_scratch.chunks_exact(2) {
                        left.push(sanitize(frame[0]));
                        right.push(sanitize(frame[1]));
                    }
                } else if src_ch == 1 {
                    for &s in &interleaved_scratch {
                        let v = sanitize(s);
                        left.push(v);
                        right.push(v);
                    }
                } else if let Some(weights) = downmix_weights.as_deref() {
                    for frame in interleaved_scratch.chunks_exact(src_ch) {
                        let mut l = 0.0f32;
                        let mut r = 0.0f32;
                        for (c, &s) in frame.iter().enumerate() {
                            let v = sanitize(s);
                            l += v * weights[c].0;
                            r += v * weights[c].1;
                        }
                        left.push(l);
                        right.push(r);
                    }
                }
            }
            _ => unreachable!(),
        }
    }

    if sample_rate == 0 || out_channels.is_empty() || out_channels[0].is_empty() {
        return Err(format!(
            "No decodable audio samples found in '{}'",
            path.display()
        ));
    }

    Ok(AudioData {
        sample_rate,
        channels: out_channels,
    })
}

/// Computes normalized `(left, right)` downmix weights for >2 channel inputs.
fn build_downmix_weights(channels: &Channels, src_ch: usize) -> Vec<(f32, f32)> {
    let mut weights = vec![(0.0f32, 0.0f32); src_ch];
    let mut mapped_any = false;

    let set_pos = |weights: &mut [(f32, f32)], pos: Position, l: f32, r: f32, mapped: &mut bool| {
        if let Some(idx) = channels.get_canonical_index_for_positioned_channel(pos) {
            if idx < weights.len() {
                weights[idx] = (l, r);
                *mapped = true;
            }
        }
    };

    const INV_SQRT2: f32 = std::f32::consts::FRAC_1_SQRT_2;
    set_pos(&mut weights, Position::FRONT_LEFT, 1.0, 0.0, &mut mapped_any);
    set_pos(&mut weights, Position::FRONT_RIGHT, 0.0, 1.0, &mut mapped_any);
    set_pos(&mut weights, Position::FRONT_CENTER, INV_SQRT2, INV_SQRT2, &mut mapped_any);
    set_pos(&mut weights, Position::FRONT_LEFT_CENTER, 0.8, 0.2, &mut mapped_any);
    set_pos(&mut weights, Position::FRONT_RIGHT_CENTER, 0.2, 0.8, &mut mapped_any);
    set_pos(&mut weights, Position::REAR_LEFT, 0.5, 0.0, &mut mapped_any);
    set_pos(&mut weights, Position::REAR_RIGHT, 0.0, 0.5, &mut mapped_any);
    set_pos(&mut weights, Position::REAR_CENTER, 0.35, 0.35, &mut mapped_any);
    set_pos(&mut weights, Position::SIDE_LEFT, 0.5, 0.0, &mut mapped_any);
    set_pos(&mut weights, Position::SIDE_RIGHT, 0.0, 0.5, &mut mapped_any);
    set_pos(&mut weights, Position::LFE1, 0.25, 0.25, &mut mapped_any);

    if !mapped_any {
        for (i, w) in weights.iter_mut().enumerate() {
            if i % 2 == 0 {
                *w = (1.0, 0.0);
            } else {
                *w = (0.0, 1.0);
            }
        }
    } else {
        // Assign any unmapped channels evenly so nothing is silently dropped.
        for (i, w) in weights.iter_mut().enumerate() {
            if w.0 == 0.0 && w.1 == 0.0 {
                if i % 2 == 0 {
                    *w = (0.35, 0.0);
                } else {
                    *w = (0.0, 0.35);
                }
            }
        }
    }

    // Normalize each output bus so full-scale correlated signals do not clip excessively.
    let sum_l: f32 = weights.iter().map(|w| w.0).sum();
    let sum_r: f32 = weights.iter().map(|w| w.1).sum();
    let scale = sum_l.max(sum_r).max(1.0);
    for w in &mut weights {
        w.0 /= scale;
        w.1 /= scale;
    }

    weights
}

#[inline]
fn sanitize(s: f32) -> f32 {
    if s.is_finite() { s } else { 0.0 }
}

/// Resamples all channels using Catmull-Rom cubic interpolation.
///
/// `rate > 1.0` speeds up playback and raises pitch (output length ~= `input_len / rate`).
fn resample_channels(channels: &[Vec<f32>], rate: f64) -> Vec<Vec<f32>> {
    if channels.is_empty() || (rate - 1.0).abs() < UNITY_EPS {
        return channels.to_vec();
    }
    channels
        .iter()
        .map(|ch| resample_catmull_rom(ch, rate))
        .collect()
}

fn resample_catmull_rom(src: &[f32], rate: f64) -> Vec<f32> {
    let n = src.len();
    if n < 2 || (rate - 1.0).abs() < UNITY_EPS {
        return src.to_vec();
    }

    let out_len = ((n as f64) / rate).round().max(1.0) as usize;
    let mut dst = Vec::with_capacity(out_len);
    let last = (n - 1) as isize;

    for i in 0..out_len {
        let pos = i as f64 * rate;
        let idx = pos.floor() as isize;
        let t = (pos - idx as f64) as f32;
        let t2 = t * t;
        let t3 = t2 * t;

        let p0 = src[idx.saturating_sub(1).clamp(0, last) as usize];
        let p1 = src[idx.clamp(0, last) as usize];
        let p2 = src[idx.saturating_add(1).clamp(0, last) as usize];
        let p3 = src[idx.saturating_add(2).clamp(0, last) as usize];

        let sample = 0.5
            * ((2.0 * p1)
                + (-p0 + p2) * t
                + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3);
        dst.push(sanitize(sample));
    }

    dst
}

/// Stereo-locked Waveform Similarity Overlap-Add (WSOLA) time-stretcher.
///
/// Cross-correlation is summed across all channels simultaneously so left/right phase
/// stays locked (no phasiness or comb filtering). Uses a raised-cosine crossfade over
/// the overlap region for exact unity gain with zero amplitude modulation.
fn wsola_stretch(
    channels: &[Vec<f32>],
    sample_rate: u32,
    rate: f64,
    high_quality: bool,
) -> Vec<Vec<f32>> {
    if channels.is_empty() || (rate - 1.0).abs() < UNITY_EPS {
        return channels.to_vec();
    }

    let input_len = channels.iter().map(|c| c.len()).min().unwrap_or(0);
    if input_len == 0 {
        return channels.to_vec();
    }

    let sr = sample_rate.max(1) as f64;
    let (window_sec, overlap_sec, search_sec, coarse_step, corr_stride) = if high_quality {
        (0.060, 0.016, 0.016, 4usize, 1usize)
    } else {
        (0.040, 0.010, 0.012, 4usize, 2usize)
    };

    let window = ((sr * window_sec).round() as usize).max(16);
    let overlap = ((sr * overlap_sec).round() as usize)
        .max(4)
        .min(window / 2);
    let search = ((sr * search_sec).round() as usize).max(4);
    let synth_hop = window - overlap;

    let target_len = ((input_len as f64) / rate).round().max(1.0) as usize;

    // Gracefully handle inputs shorter than one synthesis window.
    if input_len <= window {
        return channels
            .iter()
            .map(|ch| {
                let mut out = vec![0.0f32; target_len];
                let copy_len = ch.len().min(target_len);
                out[..copy_len].copy_from_slice(&ch[..copy_len]);
                out
            })
            .collect();
    }

    // Precompute raised-cosine fade weights so fade_out[i] + fade_in[i] == 1.0 exactly.
    let mut fade_in = Vec::with_capacity(overlap);
    let denom = overlap as f64;
    for i in 0..overlap {
        let w = 0.5 * (1.0 - (std::f64::consts::PI * i as f64 / denom).cos());
        fade_in.push(w as f32);
    }

    let num_ch = channels.len();
    let mut output: Vec<Vec<f32>> = (0..num_ch).map(|_| vec![0.0f32; target_len]).collect();

    let max_start = input_len - window;
    let analysis_hop = synth_hop as f64 * rate;

    // Copy initial frame without fading in so transients at t=0 stay intact.
    let first_copy = window.min(target_len);
    for c in 0..num_ch {
        output[c][..first_copy].copy_from_slice(&channels[c][..first_copy]);
    }

    let mut prev_best_pos = 0usize;
    let mut frame_idx = 1usize;

    loop {
        let out_pos = frame_idx * synth_hop;
        if out_pos >= target_len {
            break;
        }

        let nominal_pos = ((frame_idx as f64 * analysis_hop).round() as usize).min(max_start);
        let ref_pos = prev_best_pos + synth_hop;

        let best_pos = if ref_pos + overlap <= input_len {
            let search_lo = nominal_pos.saturating_sub(search);
            let search_hi = (nominal_pos + search).min(max_start);
            find_best_offset(
                channels,
                ref_pos,
                search_lo,
                search_hi,
                nominal_pos,
                overlap,
                coarse_step,
                corr_stride,
            )
        } else {
            nominal_pos
        };

        let avail_out = target_len - out_pos;
        let avail_in = input_len - best_pos;
        let copy_len = window.min(avail_out).min(avail_in);
        let ov_len = overlap.min(copy_len);

        for c in 0..num_ch {
            let src = &channels[c];
            let dst = &mut output[c];

            for i in 0..ov_len {
                let w_in = fade_in[i];
                let w_out = 1.0 - w_in;
                dst[out_pos + i] = dst[out_pos + i] * w_out + src[best_pos + i] * w_in;
            }

            if copy_len > ov_len {
                dst[out_pos + ov_len..out_pos + copy_len]
                    .copy_from_slice(&src[best_pos + ov_len..best_pos + copy_len]);
            }
        }

        prev_best_pos = best_pos;
        frame_idx += 1;
    }

    output
}

/// Finds the offset in `[search_lo, search_hi]` maximizing multi-channel normalized
/// cross-correlation with the natural continuation at `ref_pos`.
///
/// Uses a coarse-to-fine search and avoids `sqrt` by maximizing `sign(corr) * corr^2 / energy`,
/// which is strictly monotonic with cosine similarity for a fixed reference frame.
#[allow(clippy::too_many_arguments)]
fn find_best_offset(
    channels: &[Vec<f32>],
    ref_pos: usize,
    search_lo: usize,
    search_hi: usize,
    nominal_pos: usize,
    overlap: usize,
    coarse_step: usize,
    corr_stride: usize,
) -> usize {
    if search_lo >= search_hi {
        return search_lo;
    }

    let mut ref_energy = 0.0f32;
    for ch in channels {
        let r = &ch[ref_pos..ref_pos + overlap];
        let mut i = 0;
        while i < overlap {
            let v = r[i];
            ref_energy += v * v;
            i += corr_stride;
        }
    }
    if ref_energy < 1e-8 {
        return nominal_pos;
    }

    let score_at = |cand_pos: usize, stride: usize| -> f32 {
        let mut corr = 0.0f32;
        let mut cand_energy = 0.0f32;
        if stride == 1 {
            // Contiguous loop auto-vectorizes cleanly with SSE2/AVX2
            for ch in channels {
                let r = &ch[ref_pos..ref_pos + overlap];
                let s = &ch[cand_pos..cand_pos + overlap];
                let mut c0 = 0.0f32;
                let mut e0 = 0.0f32;
                for (&rv, &sv) in r.iter().zip(s.iter()) {
                    c0 += rv * sv;
                    e0 += sv * sv;
                }
                corr += c0;
                cand_energy += e0;
            }
        } else {
            for ch in channels {
                let r = &ch[ref_pos..ref_pos + overlap];
                let s = &ch[cand_pos..cand_pos + overlap];
                let mut i = 0;
                while i < overlap {
                    let rv = r[i];
                    let sv = s[i];
                    corr += rv * sv;
                    cand_energy += sv * sv;
                    i += stride;
                }
            }
        }
        let denom = cand_energy + 1e-9;
        let sq = corr * corr;
        if corr >= 0.0 {
            sq / denom
        } else {
            -sq / denom
        }
    };

    let mut best_pos = nominal_pos;
    let mut best_score = score_at(nominal_pos, corr_stride);

    // Coarse sweep across the search window.
    let mut pos = search_lo;
    while pos <= search_hi {
        let sc = score_at(pos, corr_stride);
        if sc > best_score {
            best_score = sc;
            best_pos = pos;
        }
        pos += coarse_step;
    }

    // Fine refinement at single-sample resolution around the coarse peak.
    let fine_radius = coarse_step * 2;
    let fine_lo = best_pos.saturating_sub(fine_radius).max(search_lo);
    let fine_hi = (best_pos + fine_radius).min(search_hi);
    if corr_stride > 1 {
        best_score = score_at(best_pos, 1);
    }
    for pos in fine_lo..=fine_hi {
        let sc = score_at(pos, 1);
        if sc > best_score {
            best_score = sc;
            best_pos = pos;
        }
    }

    best_pos
}

/// Returns a valid MPEG Layer III output sample rate when the input rate is non-standard.
fn mp3_output_sample_rate(input_rate: u32) -> Option<NonZeroU32> {
    const VALID_RATES: [u32; 9] = [8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000];
    if VALID_RATES.contains(&input_rate) {
        None
    } else if input_rate >= 48000 || input_rate % 8000 == 0 {
        NonZeroU32::new(48000)
    } else {
        NonZeroU32::new(44100)
    }
}

fn encode_mp3(audio: &AudioData, out_file: &Path, high_quality: bool) -> Result<(), String> {
    let num_channels = audio.channels.len() as u8;
    if num_channels != 1 && num_channels != 2 {
        return Err(format!("Unsupported channel count for MP3 encoding: {num_channels}"));
    }

    let mut builder = Builder::new().ok_or_else(|| "Failed to initialize LAME encoder".to_string())?;
    builder
        .set_num_channels(num_channels)
        .map_err(|e| format!("Failed to set MP3 channel count: {e}"))?;
    builder
        .set_sample_rate(audio.sample_rate)
        .map_err(|e| format!("Failed to set MP3 sample rate: {e}"))?;
    if let Some(out_sr) = mp3_output_sample_rate(audio.sample_rate) {
        builder
            .set_output_sample_rate(Some(out_sr))
            .map_err(|e| format!("Failed to set MP3 output sample rate: {e}"))?;
    }
    builder
        .set_mode(if num_channels == 1 {
            Mode::Mono
        } else {
            Mode::JointStereo
        })
        .map_err(|e| format!("Failed to set MP3 mode: {e}"))?;
    builder
        .set_vbr_mode(VbrMode::Mtrh)
        .map_err(|e| format!("Failed to set MP3 VBR mode: {e}"))?;
    // Match NAudio.Lame presets: STANDARD (~V2) vs MEDIUM (~V4).
    builder
        .set_vbr_quality(if high_quality {
            Quality::NearBest
        } else {
            Quality::Nice
        })
        .map_err(|e| format!("Failed to set MP3 VBR quality: {e}"))?;
    builder
        .set_quality(if high_quality {
            Quality::NearBest
        } else {
            // q=7 is ~2.5x faster than q=3 with the same V4 target bitrate and virtually identical size/quality
            Quality::Ok
        })
        .map_err(|e| format!("Failed to set MP3 encoder quality: {e}"))?;
    builder
        .set_to_write_vbr_tag(true)
        .map_err(|e| format!("Failed to enable VBR header tag: {e}"))?;

    let mut encoder = builder
        .build()
        .map_err(|e| format!("Failed to build MP3 encoder: {e}"))?;

    let total_frames = audio.channels[0].len();
    let mut mp3_buf = Vec::with_capacity((total_frames / 4).max(16 * 1024));

    let mut offset = 0;
    while offset < total_frames {
        let end = (offset + ENCODE_CHUNK_FRAMES).min(total_frames);
        let chunk_len = end - offset;

        mp3_buf.reserve(mp3lame_encoder::max_required_buffer_size(chunk_len));

        if num_channels == 1 {
            encoder
                .encode_to_vec(MonoPcm(&audio.channels[0][offset..end]), &mut mp3_buf)
                .map_err(|e| format!("MP3 encode error: {e}"))?;
        } else {
            encoder
                .encode_to_vec(
                    DualPcm {
                        left: &audio.channels[0][offset..end],
                        right: &audio.channels[1][offset..end],
                    },
                    &mut mp3_buf,
                )
                .map_err(|e| format!("MP3 encode error: {e}"))?;
        }

        offset = end;
    }

    mp3_buf.reserve(7200);
    encoder
        .flush_to_vec::<FlushNoGap>(&mut mp3_buf)
        .map_err(|e| format!("MP3 flush error: {e}"))?;

    // Patch Xing/LAME VBR info frame so osu! reads accurate duration and seek points.
    let id3_size = encoder.id3v2_tag_size();
    let tag_size = encoder.lame_tag_size();
    if tag_size > 0 && id3_size + tag_size <= mp3_buf.len() {
        let mut tag_buf = Vec::with_capacity(tag_size);
        if let Some(written) = encoder.lame_tag_encode_to_vec(&mut tag_buf) {
            let n = written.get();
            if id3_size + n <= mp3_buf.len() {
                mp3_buf[id3_size..id3_size + n].copy_from_slice(&tag_buf[..n]);
            }
        }
    }

    write_file_atomic(out_file, &mp3_buf)
}

fn write_file_atomic(out_file: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = out_file.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create output directory '{}': {e}", parent.display()))?;
        }
    }

    let file_name = out_file
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("output.mp3");
    let tmp_path = out_file.with_file_name(format!(".{file_name}.{}.tmp", std::process::id()));

    if let Err(e) = fs::write(&tmp_path, data) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to write temp MP3 file '{}': {e}", tmp_path.display()));
    }

    match fs::rename(&tmp_path, out_file) {
        Ok(()) => Ok(()),
        Err(_) => {
            if out_file.exists() {
                let _ = fs::remove_file(out_file);
            }
            fs::rename(&tmp_path, out_file).map_err(|e| {
                let _ = fs::remove_file(&tmp_path);
                format!("Failed to move temp MP3 file to '{}': {e}", out_file.display())
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_wave(freq_hz: f64, sample_rate: u32, duration_sec: f64) -> Vec<f32> {
        let len = (sample_rate as f64 * duration_sec).round() as usize;
        let omega = 2.0 * std::f64::consts::PI * freq_hz / sample_rate as f64;
        (0..len).map(|i| (omega * i as f64).sin() as f32).collect()
    }

    /// Estimates dominant frequency using upward zero-crossing count inside the stable middle region.
    fn estimate_frequency(samples: &[f32], sample_rate: u32) -> f64 {
        let start = samples.len() / 10;
        let end = samples.len() - start;
        let slice = &samples[start..end];
        let mut crossings = 0usize;
        for w in slice.windows(2) {
            if w[0] <= 0.0 && w[1] > 0.0 {
                crossings += 1;
            }
        }
        crossings as f64 * sample_rate as f64 / slice.len() as f64
    }

    fn assert_all_finite(samples: &[f32]) {
        assert!(
            samples.iter().all(|s| s.is_finite()),
            "Found non-finite sample (NaN/Inf)"
        );
    }

    #[test]
    fn resample_doubles_pitch_and_halves_length() {
        let sr = 44_100;
        let src = sine_wave(440.0, sr, 1.0);
        let resampled = resample_catmull_rom(&src, 2.0);

        assert_all_finite(&resampled);
        assert_eq!(resampled.len(), src.len() / 2);

        let freq = estimate_frequency(&resampled, sr);
        assert!(
            (freq - 880.0).abs() < 5.0,
            "Expected ~880 Hz after 2.0x resample, got {freq:.2} Hz"
        );
    }

    #[test]
    fn resample_identity_is_exact() {
        let src = sine_wave(440.0, 44_100, 0.25);
        let resampled = resample_catmull_rom(&src, 1.0);
        assert_eq!(resampled, src);
    }

    #[test]
    fn wsola_speedup_and_slowdown_lengths_and_pitch() {
        let sr = 44_100;
        let ch = sine_wave(440.0, sr, 1.0);
        let stereo = vec![ch.clone(), ch];

        for &rate in &[1.5, 0.75] {
            for &hq in &[false, true] {
                let stretched = wsola_stretch(&stereo, sr, rate, hq);
                assert_eq!(stretched.len(), 2);
                assert_all_finite(&stretched[0]);
                assert_all_finite(&stretched[1]);

                let expected = (sr as f64 / rate).round();
                let actual = stretched[0].len() as f64;
                assert!(
                    (actual - expected).abs() <= 2.0,
                    "rate={rate} hq={hq}: expected len ~{expected}, got {actual}"
                );

                let freq = estimate_frequency(&stretched[0], sr);
                assert!(
                    (freq - 440.0).abs() < 8.0,
                    "rate={rate} hq={hq}: expected pitch ~440 Hz, got {freq:.2} Hz"
                );
            }
        }
    }

    #[test]
    fn wsola_handles_short_input_without_panicking() {
        let sr = 44_100;
        let short = vec![vec![0.1f32, -0.1, 0.2, -0.2]];
        let out = wsola_stretch(&short, sr, 1.5, false);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].len(), 3);
        assert_all_finite(&out[0]);
    }

    #[test]
    fn wsola_unity_rate_is_noop() {
        let sr = 44_100;
        let ch = sine_wave(330.0, sr, 0.2);
        let out = wsola_stretch(std::slice::from_ref(&ch), sr, 1.0, true);
        assert_eq!(out[0], ch);
    }

    #[test]
    fn pre_dt_with_change_pitch_exact_length_and_frequency() {
        let sr = 44_100;
        let base_freq = 440.0;
        let mono = sine_wave(base_freq, sr, 1.0);
        let audio = AudioData {
            sample_rate: sr,
            channels: vec![mono.clone(), mono],
        };

        // Effective multiplier 1.8 with pre_dt -> file must be speed 1.2x (length = 1 / 1.2 = 5/6)
        // and pitch 1.8x (440 * 1.8 = 792 Hz).
        let eff = 1.8;
        let processed = process_audio(audio, eff, true, true, true);
        assert_all_finite(&processed.channels[0]);
        assert_all_finite(&processed.channels[1]);

        let expected_len = sr as f64 * (DT_FACTOR / eff);
        let actual_len = processed.channels[0].len() as f64;
        assert!(
            (actual_len - expected_len).abs() <= 4.0,
            "Expected len ~{expected_len:.1}, got {actual_len:.1}"
        );

        let expected_freq = base_freq * eff;
        let actual_freq = estimate_frequency(&processed.channels[0], sr);
        assert!(
            (actual_freq - expected_freq).abs() < 12.0,
            "Expected pitch ~{expected_freq:.2} Hz, got {actual_freq:.2} Hz"
        );
    }

    #[test]
    fn pre_dt_at_1_5x_with_change_pitch_preserves_length_shifts_pitch() {
        let sr = 44_100;
        let base_freq = 440.0;
        let mono = sine_wave(base_freq, sr, 1.0);
        let audio = AudioData {
            sample_rate: sr,
            channels: vec![mono],
        };

        let processed = process_audio(audio, 1.5, true, true, false);
        assert_all_finite(&processed.channels[0]);

        let actual_len = processed.channels[0].len() as f64;
        assert!(
            (actual_len - sr as f64).abs() <= 4.0,
            "Expected len ~{sr}, got {actual_len}"
        );

        let actual_freq = estimate_frequency(&processed.channels[0], sr);
        assert!(
            (actual_freq - 660.0).abs() < 12.0,
            "Expected pitch ~660 Hz, got {actual_freq:.2} Hz"
        );
    }
}
