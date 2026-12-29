use crate::audio;
use crate::beatmap::Beatmap;
use crate::config;
use crate::diff_calc;
use crate::osu_memory;
use crate::types::{
    AppSettings, BadBeatmapReason, EditorState, FullLnSettings, GameMode, UserProfile,
    format_decimal_trim, normalize_filename_text,
};
use crossbeam_channel::{Receiver, Sender, unbounded};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub struct LoadResult {
    pub seq: u64,
    pub beatmap: Option<Beatmap>,
}

pub struct DiffResult {
    pub seq: u64,
    pub stars: f64,
    pub aim: f64,
    pub speed: f64,
}

pub struct GenerateResult {
    pub result: Result<(), String>,
}

pub struct BeatmapEditor {
    pub base_dir: PathBuf,
    pub settings: AppSettings,
    pub state: EditorState,
    pub not_ready_reason: BadBeatmapReason,

    pub original_beatmap: Option<Beatmap>,
    pub new_beatmap: Option<Beatmap>,

    pub star_rating: f64,
    pub aim_rating: f64,
    pub speed_rating: f64,

    pub locked_hp: f64,
    pub locked_cs: f64,
    pub locked_ar: f64,
    pub locked_od: f64,
    pub locked_bpm: i32,

    pub hp_is_locked: bool,
    pub cs_is_locked: bool,
    pub ar_is_locked: bool,
    pub od_is_locked: bool,
    pub bpm_is_locked: bool,
    pub scale_ar: bool,
    pub scale_od: bool,
    pub bpm_rate: f64,

    pub force_hardrock_circlesize: bool,
    pub no_spinners: bool,
    pub no_lns: bool,
    pub full_ln: bool,
    pub full_ln_settings: FullLnSettings,
    pub no_sv: bool,
    pub change_pitch: bool,
    pub high_quality_mp3s: bool,

    pub user_profiles: [UserProfile; 4],

    // Background task coordination (latest-request-wins)
    load_seq: Arc<AtomicU64>,
    load_req_tx: Sender<(u64, PathBuf)>,
    load_res_rx: Receiver<LoadResult>,

    diff_seq: Arc<AtomicU64>,
    diff_req_tx: Sender<(u64, Vec<u8>)>,
    diff_res_rx: Receiver<DiffResult>,

    gen_res_tx: Sender<GenerateResult>,
    gen_res_rx: Receiver<GenerateResult>,
}

impl BeatmapEditor {
    pub fn new(base_dir: PathBuf, settings: AppSettings) -> Self {
        let hp_is_locked = settings.hp_locked_state;
        let cs_is_locked = settings.cs_locked_state;
        let ar_is_locked = settings.ar_locked_state;
        let od_is_locked = settings.od_locked_state;
        let scale_ar = !ar_is_locked;
        let scale_od = !od_is_locked;

        let locked_hp = settings.locked_hp_setting;
        let locked_cs = settings.locked_cs_setting;
        let locked_ar = settings.locked_ar_setting;
        let locked_od = settings.locked_od_setting;

        let bpm_is_locked = settings.bpm_locked_state;
        let (locked_bpm, bpm_rate) = if bpm_is_locked {
            (settings.locked_bpm_setting, 1.0)
        } else {
            (200, settings.bpm_rate.clamp(0.1, 5.0))
        };

        let change_pitch = settings.change_pitch;
        let no_spinners = settings.no_spinners;
        let no_lns = settings.no_lns;
        let full_ln = settings.full_ln && !no_lns;
        let full_ln_settings = settings.full_ln_settings.sanitized();
        let no_sv = settings.no_sv;
        let high_quality_mp3s = settings.high_quality_mp3s;
        let user_profiles = config::load_profiles(&base_dir);

        // Background beatmap loader thread (coalesces rapid requests)
        let load_seq = Arc::new(AtomicU64::new(0));
        let (load_req_tx, load_req_rx) = unbounded::<(u64, PathBuf)>();
        let (load_res_tx, load_res_rx) = unbounded::<LoadResult>();
        {
            let latest_seq = Arc::clone(&load_seq);
            thread::Builder::new()
                .name("beatmap-loader".into())
                .spawn(move || {
                    while let Ok((mut seq, mut path)) = load_req_rx.recv() {
                        // Drain queued requests so we only load the newest selection
                        while let Ok((newer_seq, newer_path)) = load_req_rx.try_recv() {
                            seq = newer_seq;
                            path = newer_path;
                        }
                        if seq != latest_seq.load(Ordering::Acquire) {
                            continue;
                        }
                        let beatmap = load_beatmap_blocking(&path);
                        if seq == latest_seq.load(Ordering::Acquire) {
                            let _ = load_res_tx.send(LoadResult { seq, beatmap });
                        }
                    }
                })
                .expect("failed to spawn beatmap-loader thread");
        }

        // Background star-rating worker thread (in-process rosu-pp, coalesces rapid slider drags)
        let diff_seq = Arc::new(AtomicU64::new(0));
        let (diff_req_tx, diff_req_rx) = unbounded::<(u64, Vec<u8>)>();
        let (diff_res_tx, diff_res_rx) = unbounded::<DiffResult>();
        {
            let latest_seq = Arc::clone(&diff_seq);
            thread::Builder::new()
                .name("diff-calc".into())
                .spawn(move || {
                    while let Ok((mut seq, mut bytes)) = diff_req_rx.recv() {
                        while let Ok((newer_seq, newer_bytes)) = diff_req_rx.try_recv() {
                            seq = newer_seq;
                            bytes = newer_bytes;
                        }
                        if seq != latest_seq.load(Ordering::Acquire) {
                            continue;
                        }
                        let (stars, aim, speed) = diff_calc::calculate_star_rating(&bytes);
                        if seq == latest_seq.load(Ordering::Acquire) {
                            let _ = diff_res_tx.send(DiffResult {
                                seq,
                                stars,
                                aim,
                                speed,
                            });
                        }
                    }
                })
                .expect("failed to spawn diff-calc thread");
        }

        let (gen_res_tx, gen_res_rx) = unbounded::<GenerateResult>();

        Self {
            base_dir,
            settings,
            state: EditorState::NotReady,
            not_ready_reason: BadBeatmapReason::NoBeatmapLoaded,
            original_beatmap: None,
            new_beatmap: None,
            star_rating: 0.0,
            aim_rating: 0.0,
            speed_rating: 0.0,
            locked_hp,
            locked_cs,
            locked_ar,
            locked_od,
            locked_bpm,
            hp_is_locked,
            cs_is_locked,
            ar_is_locked,
            od_is_locked,
            bpm_is_locked,
            scale_ar,
            scale_od,
            bpm_rate,
            force_hardrock_circlesize: false,
            no_spinners,
            no_lns,
            full_ln,
            full_ln_settings,
            no_sv,
            change_pitch,
            high_quality_mp3s,
            user_profiles,
            load_seq,
            load_req_tx,
            load_res_rx,
            diff_seq,
            diff_req_tx,
            diff_res_rx,
            gen_res_tx,
            gen_res_rx,
        }
    }

    pub fn save_all_config(&mut self) {
        self.settings.locked_hp_setting = self.locked_hp;
        self.settings.locked_cs_setting = self.locked_cs;
        self.settings.locked_ar_setting = self.locked_ar;
        self.settings.locked_od_setting = self.locked_od;

        self.settings.hp_locked_state = self.hp_is_locked;
        self.settings.cs_locked_state = self.cs_is_locked;
        self.settings.ar_locked_state = self.ar_is_locked;
        self.settings.od_locked_state = self.od_is_locked;

        self.settings.bpm_locked_state = self.bpm_is_locked;
        if self.bpm_is_locked {
            self.settings.locked_bpm_setting = self.locked_bpm;
        } else {
            self.settings.bpm_rate = self.bpm_rate;
        }

        self.settings.change_pitch = self.change_pitch;
        self.settings.no_spinners = self.no_spinners;
        self.settings.no_lns = self.no_lns;
        self.settings.full_ln = self.full_ln;
        self.settings.full_ln_settings = self.full_ln_settings;
        self.settings.no_sv = self.no_sv;
        self.settings.high_quality_mp3s = self.high_quality_mp3s;

        let _ = config::save_settings(&self.base_dir, &self.settings);
        let _ = config::save_profiles(&self.base_dir, &self.user_profiles);
    }

    pub fn request_beatmap_load(&self, path: PathBuf) {
        let seq = self.load_seq.fetch_add(1, Ordering::AcqRel) + 1;
        let _ = self.load_req_tx.send((seq, path));
    }

    pub fn request_diff_calc(&self) {
        let Some(ref map) = self.new_beatmap else {
            return;
        };
        let bytes = if self.no_lns && map.mode() == GameMode::Mania && map.has_long_notes() {
            let mut preview = map.clone();
            preview.remove_long_notes();
            preview.to_osu_string().into_bytes()
        } else if self.full_ln && map.mode() == GameMode::Mania {
            let mut preview = map.clone();
            preview.convert_to_long_notes(self.full_ln_settings, 1.0);
            preview.to_osu_string().into_bytes()
        } else {
            map.to_osu_string().into_bytes()
        };
        let seq = self.diff_seq.fetch_add(1, Ordering::AcqRel) + 1;
        let _ = self.diff_req_tx.send((seq, bytes));
    }

    /// Polls completed background tasks. Returns `(changed, Option<generate_error>)`.
    pub fn poll_background(&mut self) -> (bool, Option<String>) {
        let mut changed = false;
        let mut gen_err = None;

        while let Ok(res) = self.load_res_rx.try_recv() {
            if res.seq != self.load_seq.load(Ordering::Acquire) {
                continue;
            }
            changed = true;
            match res.beatmap {
                None => {
                    self.original_beatmap = None;
                    self.new_beatmap = None;
                    self.state = EditorState::NotReady;
                    self.not_ready_reason = BadBeatmapReason::ErrorLoadingBeatmap;
                }
                Some(orig) => {
                    if orig.hit_object_count() == 0 {
                        self.original_beatmap = Some(orig.clone());
                        self.new_beatmap = Some(orig);
                        self.state = EditorState::NotReady;
                        self.not_ready_reason = BadBeatmapReason::EmptyMap;
                    } else {
                        let modified = orig.clone();
                        self.original_beatmap = Some(orig);
                        self.new_beatmap = Some(modified);

                        if self.bpm_is_locked {
                            self.set_bpm_internal(self.locked_bpm, false);
                        }
                        let rate = self.bpm_rate;
                        if let Some(ref mut m) = self.new_beatmap {
                            m.set_rate(rate);
                        }
                        let orig_ar = self.original_beatmap.as_ref().unwrap().approach_rate();
                        let orig_od = self.original_beatmap.as_ref().unwrap().overall_difficulty();
                        let orig_cs = self.original_beatmap.as_ref().unwrap().circle_size();

                        if let Some(ref mut m) = self.new_beatmap {
                            if self.scale_ar {
                                m.set_approach_rate(diff_calc::calculate_multiplied_ar(orig_ar, rate));
                            }
                            if self.scale_od {
                                m.set_overall_difficulty(diff_calc::calculate_multiplied_od(orig_od, rate));
                            }
                            if self.hp_is_locked {
                                m.set_hp_drain_rate(self.locked_hp);
                            }
                            if self.cs_is_locked {
                                m.set_circle_size(self.locked_cs);
                            }
                            if self.ar_is_locked {
                                m.set_approach_rate(self.locked_ar);
                            }
                            if self.od_is_locked {
                                m.set_overall_difficulty(self.locked_od);
                            }
                            if self.force_hardrock_circlesize {
                                m.set_circle_size(orig_cs * 1.3);
                            }
                        }

                        self.state = EditorState::Ready;
                        self.request_diff_calc();
                    }
                }
            }
        }

        while let Ok(res) = self.diff_res_rx.try_recv() {
            if res.seq != self.diff_seq.load(Ordering::Acquire) {
                continue;
            }
            self.star_rating = res.stars;
            self.aim_rating = res.aim;
            self.speed_rating = res.speed;
            changed = true;
        }

        while let Ok(res) = self.gen_res_rx.try_recv() {
            if self.state == EditorState::GeneratingBeatmap {
                self.state = if self.original_beatmap.is_some() {
                    EditorState::Ready
                } else {
                    EditorState::NotReady
                };
            }
            if let Err(e) = res.result {
                gen_err = Some(e);
            }
            changed = true;
        }

        (changed, gen_err)
    }

    pub fn get_mode(&self) -> Option<GameMode> {
        self.original_beatmap.as_ref().map(|m| m.mode())
    }

    pub fn get_original_bpm_data(&self) -> (f64, f64, f64) {
        match &self.original_beatmap {
            Some(m) => (m.bpm(), m.min_bpm(), m.max_bpm()),
            None => (0.0, 0.0, 0.0),
        }
    }

    pub fn get_new_bpm_data(&self) -> (f64, f64, f64) {
        match &self.new_beatmap {
            Some(m) => (m.bpm(), m.min_bpm(), m.max_bpm()),
            None => (0.0, 0.0, 0.0),
        }
    }

    pub fn get_scaled_ar(&self) -> f64 {
        match &self.original_beatmap {
            Some(orig) => diff_calc::calculate_multiplied_ar(orig.approach_rate(), self.bpm_rate),
            None => 0.0,
        }
    }

    pub fn get_scaled_od(&self) -> f64 {
        match &self.original_beatmap {
            Some(orig) => diff_calc::calculate_multiplied_od(orig.overall_difficulty(), self.bpm_rate),
            None => 0.0,
        }
    }

    pub fn new_map_is_different(&self) -> bool {
        let (Some(orig), Some(new)) = (&self.original_beatmap, &self.new_beatmap) else {
            return false;
        };
        (new.hp_drain_rate() - orig.hp_drain_rate()).abs() > 1e-6
            || (new.circle_size() - orig.circle_size()).abs() > 1e-6
            || (new.approach_rate() - orig.approach_rate()).abs() > 1e-6
            || (new.overall_difficulty() - orig.overall_difficulty()).abs() > 1e-6
            || (self.bpm_rate - 1.0).abs() > 0.001
            || self.no_spinners
            || (self.no_lns && orig.mode() == GameMode::Mania && orig.has_long_notes())
            || (self.full_ln
                && orig.mode() == GameMode::Mania
                && (self.full_ln_settings.override_existing_lns || orig.has_hit_circles()))
            || (self.no_sv && orig.mode() == GameMode::Mania && orig.has_sv())
    }

    pub fn set_hp(&mut self, value: f64) {
        if self.state != EditorState::Ready {
            return;
        }
        if let Some(ref mut m) = self.new_beatmap {
            m.set_hp_drain_rate(value);
        }
        if self.hp_is_locked {
            self.locked_hp = value;
        }
    }

    pub fn set_cs(&mut self, value: f64) {
        if self.state != EditorState::Ready {
            return;
        }
        self.force_hardrock_circlesize = false;
        if let Some(ref mut m) = self.new_beatmap {
            m.set_circle_size(value);
        }
        if self.cs_is_locked {
            self.locked_cs = value;
        }
        self.request_diff_calc();
    }

    pub fn set_ar(&mut self, value: f64) {
        if self.state != EditorState::Ready {
            return;
        }
        if let Some(ref mut m) = self.new_beatmap {
            m.set_approach_rate(value);
        }
        if self.ar_is_locked {
            self.locked_ar = value;
        }
        self.scale_ar = false;
    }

    pub fn set_od(&mut self, value: f64) {
        if self.state != EditorState::Ready {
            return;
        }
        self.force_hardrock_circlesize = false;
        if let Some(ref mut m) = self.new_beatmap {
            m.set_overall_difficulty(value);
        }
        if self.od_is_locked {
            self.locked_od = value;
        }
        self.scale_od = false;
    }

    pub fn toggle_hp_lock(&mut self) {
        self.hp_is_locked = !self.hp_is_locked;
        if self.hp_is_locked {
            if let Some(ref m) = self.new_beatmap {
                self.locked_hp = m.hp_drain_rate();
            }
        } else if let (Some(orig), Some(new)) = (&self.original_beatmap, &mut self.new_beatmap) {
            new.set_hp_drain_rate(orig.hp_drain_rate());
        }
    }

    pub fn toggle_cs_lock(&mut self) {
        self.cs_is_locked = !self.cs_is_locked;
        self.force_hardrock_circlesize = false;
        if self.cs_is_locked {
            if let Some(ref m) = self.new_beatmap {
                self.locked_cs = m.circle_size();
            }
        } else if let (Some(orig), Some(new)) = (&self.original_beatmap, &mut self.new_beatmap) {
            new.set_circle_size(orig.circle_size());
            self.request_diff_calc();
        }
    }

    pub fn toggle_ar_lock(&mut self) {
        self.ar_is_locked = !self.ar_is_locked;
        if self.ar_is_locked {
            self.scale_ar = false;
            if let Some(ref m) = self.new_beatmap {
                self.locked_ar = m.approach_rate();
            }
        } else {
            self.set_scale_ar(true);
        }
    }

    pub fn toggle_od_lock(&mut self) {
        self.od_is_locked = !self.od_is_locked;
        self.force_hardrock_circlesize = false;
        if self.od_is_locked {
            self.scale_od = false;
            if let Some(ref m) = self.new_beatmap {
                self.locked_od = m.overall_difficulty();
            }
        } else {
            self.set_scale_od(true);
        }
    }

    pub fn toggle_bpm_lock(&mut self) {
        self.bpm_is_locked = !self.bpm_is_locked;
        if self.bpm_is_locked
            && let Some(ref m) = self.new_beatmap
        {
            self.locked_bpm = m.bpm().round() as i32;
        }
    }

    pub fn set_scale_ar(&mut self, value: bool) {
        self.scale_ar = value;
        if self.state == EditorState::NotReady {
            return;
        }
        if self.scale_ar {
            let scaled = self.get_scaled_ar();
            if let Some(ref mut m) = self.new_beatmap
                && m.mode() != GameMode::Taiko
                && m.mode() != GameMode::Mania
            {
                m.set_approach_rate(scaled);
            }
        }
        self.ar_is_locked = false;
    }

    pub fn set_scale_od(&mut self, value: bool) {
        self.scale_od = value;
        if self.state == EditorState::NotReady {
            return;
        }
        if self.scale_od {
            let scaled = self.get_scaled_od();
            if let Some(ref mut m) = self.new_beatmap {
                m.set_overall_difficulty(scaled);
            }
        }
        self.od_is_locked = false;
    }

    pub fn set_bpm_multiplier(&mut self, multiplier: f64) {
        let clamped = multiplier.clamp(0.1, 5.0);
        if self.bpm_is_locked
            && let Some(ref orig) = self.original_beatmap
        {
            self.locked_bpm = (orig.bpm() * clamped) as i32;
        }
        self.apply_bpm_multiplier(clamped, true);
    }

    pub fn set_bpm(&mut self, bpm: i32) {
        self.set_bpm_internal(bpm, true);
    }

    fn set_bpm_internal(&mut self, bpm: i32, calc_diff: bool) {
        if self.bpm_is_locked {
            self.locked_bpm = bpm;
        }
        let orig_bpm = self.get_original_bpm_data().0;
        if orig_bpm <= 0.0 {
            return;
        }
        let mult = (bpm as f64 / orig_bpm).clamp(0.1, 5.0);
        self.apply_bpm_multiplier(mult, calc_diff);
    }

    fn apply_bpm_multiplier(&mut self, multiplier: f64, calc_diff: bool) {
        if (self.bpm_rate - multiplier).abs() < 1e-6 {
            return;
        }
        self.bpm_rate = multiplier.clamp(0.1, 5.0);
        if self.state == EditorState::NotReady {
            return;
        }
        let scaled_ar = self.get_scaled_ar();
        let scaled_od = self.get_scaled_od();
        let rate = self.bpm_rate;
        let hr = self.force_hardrock_circlesize;

        if let Some(ref mut m) = self.new_beatmap {
            if self.scale_ar
                && !self.ar_is_locked
                && m.mode() != GameMode::Taiko
                && m.mode() != GameMode::Mania
            {
                m.set_approach_rate(scaled_ar);
            }
            if self.scale_od && !self.od_is_locked {
                let od = if hr {
                    (scaled_od * 1.4).clamp(0.0, 10.0)
                } else {
                    scaled_od
                };
                m.set_overall_difficulty(od);
            }
            m.set_rate(rate);
        }
        if calc_diff {
            self.request_diff_calc();
        }
    }

    pub fn toggle_hr_emulation(&mut self) {
        self.force_hardrock_circlesize = !self.force_hardrock_circlesize;
        self.cs_is_locked = false;
        if let (Some(orig), Some(new)) = (&self.original_beatmap, &mut self.new_beatmap) {
            if self.force_hardrock_circlesize {
                new.set_circle_size(orig.circle_size() * 1.3);
            } else {
                new.set_circle_size(orig.circle_size());
            }
            self.request_diff_calc();
        }
    }

    pub fn toggle_change_pitch(&mut self) {
        self.change_pitch = !self.change_pitch;
    }

    pub fn toggle_no_spinners(&mut self) {
        self.no_spinners = !self.no_spinners;
    }

    pub fn toggle_no_lns(&mut self) {
        self.no_lns = !self.no_lns;
        if self.no_lns {
            self.full_ln = false;
        }
        if self.state != EditorState::NotReady
            && self.get_mode() == Some(GameMode::Mania)
        {
            self.request_diff_calc();
        }
    }

    pub fn toggle_full_ln(&mut self) {
        self.full_ln = !self.full_ln;
        if self.full_ln {
            self.no_lns = false;
        }
        if self.state != EditorState::NotReady
            && self.get_mode() == Some(GameMode::Mania)
        {
            self.request_diff_calc();
        }
    }

    pub fn set_full_ln_settings(&mut self, settings: FullLnSettings) {
        let sanitized = settings.sanitized();
        if self.full_ln_settings == sanitized {
            return;
        }
        self.full_ln_settings = sanitized;
        if self.full_ln
            && self.state != EditorState::NotReady
            && self.get_mode() == Some(GameMode::Mania)
        {
            self.request_diff_calc();
        }
    }

    pub fn toggle_no_sv(&mut self) {
        self.no_sv = !self.no_sv;
    }

    pub fn toggle_high_quality_mp3s(&mut self) {
        self.high_quality_mp3s = !self.high_quality_mp3s;
    }

    pub fn reset_beatmap(&mut self) {
        if self.state != EditorState::Ready {
            return;
        }
        if let (Some(orig), Some(new)) = (&self.original_beatmap, &mut self.new_beatmap) {
            new.set_hp_drain_rate(orig.hp_drain_rate());
            new.set_circle_size(orig.circle_size());
            new.set_approach_rate(orig.approach_rate());
            new.set_overall_difficulty(orig.overall_difficulty());
            new.set_rate(1.0);
        }
        self.hp_is_locked = false;
        self.cs_is_locked = false;
        self.ar_is_locked = false;
        self.od_is_locked = false;
        self.bpm_is_locked = false;
        self.force_hardrock_circlesize = false;
        self.scale_ar = true;
        self.scale_od = true;
        self.bpm_rate = 1.0;
        self.request_diff_calc();
    }

    pub fn save_profile(&mut self, index: usize) {
        let (Some(orig), Some(new)) = (&self.original_beatmap, &self.new_beatmap) else {
            return;
        };
        let p = &mut self.user_profiles[index];
        p.hp_is_locked = self.hp_is_locked;
        p.cs_is_locked = self.cs_is_locked;
        p.ar_is_locked = self.ar_is_locked;
        p.od_is_locked = self.od_is_locked;
        p.locked_hp = self.locked_hp;
        p.locked_cs = self.locked_cs;
        p.locked_ar = self.locked_ar;
        p.locked_od = self.locked_od;

        if (new.hp_drain_rate() - orig.hp_drain_rate()).abs() > 1e-6 {
            p.hp_is_locked = true;
            p.locked_hp = new.hp_drain_rate();
        }
        if (new.circle_size() - orig.circle_size()).abs() > 1e-6 {
            p.cs_is_locked = true;
            p.locked_cs = new.circle_size();
        }
        if self.scale_ar {
            p.scale_ar = true;
            p.ar_is_locked = false;
        } else if (new.approach_rate() - orig.approach_rate()).abs() > 1e-6 {
            p.scale_ar = false;
            p.ar_is_locked = true;
            p.locked_ar = new.approach_rate();
        }
        if self.scale_od {
            p.scale_od = true;
            p.od_is_locked = false;
        } else if (new.overall_difficulty() - orig.overall_difficulty()).abs() > 1e-6 {
            p.scale_od = false;
            p.od_is_locked = true;
            p.locked_od = new.overall_difficulty();
        }

        p.force_hardrock_circlesize = self.force_hardrock_circlesize;
        p.change_pitch = self.change_pitch;
        p.no_spinners = self.no_spinners;
        p.bpm_is_locked = self.bpm_is_locked;
        p.locked_bpm = self.locked_bpm;
        p.bpm_multiplier = self.bpm_rate;
    }

    pub fn rename_profile(&mut self, index: usize, name: String) {
        self.user_profiles[index].name = name;
    }

    pub fn load_profile(&mut self, index: usize) {
        let Some(orig) = self.original_beatmap.clone() else {
            return;
        };
        let p = self.user_profiles[index].clone();

        if let Some(ref mut new) = self.new_beatmap {
            if p.hp_is_locked {
                self.hp_is_locked = true;
                self.locked_hp = p.locked_hp;
                new.set_hp_drain_rate(p.locked_hp);
            } else {
                self.hp_is_locked = false;
                new.set_hp_drain_rate(orig.hp_drain_rate());
            }
            if p.cs_is_locked {
                self.cs_is_locked = true;
                self.locked_cs = p.locked_cs;
                new.set_circle_size(p.locked_cs);
            } else {
                self.cs_is_locked = false;
                new.set_circle_size(orig.circle_size());
            }
            if p.ar_is_locked {
                self.ar_is_locked = true;
                self.locked_ar = p.locked_ar;
                new.set_approach_rate(p.locked_ar);
            } else {
                self.ar_is_locked = false;
                new.set_approach_rate(orig.approach_rate());
            }
            if p.od_is_locked {
                self.od_is_locked = true;
                self.locked_od = p.locked_od;
                new.set_overall_difficulty(p.locked_od);
            } else {
                self.od_is_locked = false;
                new.set_overall_difficulty(orig.overall_difficulty());
            }

            self.force_hardrock_circlesize = p.force_hardrock_circlesize;
            if self.force_hardrock_circlesize {
                new.set_circle_size(orig.circle_size() * 1.3);
            }
            self.change_pitch = p.change_pitch;
            self.no_spinners = p.no_spinners;
        }

        if p.bpm_is_locked {
            self.bpm_is_locked = true;
            self.set_bpm_internal(p.locked_bpm, false);
        } else {
            self.bpm_is_locked = false;
            self.apply_bpm_multiplier(p.bpm_multiplier, false);
        }

        self.scale_ar = p.scale_ar;
        self.scale_od = p.scale_od;
        let scaled_ar = self.get_scaled_ar();
        let scaled_od = self.get_scaled_od();
        if let Some(ref mut new) = self.new_beatmap {
            if self.scale_ar {
                new.set_approach_rate(scaled_ar);
            }
            if self.scale_od {
                new.set_overall_difficulty(scaled_od);
            }
        }
        self.request_diff_calc();
    }

    pub fn generate_beatmap_async(&mut self) {
        if self.state != EditorState::Ready {
            return;
        }
        let (Some(orig), Some(new)) = (self.original_beatmap.clone(), self.new_beatmap.clone()) else {
            return;
        };

        self.state = EditorState::GeneratingBeatmap;

        let bpm_rate = self.bpm_rate;
        let change_pitch = self.change_pitch;
        let no_spinners = self.no_spinners;
        let no_lns = self.no_lns;
        let full_ln = self.full_ln;
        let full_ln_settings = self.full_ln_settings;
        let no_sv = self.no_sv;
        let high_quality = self.high_quality_mp3s;
        let songs_folder = self.settings.songs_folder.clone();
        let base_dir = self.base_dir.clone();
        let tx = self.gen_res_tx.clone();

        thread::Builder::new()
            .name("beatmap-generator".into())
            .spawn(move || {
                let result = generate_beatmap_blocking(
                    &orig,
                    &new,
                    bpm_rate,
                    change_pitch,
                    no_spinners,
                    no_lns,
                    full_ln,
                    full_ln_settings,
                    no_sv,
                    high_quality,
                    &songs_folder,
                    &base_dir,
                );
                let _ = tx.send(GenerateResult { result });
            })
            .expect("failed to spawn beatmap-generator thread");
    }
}

fn load_beatmap_blocking(path: &Path) -> Option<Beatmap> {
    let mut map = Beatmap::from_file(path).ok()?;
    if !map.valid() {
        return None;
    }

    // If this map was generated by osu-trainer, locate the original unmodified diff
    if map.tags().iter().any(|t| t == "osutrainer")
        && let Some(dir) = path.parent()
        && let Ok(entries) = fs::read_dir(dir)
    {
        let target_id = map.beatmap_id();
        for entry in entries.flatten() {
            let candidate_path = entry.path();
            if candidate_path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("osu"))
                .unwrap_or(false)
                && let Ok(candidate) = Beatmap::from_file(&candidate_path)
                && !candidate.tags().iter().any(|t| t == "osutrainer")
                && candidate.beatmap_id() == target_id
            {
                map = candidate;
                break;
            }
        }
    }

    Some(map)
}

#[allow(clippy::too_many_arguments)]
fn generate_beatmap_blocking(
    orig: &Beatmap,
    new: &Beatmap,
    bpm_rate: f64,
    change_pitch: bool,
    no_spinners: bool,
    no_lns: bool,
    full_ln: bool,
    full_ln_settings: FullLnSettings,
    no_sv: bool,
    high_quality: bool,
    songs_folder: &str,
    _base_dir: &Path,
) -> Result<(), String> {
    let compensate_for_dt = new.approach_rate() > 10.0 || new.overall_difficulty() > 10.0;

    let mut export = new.clone();
    modify_beatmap_metadata(
        &mut export,
        orig,
        new,
        bpm_rate,
        change_pitch,
        no_lns,
        full_ln,
        full_ln_settings,
        no_sv,
        compensate_for_dt,
    );

    if compensate_for_dt {
        export.set_approach_rate(diff_calc::calculate_multiplied_ar(
            new.approach_rate(),
            1.0 / 1.5,
        ));
        export.set_overall_difficulty(diff_calc::calculate_multiplied_od(
            new.overall_difficulty(),
            1.0 / 1.5,
        ));
        let orig_bpm = orig.bpm();
        if orig_bpm > 0.0 {
            let compensated_rate = (new.bpm() / orig_bpm) / 1.5;
            export.set_rate(compensated_rate);
        }
    }

    if no_spinners {
        export.remove_spinners();
    }
    if no_lns && orig.mode() == GameMode::Mania {
        export.remove_long_notes();
    } else if full_ln && orig.mode() == GameMode::Mania {
        let ms_scale = if compensate_for_dt { 1.5 } else { 1.0 };
        export.convert_to_long_notes(full_ln_settings, ms_scale);
    }
    if no_sv && orig.mode() == GameMode::Mania {
        export.remove_sv();
    }

    let song_dir = orig
        .filename
        .parent()
        .ok_or_else(|| "Invalid beatmap folder path".to_string())?;

    let export_audio_name = export.audio_filename().to_string();
    let audio_dest_in_songs = song_dir.join(&export_audio_name);
    let mut temp_mp3_path: Option<PathBuf> = None;

    if !audio_dest_in_songs.exists() {
        let in_audio = song_dir.join(orig.audio_filename());
        let temp_dir = config::temp_work_dir();
        let _ = fs::create_dir_all(&temp_dir);
        let out_temp = temp_dir.join(&export_audio_name);
        audio::generate_audio_file(
            &in_audio,
            &out_temp,
            bpm_rate,
            change_pitch,
            compensate_for_dt,
            high_quality,
        )?;
        temp_mp3_path = Some(out_temp);

        // Record in manifest for later cleanup
        let export_folder = export
            .filename
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let prefix = format!("{songs_folder}\\");
        let folder_rel = export_folder
            .strip_prefix(&prefix)
            .or_else(|| export_folder.strip_prefix(songs_folder))
            .unwrap_or(&export_folder)
            .trim_start_matches(['\\', '/']);
        let mp3_rel = Path::new(folder_rel)
            .join(&export_audio_name)
            .to_string_lossy()
            .to_string();
        let _ = config::append_mp3_manifest(
            songs_folder,
            &mp3_rel,
            &export.filename.to_string_lossy(),
        );
    }

    // Build .osz directly in Rust (Stored for media = HUGE speedup over C# Deflate!)
    let folder_name = song_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("beatmap");
    let temp_dir = config::temp_work_dir();
    let _ = fs::create_dir_all(&temp_dir);
    let output_osz = temp_dir.join(format!("{folder_name}.osz"));
    if output_osz.exists() {
        let _ = fs::remove_file(&output_osz);
    }

    let new_osu_name = export
        .filename
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("beatmap.osu")
        .to_string();
    let new_osu_bytes = export.to_osu_string().into_bytes();

    let zip_result = create_osz_fast(
        song_dir,
        &output_osz,
        &new_osu_name,
        &new_osu_bytes,
        temp_mp3_path.as_deref().map(|p| (export_audio_name.as_str(), p)),
    );

    if let Some(ref tmp) = temp_mp3_path {
        let _ = fs::remove_file(tmp);
    }

    zip_result?;

    osu_memory::open_shell_path(&output_osz).map_err(|_| {
        "There was an error opening the generated .osz file. This is probably because .osz files have not been configured to open with osu!.exe on this system.\n\n\
        To fix this, download any map from the website, right click the .osz file, click properties, beside Opens with... click Change..., and select osu!. \
        You'll know the problem is fixed when you can double click .osz files to open them with osu!"
            .to_string()
    })?;

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn modify_beatmap_metadata(
    map: &mut Beatmap,
    orig: &Beatmap,
    new: &Beatmap,
    multiplier: f64,
    change_pitch: bool,
    no_lns: bool,
    full_ln: bool,
    full_ln_settings: FullLnSettings,
    no_sv: bool,
    pre_dt: bool,
) {
    let audio_stem = Path::new(map.audio_filename())
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("audio")
        .to_string();

    if pre_dt {
        let bpm = format!("{:.0}", map.bpm());
        let mut ver = map.version().to_string();
        ver.push_str(&format!(" {}x ({bpm}bpm)", format_decimal_trim(multiplier, 2)));
        map.set_version(ver);

        let mut audio = format!("{audio_stem} {multiplier:.3}x withDT");
        if change_pitch && (multiplier - 1.0).abs() > 0.001 {
            audio.push_str(if multiplier < 1.0 {
                " (pitch lowered)"
            } else {
                " (pitch raised)"
            });
        }
        audio.push_str(".mp3");
        map.set_audio_filename(audio);
    } else if (multiplier - 1.0).abs() > 0.001 {
        let bpm = format!("{:.0}", map.bpm());
        let mut ver = map.version().to_string();
        ver.push_str(&format!(" {}x ({bpm}bpm)", format_decimal_trim(multiplier, 2)));
        map.set_version(ver);

        let mut audio = format!("{audio_stem} {multiplier:.3}x");
        if change_pitch {
            audio.push_str(if multiplier < 1.0 {
                " (pitch lowered)"
            } else {
                " (pitch raised)"
            });
        }
        audio.push_str(".mp3");
        map.set_audio_filename(audio);
    }

    let scaled_ar = diff_calc::calculate_multiplied_ar(orig.approach_rate(), multiplier);
    let scaled_od = diff_calc::calculate_multiplied_od(orig.overall_difficulty(), multiplier);
    let mode = orig.mode();

    let mut suffix = String::new();
    if (new.hp_drain_rate() - orig.hp_drain_rate()).abs() > 1e-6 {
        suffix.push_str(&format!(" HP{}", format_decimal_trim(new.hp_drain_rate(), 1)));
    }
    if mode != GameMode::Taiko
        && mode != GameMode::Mania
        && (new.circle_size() - orig.circle_size()).abs() > 1e-6
    {
        suffix.push_str(&format!(" CS{}", format_decimal_trim(new.circle_size(), 1)));
    }
    if mode != GameMode::Taiko
        && mode != GameMode::Mania
        && ((new.approach_rate() - scaled_ar).abs() > 1e-6 || new.approach_rate() > 10.0)
    {
        suffix.push_str(&format!(" AR{}", format_decimal_trim(new.approach_rate(), 1)));
    }
    if (new.overall_difficulty() - scaled_od).abs() > 1e-6 || new.overall_difficulty() > 10.0 {
        suffix.push_str(&format!(" OD{}", format_decimal_trim(new.overall_difficulty(), 1)));
    }
    if no_lns && mode == GameMode::Mania && orig.has_long_notes() {
        suffix.push_str(" NLN");
    } else if full_ln
        && mode == GameMode::Mania
        && (full_ln_settings.override_existing_lns || orig.has_hit_circles())
    {
        suffix.push_str(&full_ln_settings.diff_suffix());
    }
    if no_sv && mode == GameMode::Mania && orig.has_sv() {
        suffix.push_str(" NSV");
    }

    if !suffix.is_empty() {
        let mut ver = map.version().to_string();
        ver.push_str(&suffix);
        map.set_version(ver);
    }

    let artist = normalize_filename_text(map.artist());
    let title = normalize_filename_text(map.title());
    let creator = normalize_filename_text(map.creator());
    let diff = normalize_filename_text(map.version());
    if let Some(dir) = map.filename.parent() {
        map.filename = dir.join(format!("{artist} - {title} ({creator}) [{diff}].osu"));
    }

    let mut tags = map.tags();
    tags.push("osutrainer".to_string());
    map.set_tags(tags);
}

fn should_store_uncompressed(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp3" | "ogg" | "png" | "jpg" | "jpeg" | "webp" | "mp4" | "avi" | "flv" | "mkv" | "zip"
    )
}

fn create_osz_fast(
    song_dir: &Path,
    output_osz: &Path,
    new_osu_name: &str,
    new_osu_bytes: &[u8],
    new_mp3: Option<(&str, &Path)>,
) -> Result<(), String> {
    let file = File::create(output_osz)
        .map_err(|e| format!("Failed to create {}: {e}", output_osz.display()))?;
    let mut zip = ZipWriter::new(file);

    let new_mp3_name_lower = new_mp3.map(|(n, _)| n.to_ascii_lowercase());
    let new_osu_name_lower = new_osu_name.to_ascii_lowercase();

    add_dir_recursive(
        &mut zip,
        song_dir,
        song_dir,
        &new_osu_name_lower,
        new_mp3_name_lower.as_deref(),
    )
    .map_err(|e| format!("Failed to archive song folder: {e}"))?;

    // Write generated .osu straight from memory
    let osu_opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(1));
    zip.start_file(new_osu_name, osu_opts)
        .map_err(|e| format!("Failed to add .osu to archive: {e}"))?;
    zip.write_all(new_osu_bytes)
        .map_err(|e| format!("Failed to write .osu bytes: {e}"))?;

    // Write generated .mp3 stored (already compressed — instant!)
    if let Some((name, path)) = new_mp3 {
        let mp3_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file(name, mp3_opts)
            .map_err(|e| format!("Failed to add .mp3 to archive: {e}"))?;
        let mut src = File::open(path).map_err(|e| format!("Failed to read generated mp3: {e}"))?;
        io::copy(&mut src, &mut zip).map_err(|e| format!("Failed to copy mp3 into archive: {e}"))?;
    }

    zip.finish()
        .map_err(|e| format!("Failed to finalize .osz archive: {e}"))?;
    Ok(())
}

fn add_dir_recursive<W: Write + io::Seek>(
    zip: &mut ZipWriter<W>,
    root: &Path,
    current: &Path,
    skip_osu_lower: &str,
    skip_mp3_lower: Option<&str>,
) -> io::Result<()> {
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let fast_deflate = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(1));

    for entry in fs::read_dir(current)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            add_dir_recursive(zip, root, &path, skip_osu_lower, skip_mp3_lower)?;
            continue;
        }
        let rel = match path.strip_prefix(root) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if current == root {
            let lower = rel_str.to_ascii_lowercase();
            if lower == skip_osu_lower || skip_mp3_lower == Some(lower.as_str()) {
                continue;
            }
        }
        let opts = if should_store_uncompressed(&path) {
            stored
        } else {
            fast_deflate
        };
        zip.start_file(rel_str, opts)?;
        let mut f = File::open(&path)?;
        io::copy(&mut f, zip)?;
    }
    Ok(())
}
