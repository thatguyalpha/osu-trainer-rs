use crate::config;
use crate::editor::BeatmapEditor;
use crate::hotkeys::{self, GlobalHotkeys};
use crate::osu_memory::{OsuUpdate, OsuWatcher};
use crate::types::{
    BadBeatmapReason, EditorState, FullLnSettings, GameMode, HotkeyEvent, HotkeyVk, LnMeasureUnit,
    UnusedMp3Entry, colors, format_decimal_fixed, format_decimal_trim, format_file_size, quantize,
};
use crate::updater::{UpdateStatus, Updater, UpdateStatePayload};
use crossbeam_channel::Receiver;
use egui::{
    Align2, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Rect,
    Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, ViewportCommand, pos2, vec2,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const COMFORTAA_BOLD: &[u8] = include_bytes!("../assets/Comfortaa-Bold.ttf");
const ICON_STANDARD: &[u8] = include_bytes!("../assets/standard.png");
const ICON_TAIKO: &[u8] = include_bytes!("../assets/taiko.png");
const ICON_CATCH: &[u8] = include_bytes!("../assets/catch.png");
const ICON_MANIA: &[u8] = include_bytes!("../assets/mania.png");
const ICON_LOCK: &[u8] = include_bytes!("../assets/lock-solid.png");
const ICON_UNLOCK: &[u8] = include_bytes!("../assets/unlock-solid.png");
const IMG_NOBG: &[u8] = include_bytes!("../assets/nobg.png");
const IMG_GLOW: &[u8] = include_bytes!("../assets/glow.png");
const IMG_APP_ICON: &[u8] = include_bytes!("../assets/oof.ico");

const WIN_WIDTH: f32 = 427.0;
const WIN_HEIGHT_NOT_READY: f32 = 493.0;
const WIN_HEIGHT_READY: f32 = 531.0;
const EXTRAS_HEIGHT: f32 = 162.0;

#[derive(Clone)]
struct Triangle {
    x: f32,
    y: f32,
    speed: f32,
    size: f32,
    shade: usize,
}

struct OsuButtonAnim {
    triangles: Vec<Triangle>,
    size_scale: f32,
    hover_opacity: f32,
    rng_state: u64,
}

impl OsuButtonAnim {
    fn new(seed: u64, count: usize) -> Self {
        let mut s = Self {
            triangles: Vec::with_capacity(count),
            size_scale: 1.0,
            hover_opacity: 0.0,
            rng_state: seed.wrapping_add(0x9E3779B97F4A7C15),
        };
        for _ in 0..count {
            let t = s.make_triangle(true);
            s.triangles.push(t);
        }
        s
    }

    fn next_f32(&mut self) -> f32 {
        // Fast xorshift64*
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        ((x.wrapping_mul(0x2545F4914F6CDD1D) >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn make_triangle(&mut self, initial: bool) -> Triangle {
        let x = self.next_f32();
        let y = if initial { self.next_f32() } else { 1.0 };
        let size = 20.0 + self.next_f32() * 40.0;
        let shade = (self.next_f32() * 24.0) as usize;
        let speed = self.next_f32().max(0.1) * 0.01;
        Triangle {
            x,
            y,
            speed,
            size,
            shade: shade.min(23),
        }
    }

    fn step(&mut self, dt: f32, hovered: bool, pressed: bool) {
        let ticks = (dt * 60.0).min(4.0);
        if pressed && self.size_scale > 0.95 {
            self.size_scale = (self.size_scale - 0.005 * ticks).max(0.95);
        } else if !pressed && self.size_scale < 1.0 {
            self.size_scale = (self.size_scale + 0.025 * ticks).min(1.0);
        }

        if hovered && self.hover_opacity < 48.0 {
            self.hover_opacity = (self.hover_opacity + 16.0 * ticks).min(48.0);
        } else if !hovered && self.hover_opacity > 0.0 {
            self.hover_opacity = (self.hover_opacity - 5.0 * ticks).max(0.0);
        }

        for i in 0..self.triangles.len() {
            if self.triangles[i].y < 0.0 {
                self.triangles[i] = self.make_triangle(false);
            } else {
                self.triangles[i].y -= self.triangles[i].speed * ticks;
            }
        }
    }
}

struct Assets {
    app_icon: TextureHandle,
    nobg: TextureHandle,
    #[allow(dead_code)]
    glow: TextureHandle,
    lock: TextureHandle,
    unlock: TextureHandle,
    mode_icons: [TextureHandle; 4],
}

enum ActiveModal {
    None,
    SongsFolder { input: String },
    RenameProfile { index: usize, input: String },
    Hotkeys { keys: [HotkeyVk; 5], editing: Option<usize>, conflict: Option<usize> },
    FullLnOptions,
    DeleteMp3s { entries: Vec<UnusedMp3Entry>, total_bytes: u64 },
    Message { title: String, body: String },
}

pub struct OsuTrainerApp {
    version: String,
    editor: BeatmapEditor,
    assets: Assets,

    // Cached cover texture for currently loaded beatmap
    cover_path: Option<PathBuf>,
    cover_tex: Option<TextureHandle>,

    // Smooth star rating animation (matches SongDisplay.cs)
    display_stars: f32,
    target_stars: f32,

    // Textbox buffers
    rate_text: String,
    rate_focused_prev: bool,
    new_bpm_text: String,
    new_bpm_focused_prev: bool,

    // UI state
    extras_expanded: bool,
    check_for_updates: bool,
    save_highlight: [f32; 4],
    last_frame: Instant,
    last_window_height: f32,

    // Animated OsuButton states
    btn_reset: OsuButtonAnim,
    btn_create: OsuButtonAnim,
    btn_songs: OsuButtonAnim,
    btn_profiles: [OsuButtonAnim; 4],

    // osu! watcher, global hotkeys & auto-updater
    _watcher: OsuWatcher,
    osu_rx: Receiver<OsuUpdate>,
    hotkeys: GlobalHotkeys,
    hotkey_rx: Receiver<HotkeyEvent>,
    updater: Updater,
    updater_rx: Receiver<UpdateStatePayload>,
    game_running: bool,
    map_select_screen: bool,
    previous_beatmap_read: Option<String>,
    pending_hotkey_create: bool,

    // Dialogs / modals
    modal: ActiveModal,
}

impl OsuTrainerApp {
    pub fn new(cc: &eframe::CreationContext<'_>, base_dir: PathBuf, version: String) -> Self {
        install_fonts(&cc.egui_ctx);
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = colors::FORM_BG;
        visuals.window_fill = colors::FORM_BG;
        visuals.override_text_color = Some(colors::TEXT_BOX_FG);
        visuals.selection.bg_fill = Color32::from_rgb(90, 70, 140);
        cc.egui_ctx.set_visuals(visuals);

        let settings = config::load_settings(&base_dir);
        let check_for_updates = !settings.do_not_check_for_updates;
        let editor = BeatmapEditor::new(base_dir, settings);

        let assets = Assets {
            app_icon: load_tex(&cc.egui_ctx, "app_icon", IMG_APP_ICON),
            nobg: load_tex(&cc.egui_ctx, "nobg", IMG_NOBG),
            glow: load_tex(&cc.egui_ctx, "glow", IMG_GLOW),
            lock: load_tex(&cc.egui_ctx, "lock", ICON_LOCK),
            unlock: load_tex(&cc.egui_ctx, "unlock", ICON_UNLOCK),
            mode_icons: [
                load_tex(&cc.egui_ctx, "mode_osu", ICON_STANDARD),
                load_tex(&cc.egui_ctx, "mode_taiko", ICON_TAIKO),
                load_tex(&cc.egui_ctx, "mode_catch", ICON_CATCH),
                load_tex(&cc.egui_ctx, "mode_mania", ICON_MANIA),
            ],
        };

        let (watcher, osu_rx) = OsuWatcher::start();
        watcher.set_enabled(true);
        let (hotkeys, hotkey_rx) = GlobalHotkeys::start();
        hotkeys.set_hotkeys(editor.settings.hotkeys_array());
        hotkeys.set_active(false);
        let (updater, updater_rx) = Updater::start(check_for_updates);

        let rate_text = format_decimal_fixed(editor.bpm_rate, 2);

        Self {
            version,
            editor,
            assets,
            cover_path: None,
            cover_tex: None,
            display_stars: 0.0,
            target_stars: 0.0,
            rate_text,
            rate_focused_prev: false,
            new_bpm_text: "0".to_string(),
            new_bpm_focused_prev: false,
            extras_expanded: false,
            check_for_updates,
            save_highlight: [0.0; 4],
            last_frame: Instant::now(),
            last_window_height: WIN_HEIGHT_NOT_READY,
            btn_reset: OsuButtonAnim::new(1, 30),
            btn_create: OsuButtonAnim::new(2, 30),
            btn_songs: OsuButtonAnim::new(3, 30),
            btn_profiles: [
                OsuButtonAnim::new(11, 30),
                OsuButtonAnim::new(12, 30),
                OsuButtonAnim::new(13, 30),
                OsuButtonAnim::new(14, 30),
            ],
            _watcher: watcher,
            osu_rx,
            hotkeys,
            hotkey_rx,
            updater,
            updater_rx,
            game_running: false,
            map_select_screen: false,
            previous_beatmap_read: None,
            pending_hotkey_create: false,
            modal: ActiveModal::None,
        }
    }

    fn sync_window_height(&mut self, ctx: &Context) {
        let base = if self.editor.state == EditorState::NotReady {
            WIN_HEIGHT_NOT_READY
        } else {
            WIN_HEIGHT_READY
        };
        let target = base + if self.extras_expanded { EXTRAS_HEIGHT } else { 0.0 };
        if (target - self.last_window_height).abs() > 0.5 {
            self.last_window_height = target;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(WIN_WIDTH, target)));
        }
    }

    fn poll_osu_and_hotkeys(&mut self, ctx: &Context) {
        while let Ok(snap) = self.osu_rx.try_recv() {
            self.game_running = snap.running;
            let on_select = snap.running && snap.status.is_song_select_screen();
            if on_select != self.map_select_screen {
                self.map_select_screen = on_select;
                self.hotkeys.set_active(on_select);
            }
            if self.editor.settings.songs_folder.is_empty()
                && let Some(folder) = snap.exe_songs_folder
                && Path::new(&folder).is_dir()
            {
                self.editor.settings.songs_folder = folder;
                self.editor.save_all_config();
            }
            if let Some((folder_name, osu_file_name)) = snap.beatmap_path
                && self.editor.state != EditorState::GeneratingBeatmap
                && self.map_select_screen
                && !self.editor.settings.songs_folder.is_empty()
                && self.previous_beatmap_read.as_deref() != Some(osu_file_name.as_str())
            {
                self.previous_beatmap_read = Some(osu_file_name.clone());
                let full_path = Path::new(&self.editor.settings.songs_folder)
                    .join(folder_name.trim_end())
                    .join(&osu_file_name);
                if full_path.is_file() {
                    self.editor.request_beatmap_load(full_path);
                }
            }
        }

        while let Ok(ev) = self.hotkey_rx.try_recv() {
            match ev {
                HotkeyEvent::CreateMap => {
                    if self.editor.state == EditorState::Ready && self.editor.new_map_is_different() {
                        hotkeys::play_hotkey_sound();
                        self.trigger_create_map();
                    }
                }
                HotkeyEvent::RunProfile(idx) => {
                    if self.editor.state == EditorState::Ready {
                        self.editor.load_profile(idx);
                        self.sync_textboxes_from_editor();
                        if self.editor.new_map_is_different() {
                            hotkeys::play_hotkey_sound();
                            self.trigger_create_map();
                        }
                    }
                }
            }
        }

        if self.pending_hotkey_create {
            self.pending_hotkey_create = false;
            self.editor.generate_beatmap_async();
        }

        let (changed, gen_err) = self.editor.poll_background();
        if changed {
            self.sync_textboxes_from_editor();
            self.refresh_cover_texture(ctx);
            self.target_stars = self.editor.star_rating as f32;
        }
        if let Some(err) = gen_err {
            self.modal = ActiveModal::Message {
                title: "Generating Map failed".to_string(),
                body: format!("Your map couldn't be generated because of the following error:\n{err}"),
            };
        }
    }

    fn sync_textboxes_from_editor(&mut self) {
        self.rate_text = format_decimal_fixed(self.editor.bpm_rate, 2);
        let (old_bpm, _, _) = self.editor.get_original_bpm_data();
        let new_bpm = if (self.editor.bpm_rate - 1.0).abs() > 0.001 {
            self.editor.get_new_bpm_data().0
        } else {
            old_bpm
        };
        self.new_bpm_text = format!("{:.0}", new_bpm.round());
    }

    fn refresh_cover_texture(&mut self, ctx: &Context) {
        let Some(ref map) = self.editor.original_beatmap else {
            self.cover_path = None;
            self.cover_tex = None;
            return;
        };
        let bg = map.background();
        if bg.trim().is_empty() {
            self.cover_path = None;
            self.cover_tex = None;
            return;
        }
        let Some(dir) = map.filename.parent() else {
            self.cover_path = None;
            self.cover_tex = None;
            return;
        };
        let full = dir.join(bg);
        if self.cover_path.as_ref() == Some(&full) {
            return;
        }
        if !full.is_file() {
            self.cover_path = Some(full);
            self.cover_tex = None;
            return;
        }
        if let Ok(bytes) = std::fs::read(&full)
            && let Ok(img) = image::load_from_memory(&bytes)
        {
            let rgba = img.into_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
            self.cover_tex = Some(ctx.load_texture(
                format!("cover_{}", full.display()),
                color_image,
                TextureOptions::LINEAR,
            ));
        } else {
            self.cover_tex = None;
        }
        self.cover_path = Some(full);
    }

    fn trigger_create_map(&mut self) {
        if let Some(ref new) = self.editor.new_beatmap
            && !self.editor.settings.high_ar_od_message_shown
            && (new.approach_rate() > 10.0 || new.overall_difficulty() > 10.0)
        {
            self.editor.settings.high_ar_od_message_shown = true;
            self.editor.save_all_config();
            self.modal = ActiveModal::Message {
                title: "Note".to_string(),
                body: "You have chosen an AR or OD greater than 10. After this map gets created, make sure to play it with Doubletime.".to_string(),
            };
            self.pending_hotkey_create = true;
            return;
        }
        self.editor.generate_beatmap_async();
    }

    fn draw_title_bar(&mut self, ui: &mut Ui, ctx: &Context, rect: Rect) {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, colors::TITLE_BAR_BG);

        // Icon + title
        let icon_rect = Rect::from_min_size(pos2(rect.left() + 10.0, rect.top() + 7.0), vec2(16.0, 16.0));
        ui.painter().image(
            self.assets.app_icon.id(),
            icon_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        ui.painter().text(
            pos2(rect.left() + 30.0, rect.center().y),
            Align2::LEFT_CENTER,
            format!("osu trainer {}", self.version),
            FontId::proportional(13.0),
            Color32::WHITE,
        );

        // Close, minimize & optional auto-update buttons
        let close_rect = Rect::from_min_size(pos2(rect.right() - 45.0, rect.top()), vec2(45.0, 30.0));
        let min_rect = Rect::from_min_size(pos2(rect.right() - 90.0, rect.top()), vec2(45.0, 30.0));
        let upd_status = self.updater.state().status;
        let show_upd_btn = matches!(upd_status, UpdateStatus::Downloading | UpdateStatus::Downloaded);
        let upd_rect = Rect::from_min_size(pos2(min_rect.left() - 36.0, rect.top()), vec2(36.0, 30.0));
        let drag_right = if show_upd_btn { upd_rect.left() } else { min_rect.left() };
        let drag_rect = Rect::from_min_max(rect.min, pos2(drag_right, rect.bottom()));

        let drag_resp = ui.interact(drag_rect, ui.scope_id().with("title_drag"), Sense::drag());
        if drag_resp.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        if show_upd_btn {
            let upd_ver = self
                .updater
                .state()
                .available_version
                .clone()
                .unwrap_or_default();
            let upd_pct = self.updater.state().download_percent.unwrap_or(0);
            let interactive = upd_status == UpdateStatus::Downloaded;
            let sense = if interactive { Sense::click() } else { Sense::hover() };
            let upd_resp = ui.interact(upd_rect, ui.scope_id().with("update_btn"), sense);

            if interactive && upd_resp.hovered() {
                ui.painter()
                    .rect_filled(upd_rect, CornerRadius::ZERO, Color32::from_rgb(56, 46, 70));
            }
            let uc = upd_rect.center();
            match upd_status {
                UpdateStatus::Downloading => {
                    draw_update_progress_icon(ui.painter(), uc, upd_pct);
                    upd_resp.on_hover_text(format!("Downloading v{upd_ver} · {upd_pct}%"));
                }
                UpdateStatus::Downloaded => {
                    draw_update_ready_icon(ui.painter(), uc, upd_resp.hovered());
                    let clicked = upd_resp.clicked();
                    upd_resp.on_hover_text(format!("v{upd_ver} ready · Click to restart"));
                    if clicked {
                        self.editor.save_all_config();
                        match self.updater.apply_and_restart() {
                            Ok(()) => {
                                ctx.send_viewport_cmd(ViewportCommand::Close);
                            }
                            Err(err) => {
                                self.modal = ActiveModal::Message {
                                    title: "Update failed".to_string(),
                                    body: err,
                                };
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        let min_resp = ui.interact(min_rect, ui.scope_id().with("min_btn"), Sense::click());
        if min_resp.hovered() {
            ui.painter()
                .rect_filled(min_rect, CornerRadius::ZERO, Color32::from_rgb(56, 46, 70));
        }
        let icon_fg = Color32::from_rgb(240, 240, 240);
        let mc = min_rect.center();
        ui.painter().line_segment(
            [pos2(mc.x - 5.5, mc.y + 0.5), pos2(mc.x + 5.5, mc.y + 0.5)],
            Stroke::new(1.2, icon_fg),
        );
        if min_resp.clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }

        let close_resp = ui.interact(close_rect, ui.scope_id().with("close_btn"), Sense::click());
        if close_resp.is_pointer_button_down_on() {
            ui.painter().rect_filled(close_rect, CornerRadius::ZERO, colors::CLOSE_DOWN);
        } else if close_resp.hovered() {
            ui.painter().rect_filled(close_rect, CornerRadius::ZERO, colors::CLOSE_HOVER);
        }
        let cc = close_rect.center();
        let d = 4.5;
        ui.painter().line_segment([pos2(cc.x - d, cc.y - d), pos2(cc.x + d, cc.y + d)], Stroke::new(1.3, icon_fg));
        ui.painter().line_segment([pos2(cc.x + d, cc.y - d), pos2(cc.x - d, cc.y + d)], Stroke::new(1.3, icon_fg));
        if close_resp.clicked() {
            self.editor.save_all_config();
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn draw_song_display(&self, ui: &mut Ui, outer: Rect) {
        ui.painter().rect_filled(outer, CornerRadius::ZERO, colors::TITLE_BAR_BG);

        let rect = outer.shrink(10.0);
        let painter = ui.painter_at(rect);

        // Background cover image
        let tex_opt = if self.editor.state == EditorState::NotReady
            && self.editor.not_ready_reason == BadBeatmapReason::ErrorLoadingBeatmap
        {
            None
        } else if let Some(ref cover) = self.cover_tex {
            Some(cover)
        } else if self.editor.original_beatmap.is_some() {
            Some(&self.assets.nobg)
        } else {
            None
        };

        if let Some(tex) = tex_opt {
            let img_size = tex.resolution_vec2();
            if img_size.x > 0.0 && img_size.y > 0.0 {
                let scale = rect.width() / img_size.x;
                let new_h = img_size.y * scale;
                let draw_rect = Rect::from_center_size(rect.center(), vec2(rect.width(), new_h));
                painter.image(
                    tex.id(),
                    draw_rect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        } else {
            painter.rect_filled(rect, CornerRadius::ZERO, colors::READ_ONLY_BG);
        }

        // Dim overlay rgba(0, 0, 0, 100)
        painter.rect_filled(
            rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(0, 0, 0, 100),
        );

        let (artist, title, diff) = match self.editor.state {
            EditorState::NotReady => match self.editor.not_ready_reason {
                BadBeatmapReason::NoBeatmapLoaded => ("", "", ""),
                BadBeatmapReason::ErrorLoadingBeatmap => ("failed to load beatmap", "", ""),
                BadBeatmapReason::EmptyMap => match &self.editor.original_beatmap {
                    Some(m) => (m.artist(), m.title(), "empty map"),
                    None => ("", "", ""),
                },
            },
            EditorState::Ready | EditorState::GeneratingBeatmap => match &self.editor.original_beatmap {
                Some(m) => (m.artist(), m.title(), m.version()),
                None => ("", "", ""),
            },
        };

        let shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 128);
        let bottom = rect.bottom() - 5.0;

        // Artist
        if !artist.is_empty() {
            let artist_font = FontId::proportional(13.5);
            painter.text(
                pos2(rect.left() + 6.0, bottom + 1.0),
                Align2::LEFT_BOTTOM,
                artist,
                artist_font.clone(),
                shadow,
            );
            painter.text(
                pos2(rect.left() + 6.0, bottom),
                Align2::LEFT_BOTTOM,
                artist,
                artist_font,
                Color32::WHITE,
            );
        }

        // Title (truncated with ellipsis, clear spacing above Artist and below Difficulty pill)
        if !title.is_empty() {
            let title_font = FontId::proportional(19.0);
            let max_w = rect.width() - 16.0;
            let clipped = ellipsize(&painter, title, &title_font, max_w);
            let title_y = bottom - 22.0;
            painter.text(
                pos2(rect.left() + 6.0, title_y + 1.0),
                Align2::LEFT_BOTTOM,
                &clipped,
                title_font.clone(),
                shadow,
            );
            painter.text(
                pos2(rect.left() + 6.0, title_y),
                Align2::LEFT_BOTTOM,
                &clipped,
                title_font,
                Color32::WHITE,
            );
        }

        // Difficulty badge pill (top right)
        if !diff.is_empty() {
            let diff_font = FontId::proportional(11.5);
            let galley = painter.layout_no_wrap(diff.to_string(), diff_font.clone(), Color32::WHITE);
            let pill_w = (galley.size().x + 26.0).min(rect.width() - 12.0);
            let pill_h = galley.size().y + 10.0;
            let pill = Rect::from_min_size(pos2(rect.right() - 5.0 - pill_w, rect.top() + 5.0), vec2(pill_w, pill_h));
            painter.rect_filled(pill, CornerRadius::same(12), shadow);
            let clipped = ellipsize(&painter, diff, &diff_font, pill_w - 16.0);
            painter.text(
                pill.center() + vec2(0.0, 1.0),
                Align2::CENTER_CENTER,
                &clipped,
                diff_font.clone(),
                shadow,
            );
            painter.text(pill.center(), Align2::CENTER_CENTER, &clipped, diff_font, Color32::WHITE);
        }

        // Star rating badge pill (bottom right)
        if self.display_stars > 0.001 {
            let stars = self.display_stars;
            let pill = Rect::from_min_size(pos2(rect.right() - 80.0, rect.bottom() - 27.0), vec2(77.0, 24.0));
            painter.rect_filled(
                pill,
                CornerRadius::same(11),
                Color32::from_rgba_unmultiplied(0, 0, 0, 240),
            );

            let icon_center = pos2(rect.right() - 18.0, rect.bottom() - 15.0);
            if stars >= 6.5 {
                // Soft luminous radial glow so the dark Expert+ icon pops clearly on the black pill
                for (r, a) in [(11.5f32, 35u8), (9.5, 65), (7.8, 105)] {
                    painter.circle_filled(icon_center, r, Color32::from_rgba_unmultiplied(235, 225, 255, a));
                }
            }

            let diff_color = if stars >= 6.5 {
                Color32::from_rgb(20, 18, 26)
            } else {
                colors::get_difficulty_color(stars)
            };
            let mode = self.editor.get_mode().unwrap_or(GameMode::Osu);
            let mode_icon = &self.assets.mode_icons[mode.as_i32().clamp(0, 3) as usize];
            let icon_rect = Rect::from_center_size(icon_center, vec2(16.0, 16.0));
            painter.image(
                mode_icon.id(),
                icon_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                diff_color,
            );

            let text_color = if stars >= 6.5 { Color32::WHITE } else { diff_color };
            painter.text(
                pos2(rect.right() - 30.0, pill.center().y),
                Align2::RIGHT_CENTER,
                format!("{stars:.2}"),
                FontId::proportional(16.5),
                text_color,
            );
        }
    }

    fn draw_difficulty_sliders(&mut self, ui: &mut Ui, outer: Rect) {
        let ready = self.editor.state != EditorState::NotReady;
        let mode = self.editor.get_mode().unwrap_or(GameMode::Osu);
        let cs_ar_enabled = ready && matches!(mode, GameMode::Osu | GameMode::CatchTheBeat);

        let (orig_hp, orig_cs, _orig_ar, _orig_od) = match &self.editor.original_beatmap {
            Some(m) => (m.hp_drain_rate(), m.circle_size(), m.approach_rate(), m.overall_difficulty()),
            None => (0.0, 0.0, 0.0, 0.0),
        };
        let (mut new_hp, mut new_cs, mut new_ar, mut new_od) = match &self.editor.new_beatmap {
            Some(m) => (m.hp_drain_rate(), m.circle_size(), m.approach_rate(), m.overall_difficulty()),
            None => (0.0, 0.0, 0.0, 0.0),
        };
        let scaled_ar = self.editor.get_scaled_ar();
        let scaled_od = self.editor.get_scaled_od();

        ui.painter().rect_filled(outer, CornerRadius::ZERO, colors::FORM_BG);

        let mut hp_changed = false;
        let mut cs_changed = false;
        let mut ar_changed = false;
        let mut od_changed = false;
        let mut hp_lock_toggled = false;
        let mut cs_lock_toggled = false;
        let mut ar_lock_toggled = false;
        let mut od_lock_toggled = false;

        let rows = [
            ("HP", new_hp, orig_hp, 10.0, ready, self.editor.hp_is_locked, false),
            ("CS", new_cs, orig_cs, 10.0, cs_ar_enabled, self.editor.cs_is_locked, false),
            ("AR", new_ar, scaled_ar, 11.0, cs_ar_enabled, self.editor.ar_is_locked, true),
            ("OD", new_od, scaled_od, 11.0, ready, self.editor.od_is_locked, true),
        ];

        let row_h = 28.0;
        let start_y = outer.top() + 5.0;
        for (idx, (label, val, cmp_val, max_v, enabled, locked, magenta_over_10)) in
            rows.into_iter().enumerate()
        {
            let y = start_y + idx as f32 * row_h;
            let row_rect = Rect::from_min_size(pos2(outer.left() + 10.0, y), vec2(WIN_WIDTH - 25.0, row_h));

            // Label
            let label_color = if ready { colors::PALE_BLUE } else { colors::DISABLED };
            ui.painter().text(
                pos2(row_rect.left() + 34.0, row_rect.center().y),
                Align2::RIGHT_CENTER,
                label,
                FontId::proportional(13.5),
                label_color,
            );

            // Value box
            let box_rect = Rect::from_center_size(pos2(row_rect.left() + 58.0, row_rect.center().y), vec2(35.0, 22.0));
            let box_bg = if enabled { colors::READ_ONLY_BG } else { colors::CONTROL_DARK };
            let val_color = if !enabled {
                colors::READ_ONLY_FG
            } else if magenta_over_10 && val > 10.0 + 1e-6 {
                colors::MAGENTA
            } else if val > cmp_val + 1e-6 {
                colors::ACCENT_RED
            } else if val < cmp_val - 1e-6 {
                colors::EASIER
            } else {
                colors::TEXT_BOX_FG
            };
            ui.painter().rect_filled(box_rect, CornerRadius::ZERO, box_bg);
            ui.painter().text(
                box_rect.center(),
                Align2::CENTER_CENTER,
                format_decimal_trim(val, 1),
                FontId::proportional(14.0),
                val_color,
            );

            // Slider
            let slider_rect = Rect::from_min_max(
                pos2(row_rect.left() + 82.0, row_rect.top() + 3.0),
                pos2(row_rect.right() - 48.0, row_rect.bottom() - 3.0),
            );
            let mut cur = val;
            if option_slider(
                ui,
                ui.scope_id().with(("diff_slider", idx)),
                slider_rect,
                &mut cur,
                0.0,
                max_v,
                0.1,
                enabled,
            ) {
                match idx {
                    0 => { new_hp = cur; hp_changed = true; }
                    1 => { new_cs = cur; cs_changed = true; }
                    2 => { new_ar = cur; ar_changed = true; }
                    3 => { new_od = cur; od_changed = true; }
                    _ => {}
                }
            }

            // Lock button
            let lock_rect = Rect::from_center_size(pos2(row_rect.right() - 10.0, row_rect.center().y), vec2(22.0, 22.0));
            if lock_icon_button(
                ui,
                ui.scope_id().with(("diff_lock", idx)),
                lock_rect,
                locked,
                ready,
                &self.assets.lock,
                &self.assets.unlock,
            ) {
                match idx {
                    0 => hp_lock_toggled = true,
                    1 => cs_lock_toggled = true,
                    2 => ar_lock_toggled = true,
                    3 => od_lock_toggled = true,
                    _ => {}
                }
            }
        }

        if hp_changed { self.editor.set_hp(new_hp); }
        if cs_changed { self.editor.set_cs(new_cs); }
        if ar_changed { self.editor.set_ar(new_ar); }
        if od_changed { self.editor.set_od(new_od); }
        if hp_lock_toggled { self.editor.toggle_hp_lock(); }
        if cs_lock_toggled { self.editor.toggle_cs_lock(); }
        if ar_lock_toggled { self.editor.toggle_ar_lock(); }
        if od_lock_toggled { self.editor.toggle_od_lock(); }
    }

    fn draw_middle_panel(&mut self, ui: &mut Ui, dt: f32, outer: Rect) {
        let ready = self.editor.state != EditorState::NotReady;
        let show_profiles = ready;
        ui.painter().rect_filled(outer, CornerRadius::ZERO, colors::FORM_BG);

        let label_color = if ready { colors::PALE_BLUE } else { colors::DISABLED };

        // Row 1: Rate + textbox + slider + HR Circlesize
        let rate_y = outer.top() + 14.0;
        ui.painter().text(
            pos2(outer.left() + 82.0, rate_y),
            Align2::RIGHT_CENTER,
            "Rate",
            FontId::proportional(13.0),
            label_color,
        );

        let rate_box_rect = Rect::from_min_size(pos2(outer.left() + 90.0, rate_y - 10.0), vec2(42.0, 20.0));
        ui.painter().rect_filled(
            rate_box_rect,
            CornerRadius::ZERO,
            if ready { colors::INPUT_DARK_BG } else { colors::CONTROL_DARK },
        );
        if !self.rate_focused_prev {
            self.rate_text = format_decimal_fixed(self.editor.bpm_rate, 2);
        }
        let mut rate_resp_focus = false;
        let mut rate_enter = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(rate_box_rect), |ui| {
            let resp = ui.add_sized(
                rate_box_rect.size(),
                egui::TextEdit::singleline(&mut self.rate_text)
                    .frame(egui::Frame::NONE)
                    .align(Align2::CENTER_CENTER)
                    .text_color(if ready { colors::TEXT_BOX_FG } else { Color32::from_rgb(235, 235, 235) })
                    .font(FontId::proportional(14.0))
                    .interactive(ready),
            );
            rate_resp_focus = resp.has_focus();
            rate_enter = rate_resp_focus && ui.input(|i| i.key_pressed(egui::Key::Enter));
        });
        let rate_blur = self.rate_focused_prev && !rate_resp_focus;
        self.rate_focused_prev = rate_resp_focus;
        if ready && (rate_enter || rate_blur) {
            if let Ok(mult) = self.rate_text.trim().parse::<f64>() {
                self.editor.set_bpm_multiplier(mult);
            }
            self.sync_textboxes_from_editor();
        }

        let bpm_slider_rect = Rect::from_min_size(pos2(outer.left() + 136.0, rate_y - 11.0), vec2(131.0, 23.0));
        let mut rate = self.editor.bpm_rate;
        if option_slider(
            ui,
            ui.scope_id().with("bpm_slider"),
            bpm_slider_rect,
            &mut rate,
            0.5,
            2.0,
            0.01,
            ready,
        ) {
            self.editor.set_bpm_multiplier(rate);
            self.sync_textboxes_from_editor();
        }

        // Row 2: Old BPM
        let old_y = outer.top() + 44.0;
        let (old_bpm, old_min, old_max) = self.editor.get_original_bpm_data();
        let (new_bpm, new_min, new_max) = if (self.editor.bpm_rate - 1.0).abs() > 0.001 {
            self.editor.get_new_bpm_data()
        } else {
            (old_bpm, old_min, old_max)
        };

        ui.painter().text(
            pos2(outer.left() + 82.0, old_y),
            Align2::RIGHT_CENTER,
            "Old BPM",
            FontId::proportional(13.0),
            label_color,
        );
        let old_box_rect = Rect::from_min_size(pos2(outer.left() + 90.0, old_y - 9.0), vec2(42.0, 18.0));
        ui.painter().rect_filled(
            old_box_rect,
            CornerRadius::ZERO,
            if ready { colors::READ_ONLY_BG } else { colors::DISABLED },
        );
        if ready {
            ui.painter().text(
                old_box_rect.center(),
                Align2::CENTER_CENTER,
                format!("{:.0}", old_bpm.round()),
                FontId::proportional(13.0),
                colors::TEXT_BOX_FG,
            );
            if (old_min - old_max).abs() > 0.01 {
                ui.painter().text(
                    pos2(outer.left() + 163.0, old_y),
                    Align2::LEFT_CENTER,
                    format!("({:.0} - {:.0})", old_min.round(), old_max.round()),
                    FontId::proportional(12.0),
                    colors::MUTED_TEXT,
                );
            }
        }

        // Row 3: New BPM (scrollable + spacebar locks)
        let new_y = outer.top() + 73.0;
        ui.painter().text(
            pos2(outer.left() + 82.0, new_y),
            Align2::RIGHT_CENTER,
            "New BPM",
            FontId::proportional(13.0),
            label_color,
        );
        let new_box_rect = Rect::from_min_size(pos2(outer.left() + 90.0, new_y - 9.0), vec2(42.0, 18.0));
        ui.painter().rect_filled(
            new_box_rect,
            CornerRadius::ZERO,
            if ready { colors::INPUT_DARK_BG } else { colors::DISABLED },
        );
        let new_bpm_color = if new_bpm > old_bpm + 0.001 {
            colors::ACCENT_RED
        } else if new_bpm < old_bpm - 0.001 {
            colors::EASIER
        } else {
            colors::TEXT_BOX_FG
        };
        if !self.new_bpm_focused_prev && ready {
            self.new_bpm_text = format!("{:.0}", new_bpm.round());
        }
        let mut new_bpm_focus = false;
        let mut new_bpm_hovered = false;
        let mut nb_enter = false;
        let mut nb_space = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(new_box_rect), |ui| {
            let resp = ui.add_sized(
                new_box_rect.size(),
                egui::TextEdit::singleline(&mut self.new_bpm_text)
                    .frame(egui::Frame::NONE)
                    .align(Align2::CENTER_CENTER)
                    .text_color(if ready { new_bpm_color } else { colors::DISABLED })
                    .font(FontId::proportional(13.0))
                    .interactive(ready),
            );
            new_bpm_focus = resp.has_focus();
            new_bpm_hovered = resp.hovered();
            nb_enter = new_bpm_focus && ui.input(|i| i.key_pressed(egui::Key::Enter));
            nb_space = new_bpm_focus && ui.input(|i| i.key_pressed(egui::Key::Space));
        });
        if ready && new_bpm_hovered {
            let notches = scroll_notches(ui, ui.scope_id().with("new_bpm_scroll"));
            if notches != 0
                && let Ok(mut n) = self.new_bpm_text.trim().parse::<i32>()
            {
                let step = if notches > 0 { 1 } else { -1 };
                for _ in 0..notches.abs() {
                    loop {
                        n += step;
                        if n % 5 == 0 {
                            break;
                        }
                    }
                }
                let (min_bpm, max_bpm) = if old_bpm > 0.0 {
                    (
                        (old_bpm * 0.1).ceil().max(1.0) as i32,
                        (old_bpm * 5.0).floor().max(1.0) as i32,
                    )
                } else {
                    (1, i32::MAX)
                };
                n = n.clamp(min_bpm, max_bpm.max(min_bpm));
                self.editor.set_bpm(n);
                self.sync_textboxes_from_editor();
            }
        }
        let nb_blur = self.new_bpm_focused_prev && !new_bpm_focus;
        self.new_bpm_focused_prev = new_bpm_focus;
        if ready && nb_space {
            self.new_bpm_text = self.new_bpm_text.replace(' ', "");
            self.editor.toggle_bpm_lock();
        }
        if ready && (nb_enter || nb_blur) {
            if let Ok(bpm) = self.new_bpm_text.trim().parse::<i32>() {
                self.editor.set_bpm(bpm);
            }
            self.sync_textboxes_from_editor();
        }

        let bpm_lock_rect = Rect::from_center_size(pos2(outer.left() + 146.0, new_y), vec2(22.0, 22.0));
        if lock_icon_button(
            ui,
            ui.scope_id().with("bpm_lock"),
            bpm_lock_rect,
            self.editor.bpm_is_locked,
            ready,
            &self.assets.lock,
            &self.assets.unlock,
        ) {
            self.editor.toggle_bpm_lock();
        }

        if ready && (old_min - old_max).abs() > 0.01 {
            ui.painter().text(
                pos2(outer.left() + 163.0, new_y),
                Align2::LEFT_CENTER,
                format!("({:.0} - {:.0})", new_min.round(), new_max.round()),
                FontId::proportional(12.0),
                colors::MUTED_TEXT,
            );
        }

        // Right-side checkboxes: HR Circlesize, Scale AR, Scale OD
        let mut hr = self.editor.force_hardrock_circlesize;
        let hr_rect = Rect::from_min_size(pos2(outer.left() + 285.0, outer.top() + 4.0), vec2(132.0, 24.0));
        if osu_checkbox(ui, ui.scope_id().with("hr_check"), hr_rect, "HR Circlesize", &mut hr, false, ready) {
            self.editor.toggle_hr_emulation();
        }

        let mut sc_ar = self.editor.scale_ar;
        let sc_ar_rect = Rect::from_min_size(pos2(outer.left() + 315.0, outer.top() + 33.0), vec2(102.0, 24.0));
        if osu_checkbox(ui, ui.scope_id().with("scale_ar"), sc_ar_rect, "Scale AR", &mut sc_ar, false, ready) {
            self.editor.set_scale_ar(sc_ar);
        }

        let mut sc_od = self.editor.scale_od;
        let sc_od_rect = Rect::from_min_size(pos2(outer.left() + 313.0, outer.top() + 61.0), vec2(104.0, 25.0));
        if osu_checkbox(ui, ui.scope_id().with("scale_od"), sc_od_rect, "Scale OD", &mut sc_od, false, ready) {
            self.editor.set_scale_od(sc_od);
        }

        // User profiles row (only visible when ready)
        if show_profiles {
            let xs = [10.0, 112.0, 214.0, 316.0];
            for i in 0..4 {
                let name = self.editor.user_profiles[i].name.clone();
                let prect = Rect::from_min_size(pos2(outer.left() + xs[i], outer.top() + 92.0), vec2(96.0, 24.0));
                if osu_button(
                    ui,
                    ui.scope_id().with(("profile_btn", i)),
                    prect,
                    &name,
                    "",
                    colors::MEDIUM_PURPLE,
                    Color32::WHITE,
                    Color32::TRANSPARENT,
                    12.0,
                    0.0,
                    true,
                    dt,
                    &mut self.btn_profiles[i],
                ) {
                    self.editor.load_profile(i);
                    self.sync_textboxes_from_editor();
                }

                // Save button with fade animation
                let srect = Rect::from_min_size(pos2(outer.left() + xs[i], outer.top() + 115.0), vec2(96.0, 18.0));
                let sresp = ui.interact(srect, ui.scope_id().with(("save_prof", i)), Sense::click());
                let hl = self.save_highlight[i];
                if hl > 0.0 {
                    let t = 1.0 - hl;
                    let bg = lerp_color32(colors::SAVE_FADE_START, colors::SAVE_FADE_END, t);
                    let fg = lerp_color32(Color32::WHITE, colors::MUTED_TEXT, t);
                    ui.painter().rect_filled(srect, CornerRadius::ZERO, bg);
                    ui.painter().text(
                        srect.center(),
                        Align2::CENTER_CENTER,
                        "Saved!",
                        FontId::proportional(10.5),
                        fg,
                    );
                    self.save_highlight[i] = (hl - 0.03 * dt * 60.0).max(0.0);
                } else {
                    if sresp.hovered() {
                        ui.painter().rect_filled(srect, CornerRadius::ZERO, colors::SAVE_FADE_END);
                    }
                    ui.painter().text(
                        srect.center(),
                        Align2::CENTER_CENTER,
                        "Save",
                        FontId::proportional(10.5),
                        colors::MUTED_TEXT,
                    );
                }
                if sresp.clicked() {
                    self.editor.save_profile(i);
                    self.save_highlight[i] = 1.0;
                }

                // Rename button
                let rrect = Rect::from_min_size(pos2(outer.left() + xs[i], outer.top() + 132.0), vec2(96.0, 18.0));
                let rresp = ui.interact(rrect, ui.scope_id().with(("rename_prof", i)), Sense::click());
                if rresp.hovered() {
                    ui.painter().rect_filled(rrect, CornerRadius::ZERO, colors::SAVE_FADE_END);
                }
                ui.painter().text(
                    rrect.center(),
                    Align2::CENTER_CENTER,
                    "Rename",
                    FontId::proportional(10.5),
                    colors::MUTED_TEXT,
                );
                if rresp.clicked() {
                    self.modal = ActiveModal::RenameProfile {
                        index: i,
                        input: self.editor.user_profiles[i].name.clone(),
                    };
                }
            }
        }

        // "▶ More!" / "▼ Less" button (vector triangle so it never renders tofu)
        let more_rect = Rect::from_min_size(pos2(outer.left(), outer.bottom() - 20.0), vec2(WIN_WIDTH, 20.0));
        let more_resp = ui.interact(more_rect, ui.scope_id().with("more_btn"), Sense::click());
        let more_bg = if more_resp.hovered() {
            Color32::from_rgb(48, 36, 62)
        } else {
            colors::TITLE_BAR_BG
        };
        ui.painter().rect_filled(more_rect, CornerRadius::ZERO, more_bg);
        let more_label = if self.extras_expanded { "Less" } else { "More!" };
        let more_font = FontId::proportional(10.0);
        let galley = ui.painter().layout_no_wrap(more_label.to_string(), more_font.clone(), colors::PALE_BLUE);
        let total_w = 10.0 + galley.size().x;
        let start_x = more_rect.center().x - total_w * 0.5;
        let cy = more_rect.center().y;
        let tri = if self.extras_expanded {
            vec![pos2(start_x, cy - 2.5), pos2(start_x + 6.0, cy - 2.5), pos2(start_x + 3.0, cy + 2.5)]
        } else {
            vec![pos2(start_x + 1.0, cy - 3.0), pos2(start_x + 6.0, cy), pos2(start_x + 1.0, cy + 3.0)]
        };
        ui.painter().add(egui::Shape::convex_polygon(tri, colors::PALE_BLUE, Stroke::NONE));
        ui.painter().text(
            pos2(start_x + 10.0, cy),
            Align2::LEFT_CENTER,
            more_label,
            more_font,
            colors::PALE_BLUE,
        );
        if more_resp.clicked() {
            self.extras_expanded = !self.extras_expanded;
        }
    }

    fn draw_extras_panel(&mut self, ui: &mut Ui, outer: Rect) {
        if !self.extras_expanded {
            return;
        }
        let ready = self.editor.state != EditorState::NotReady;
        ui.painter().rect_filled(outer, CornerRadius::ZERO, colors::EXTRAS_BG);

        let mut cp = self.editor.change_pitch;
        if osu_checkbox(
            ui,
            ui.scope_id().with("change_pitch"),
            Rect::from_min_size(pos2(outer.left() + 2.0, outer.top() + 9.0), vec2(130.0, 24.0)),
            "Change pitch",
            &mut cp,
            true,
            ready,
        ) {
            self.editor.toggle_change_pitch();
        }

        let mut ns = self.editor.no_spinners;
        if osu_checkbox(
            ui,
            ui.scope_id().with("no_spinners"),
            Rect::from_min_size(pos2(outer.left() + 2.0, outer.top() + 39.0), vec2(124.0, 24.0)),
            "No spinners",
            &mut ns,
            true,
            ready,
        ) {
            self.editor.toggle_no_spinners();
        }

        let mut hq = self.editor.high_quality_mp3s;
        if osu_checkbox(
            ui,
            ui.scope_id().with("hq_mp3"),
            Rect::from_min_size(pos2(outer.left() + 2.0, outer.top() + 69.0), vec2(155.0, 24.0)),
            "High quality mp3",
            &mut hq,
            true,
            ready,
        ) {
            self.editor.toggle_high_quality_mp3s();
        }

        let is_mania = ready && self.editor.get_mode() == Some(GameMode::Mania);
        let mut nln = self.editor.no_lns;
        if osu_checkbox(
            ui,
            ui.scope_id().with("no_lns"),
            Rect::from_min_size(pos2(outer.left() + 2.0, outer.top() + 99.0), vec2(124.0, 24.0)),
            "No LNs",
            &mut nln,
            true,
            is_mania,
        ) {
            self.editor.toggle_no_lns();
        }

        let mut nsv = self.editor.no_sv;
        if osu_checkbox(
            ui,
            ui.scope_id().with("no_sv"),
            Rect::from_min_size(pos2(outer.left() + 2.0, outer.top() + 129.0), vec2(124.0, 24.0)),
            "No SV",
            &mut nsv,
            true,
            is_mania,
        ) {
            self.editor.toggle_no_sv();
        }

        // Right-side flat buttons: Edit Hotkeys, Delete Unused MP3s, Check for updates, Full LN
        let edit_hk_rect = Rect::from_min_size(pos2(outer.left() + 328.0, outer.top() + 11.0), vec2(89.0, 23.0));
        if flat_link_button(ui, ui.scope_id().with("edit_hk"), edit_hk_rect, "Edit Hotkeys") {
            self.modal = ActiveModal::Hotkeys {
                keys: self.editor.settings.hotkeys_array(),
                editing: None,
                conflict: None,
            };
        }

        let del_rect = Rect::from_min_size(pos2(outer.left() + 280.0, outer.top() + 38.0), vec2(137.0, 23.0));
        if flat_link_button(ui, ui.scope_id().with("del_mp3"), del_rect, "Delete Unused MP3s") {
            if self.game_running {
                self.modal = ActiveModal::Message {
                    title: "osu! is running".to_string(),
                    body: "Please close osu! first then try again.".to_string(),
                };
            } else {
                let entries = config::get_unused_mp3s(&self.editor.settings.songs_folder);
                let total_bytes = entries.iter().map(|e| e.size_bytes).sum();
                self.modal = ActiveModal::DeleteMp3s {
                    entries,
                    total_bytes,
                };
            }
        }

        let mut upd = self.check_for_updates;
        if osu_checkbox(
            ui,
            ui.scope_id().with("updates_check"),
            Rect::from_min_size(pos2(outer.left() + 265.0, outer.top() + 69.0), vec2(160.0, 24.0)),
            "Check for updates",
            &mut upd,
            false,
            true,
        ) {
            self.check_for_updates = upd;
            self.editor.settings.do_not_check_for_updates = !upd;
            self.updater.set_enabled(upd);
            self.editor.save_all_config();
        }

        let mut fln = self.editor.full_ln;
        if osu_checkbox(
            ui,
            ui.scope_id().with("full_ln"),
            Rect::from_min_size(pos2(outer.left() + 265.0, outer.top() + 99.0), vec2(160.0, 24.0)),
            "Full LN",
            &mut fln,
            false,
            is_mania,
        ) {
            self.editor.toggle_full_ln();
        }

        let fln_summary = self.editor.full_ln_settings.summary();
        let fln_galley = ui.painter().layout_no_wrap(
            fln_summary.clone(),
            FontId::proportional(11.5),
            colors::PALE_BLUE,
        );
        let fln_w = (fln_galley.size().x + 12.0).max(60.0);
        let fln_opts_rect = Rect::from_min_size(
            pos2(outer.left() + 417.0 - fln_w, outer.top() + 129.0),
            vec2(fln_w, 24.0),
        );
        if flat_link_button(ui, ui.scope_id().with("full_ln_opts"), fln_opts_rect, &fln_summary) {
            self.modal = ActiveModal::FullLnOptions;
        }
    }

    fn draw_bottom_panel(&mut self, ui: &mut Ui, dt: f32, outer: Rect) {
        let ready = self.editor.state == EditorState::Ready;
        let not_ready = self.editor.state == EditorState::NotReady;
        let generating = self.editor.state == EditorState::GeneratingBeatmap;
        let can_act = ready && self.editor.new_map_is_different();
        ui.painter().rect_filled(outer, CornerRadius::ZERO, colors::FORM_BG);

        if not_ready {
            let srect = Rect::from_min_size(pos2(outer.left() + 10.0, outer.top() + 4.0), vec2(407.0, 28.0));
            if osu_button(
                ui,
                ui.scope_id().with("songs_folder_btn"),
                srect,
                "Songs Folder",
                "",
                colors::DARK_GOLDENROD,
                Color32::WHITE,
                Color32::TRANSPARENT,
                12.5,
                0.0,
                true,
                dt,
                &mut self.btn_songs,
            ) {
                self.modal = ActiveModal::SongsFolder {
                    input: self.editor.settings.songs_folder.clone(),
                };
            }
        }

        let reset_rect = Rect::from_min_size(pos2(outer.left() + 10.0, outer.bottom() - 73.0), vec2(130.0, 61.0));
        if osu_button(
            ui,
            ui.scope_id().with("reset_btn"),
            reset_rect,
            "Reset",
            "",
            if can_act { colors::STEEL_BLUE } else { colors::TEXT_BOX_BG },
            if can_act { Color32::WHITE } else { colors::DISABLED },
            Color32::TRANSPARENT,
            16.0,
            0.0,
            can_act,
            dt,
            &mut self.btn_reset,
        ) {
            self.editor.reset_beatmap();
            self.sync_textboxes_from_editor();
        }

        let create_rect = Rect::from_min_size(pos2(outer.left() + 146.0, outer.bottom() - 73.0), vec2(271.0, 62.0));
        let subtext = format!("Ctrl+Shift+{}", self.editor.settings.hotkey_create_map.label());
        if osu_button(
            ui,
            ui.scope_id().with("create_btn"),
            create_rect,
            if generating { "Working..." } else { "Create Map" },
            &subtext,
            if can_act { colors::ACCENT_PINK_2 } else { colors::TEXT_BOX_BG },
            if can_act { Color32::WHITE } else { colors::DISABLED },
            if can_act { colors::PLUM } else { colors::DISABLED },
            16.0,
            -4.0,
            can_act,
            dt,
            &mut self.btn_create,
        ) {
            self.trigger_create_map();
        }
    }

    fn draw_modals(&mut self, ctx: &Context) {
        let mut close_modal = false;
        let mut save_hotkeys: Option<[HotkeyVk; 5]> = None;
        let mut rename_result: Option<(usize, String)> = None;
        let mut songs_folder_result: Option<String> = None;
        let mut delete_entries: Option<Vec<UnusedMp3Entry>> = None;
        let mut follow_up_msg: Option<(String, String)> = None;

        match &mut self.modal {
            ActiveModal::None => {}
            ActiveModal::SongsFolder { input } => {
                egui::Window::new("Songs Folder")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                    .fixed_size(vec2(380.0, 100.0))
                    .show(ctx, |ui| {
                        ui.label("You normally don't have to change this unless you store your songs in a special location.");
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(input).desired_width(290.0));
                            if ui.button("Browse...").clicked()
                                && let Some(folder) = rfd::FileDialog::new().pick_folder()
                            {
                                *input = folder.to_string_lossy().to_string();
                            }
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Confirm").clicked() {
                                    songs_folder_result = Some(input.clone());
                                    close_modal = true;
                                }
                                if ui.button("Cancel").clicked() {
                                    close_modal = true;
                                }
                            });
                        });
                    });
            }
            ActiveModal::RenameProfile { index, input } => {
                let idx = *index;
                egui::Window::new("Rename")
                    .collapsible(false)
                    .resizable(false)
                    .title_bar(false)
                    .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                    .fixed_size(vec2(170.0, 62.0))
                    .show(ctx, |ui| {
                        let resp = ui.add(egui::TextEdit::singleline(input).desired_width(160.0));
                        resp.request_focus();
                        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close_modal = true;
                            }
                            if ui.button("Rename").clicked() || enter {
                                rename_result = Some((idx, input.clone()));
                                close_modal = true;
                            }
                        });
                    });
            }
            ActiveModal::Hotkeys {
                keys,
                editing,
                conflict,
            } => {
                egui::Window::new("Rebind Hotkeys")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                    .fixed_size(vec2(315.0, 195.0))
                    .show(ctx, |ui| {
                        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                            if editing.is_some() {
                                *editing = None;
                                *conflict = None;
                            } else {
                                save_hotkeys = Some(*keys);
                                close_modal = true;
                            }
                        }

                        if let Some(which) = *editing {
                            let pressed = ctx.input(|i| {
                                i.events.iter().find_map(|ev| match ev {
                                    egui::Event::Key {
                                        key,
                                        pressed: true,
                                        repeat: false,
                                        ..
                                    } => HotkeyVk::from_egui_key(*key),
                                    _ => None,
                                })
                            });
                            if let Some(vk) = pressed {
                                let mut hit_conflict = None;
                                if (1..=4).contains(&which) {
                                    for i in 1..=4 {
                                        if i != which && keys[i] == vk {
                                            hit_conflict = Some(i);
                                            break;
                                        }
                                    }
                                }
                                if let Some(c) = hit_conflict {
                                    *conflict = Some(c);
                                } else {
                                    keys[which] = vk;
                                    *editing = None;
                                    *conflict = None;
                                }
                            }
                        }

                        let entries = [
                            (1usize, "Execute Profile 1", "Alt + Shift + "),
                            (2usize, "Execute Profile 2", "Alt + Shift + "),
                            (3usize, "Execute Profile 3", "Alt + Shift + "),
                            (4usize, "Execute Profile 4", "Alt + Shift + "),
                            (0usize, "Generate Map", "Ctrl + Shift + "),
                        ];
                        for (idx, desc, prefix) in entries {
                            ui.horizontal(|ui| {
                                ui.colored_label(colors::PALE_BLUE, format!("{desc:<18}"));
                                ui.colored_label(colors::MUTED_TEXT, format!("{prefix:>14}"));
                                let fg = if *conflict == Some(idx) {
                                    Color32::RED
                                } else if editing.is_some() && *editing != Some(idx) {
                                    Color32::DARK_GRAY
                                } else {
                                    colors::HOTKEY_YELLOW
                                };
                                let btn = egui::Button::new(
                                    egui::RichText::new(keys[idx].label()).color(fg).strong(),
                                )
                                .min_size(vec2(28.0, 24.0));
                                if ui.add(btn).clicked() && editing.is_none() {
                                    *editing = Some(idx);
                                    *conflict = None;
                                }
                                if *editing == Some(idx) {
                                    ui.colored_label(colors::HOTKEY_YELLOW, "press a key...");
                                }
                            });
                        }
                        ui.add_space(6.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Done").clicked() {
                                save_hotkeys = Some(*keys);
                                close_modal = true;
                            }
                        });
                    });
            }
            ActiveModal::FullLnOptions => {
                let mut next_settings = self.editor.full_ln_settings;
                let mut changed = false;
                egui::Window::new("Full LN Settings")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                    .fixed_size(vec2(380.0, 215.0))
                    .show(ctx, |ui| {
                        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close_modal = true;
                        }

                        ui.colored_label(colors::PALE_BLUE, "Mode");
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(next_settings.override_existing_lns, "FLN (override LNs)")
                                .clicked()
                                && !next_settings.override_existing_lns
                            {
                                next_settings.override_existing_lns = true;
                                changed = true;
                            }
                            if ui
                                .selectable_label(!next_settings.override_existing_lns, "INV (keep existing LNs)")
                                .clicked()
                                && next_settings.override_existing_lns
                            {
                                next_settings.override_existing_lns = false;
                                changed = true;
                            }
                        });

                        ui.add_space(8.0);
                        ui.colored_label(colors::PALE_BLUE, "Release Gap");
                        changed |= full_ln_measure_row(
                            ui,
                            "gap",
                            &mut next_settings.gap_value,
                            &mut next_settings.gap_unit,
                        );

                        ui.add_space(8.0);
                        ui.colored_label(colors::PALE_BLUE, "Minimum LN Length");
                        changed |= full_ln_measure_row(
                            ui,
                            "min_len",
                            &mut next_settings.min_len_value,
                            &mut next_settings.min_len_unit,
                        );

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Defaults").clicked() {
                                next_settings = FullLnSettings::default();
                                changed = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Done").clicked() {
                                    close_modal = true;
                                }
                            });
                        });
                    });

                if changed {
                    self.editor.set_full_ln_settings(next_settings);
                    self.editor.save_all_config();
                }
            }
            ActiveModal::DeleteMp3s {
                entries,
                total_bytes,
            } => {
                egui::Window::new("Delete MP3s")
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                    .fixed_size(vec2(395.0, 280.0))
                    .show(ctx, |ui| {
                        ui.label("When you delete generated beatmaps, their mp3s will appear here.\nTip: Try searching for \"osutrainer\" in game");
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height(175.0).show(ui, |ui| {
                            egui::Grid::new("unused_mp3_grid")
                                .striped(true)
                                .min_col_width(55.0)
                                .show(ui, |ui| {
                                    ui.strong("File");
                                    ui.strong("Date");
                                    ui.strong("Size");
                                    ui.end_row();
                                    for e in entries.iter() {
                                        ui.label(&e.relative_path);
                                        ui.label(&e.created_date);
                                        ui.label(format_file_size(e.size_bytes));
                                        ui.end_row();
                                    }
                                });
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(format!("Total: {} to be deleted", format_file_size(*total_bytes)));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Delete").clicked() {
                                    delete_entries = Some(entries.clone());
                                    close_modal = true;
                                }
                                if ui.button("Cancel").clicked() {
                                    close_modal = true;
                                }
                            });
                        });
                    });
            }
            ActiveModal::Message { title, body } => {
                let title_str = title.clone();
                let body_str = body.clone();
                egui::Window::new(title_str)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                    .fixed_size(vec2(340.0, 140.0))
                    .show(ctx, |ui| {
                        ui.label(body_str);
                        ui.add_space(10.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("OK").clicked() {
                                close_modal = true;
                            }
                        });
                    });
            }
        }

        if close_modal {
            self.modal = ActiveModal::None;
        }
        if let Some(keys) = save_hotkeys {
            self.editor.settings.set_hotkeys_array(keys);
            self.hotkeys.set_hotkeys(keys);
            self.editor.save_all_config();
        }
        if let Some((idx, name)) = rename_result {
            self.editor.rename_profile(idx, name);
            self.editor.save_all_config();
        }
        if let Some(folder) = songs_folder_result {
            let trimmed = folder.trim_end_matches(['\\', '/']).to_string();
            if !Path::new(&trimmed).is_dir() {
                follow_up_msg = Some((
                    "Songs Folder".to_string(),
                    "Could not find that directory. Make sure it was typed correctly and that it actually exists.".to_string(),
                ));
            } else {
                self.editor.settings.songs_folder = trimmed;
                self.editor.save_all_config();
            }
        }
        if let Some(entries) = delete_entries {
            let mut deleted = 0usize;
            for e in &entries {
                if std::fs::remove_file(&e.full_path).is_ok() {
                    deleted += 1;
                }
            }
            config::clean_up_manifest_file(&self.editor.settings.songs_folder);
            if deleted > 0 {
                follow_up_msg = Some(("Success".to_string(), format!("Deleted {deleted} file(s).")));
            }
        }
        if let Some((title, body)) = follow_up_msg {
            self.modal = ActiveModal::Message { title, body };
        }
    }
}

impl eframe::App for OsuTrainerApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().clamp(0.001, 0.05);
        self.last_frame = now;

        // Poll osu! memory, global hotkeys, updater, and background threads
        self.poll_osu_and_hotkeys(&ctx);
        while let Ok(upd) = self.updater_rx.try_recv() {
            self.updater.apply_event(upd);
        }

        // Smooth star rating interpolation matching SongDisplay.cs (0.4 per 33ms)
        if (self.target_stars - self.display_stars).abs() > 0.001 {
            let alpha = 1.0 - (1.0f32 - 0.4).powf(dt / 0.033);
            self.display_stars += (self.target_stars - self.display_stars) * alpha;
        } else {
            self.display_stars = self.target_stars;
        }

        self.sync_window_height(&ctx);

        // Outer borderless panel with exact pixel-positioned sub-panels (zero cursor drift)
        let frame = egui::Frame::new().fill(colors::FORM_BG).inner_margin(0.0);
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            let full = ui.max_rect();
            let mut y = full.top();
            let title_rect = Rect::from_min_size(pos2(full.left(), y), vec2(WIN_WIDTH, 30.0));
            y += 30.0;
            let song_rect = Rect::from_min_size(pos2(full.left(), y), vec2(WIN_WIDTH, 121.0));
            y += 121.0;
            let diff_rect = Rect::from_min_size(pos2(full.left(), y), vec2(WIN_WIDTH, 121.0));
            y += 121.0;
            let middle_h = if self.editor.state == EditorState::NotReady {
                110.0
            } else {
                179.0
            };
            let middle_rect = Rect::from_min_size(pos2(full.left(), y), vec2(WIN_WIDTH, middle_h));
            y += middle_h;
            let extras_rect = Rect::from_min_size(pos2(full.left(), y), vec2(WIN_WIDTH, EXTRAS_HEIGHT));
            if self.extras_expanded {
                y += EXTRAS_HEIGHT;
            }
            let bottom_rect = Rect::from_min_max(pos2(full.left(), y), pos2(full.left() + WIN_WIDTH, full.bottom()));

            self.draw_title_bar(ui, &ctx, title_rect);
            self.draw_song_display(ui, song_rect);
            self.draw_difficulty_sliders(ui, diff_rect);
            self.draw_middle_panel(ui, dt, middle_rect);
            self.draw_extras_panel(ui, extras_rect);
            self.draw_bottom_panel(ui, dt, bottom_rect);

            // Subtle crisp 1px outer frame around borderless window
            ui.painter().rect_stroke(
                full,
                CornerRadius::ZERO,
                Stroke::new(1.0, Color32::from_rgb(24, 20, 34)),
                StrokeKind::Inside,
            );
        });

        self.draw_modals(&ctx);

        // 60 FPS for silky smooth animated OsuButton triangles & star fade
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.editor.save_all_config();
    }
}

fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "comfortaa_bold".to_string(),
        Arc::new(FontData::from_static(COMFORTAA_BOLD)),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "comfortaa_bold".to_string());
    ctx.set_fonts(fonts);
}

fn load_tex(ctx: &Context, name: &str, bytes: &[u8]) -> TextureHandle {
    let img = image::load_from_memory(bytes)
        .expect("embedded asset must decode")
        .into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let ci = egui::ColorImage::from_rgba_unmultiplied(size, &img);
    ctx.load_texture(name, ci, TextureOptions::LINEAR)
}

fn ellipsize(painter: &egui::Painter, text: &str, font: &FontId, max_width: f32) -> String {
    let g = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
    if g.size().x <= max_width {
        return text.to_string();
    }
    let mut s = text.to_string();
    while !s.is_empty() {
        s.pop();
        let candidate = format!("{s}...");
        let cg = painter.layout_no_wrap(candidate.clone(), font.clone(), Color32::WHITE);
        if cg.size().x <= max_width {
            return candidate;
        }
    }
    "...".to_string()
}

fn lerp_color32(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t).round() as u8,
    )
}

/// Exact `.NET System.Windows.Forms.ControlPaint.Dark(c, 0.01)` / `Light(c, 0.01)` ranges
/// used by `OsuButton.GenerateColors` (matching C# down to the RGB byte).
fn button_triangle_palette(base: Color32) -> (Color32, Color32) {
    match (base.r(), base.g(), base.b()) {
        (147, 112, 219) => (Color32::from_rgb(87, 45, 174), Color32::from_rgb(148, 113, 219)),  // MediumPurple
        (197, 51, 131) => (Color32::from_rgb(132, 34, 88), Color32::from_rgb(198, 51, 132)),    // AccentPink2
        (70, 130, 180) => (Color32::from_rgb(47, 86, 119), Color32::from_rgb(70, 131, 181)),    // SteelBlue
        (184, 134, 11) => (Color32::from_rgb(122, 88, 7), Color32::from_rgb(185, 133, 11)),     // DarkGoldenrod
        _ => (adjust_brightness(base, 0.67), base),
    }
}

fn adjust_brightness(c: Color32, factor: f32) -> Color32 {
    Color32::from_rgb(
        ((c.r() as f32 * factor).round().clamp(0.0, 255.0)) as u8,
        ((c.g() as f32 * factor).round().clamp(0.0, 255.0)) as u8,
        ((c.b() as f32 * factor).round().clamp(0.0, 255.0)) as u8,
    )
}

/// Converts discrete mouse-wheel events (or trackpad point deltas) into exact
/// integer notches so each physical wheel click steps by exactly 1 increment.
fn scroll_notches(ui: &Ui, id: egui::Id) -> i32 {
    let mut line_notches = 0i32;
    let mut point_delta = 0.0f32;
    ui.input(|i| {
        for ev in &i.events {
            if let egui::Event::MouseWheel { unit, delta, .. } = ev {
                match unit {
                    egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => {
                        if delta.y > 0.0 {
                            line_notches += 1;
                        } else if delta.y < 0.0 {
                            line_notches -= 1;
                        }
                    }
                    egui::MouseWheelUnit::Point => {
                        point_delta += delta.y;
                    }
                }
            }
        }
    });

    if line_notches != 0 {
        // Clear any leftover trackpad remainder on discrete wheel input
        ui.ctx().data_mut(|d| d.remove::<f32>(id));
        return line_notches;
    }

    if point_delta.abs() > 0.0 {
        const POINTS_PER_NOTCH: f32 = 32.0;
        let mut acc = ui.ctx().data(|d| d.get_temp::<f32>(id).unwrap_or(0.0));
        acc += point_delta;
        let notches = (acc / POINTS_PER_NOTCH).trunc() as i32;
        acc -= notches as f32 * POINTS_PER_NOTCH;
        ui.ctx().data_mut(|d| d.insert_temp(id, acc));
        return notches;
    }

    0
}

#[allow(clippy::too_many_arguments)]
fn option_slider(
    ui: &mut Ui,
    id: egui::Id,
    rect: Rect,
    value: &mut f64,
    min: f64,
    max: f64,
    step: f64,
    enabled: bool,
) -> bool {
    let hit_rect = rect.shrink2(vec2(0.0, 2.0));
    let resp = ui.interact(
        hit_rect,
        id,
        if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );

    let start_x = rect.left() + 11.0;
    let end_x = rect.right() - 11.0;
    let track_w = (end_x - start_x).max(1.0);
    let cy = rect.center().y;

    let mut changed = false;
    if enabled {
        if (resp.dragged() || resp.clicked())
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let pct = ((pos.x - start_x) / track_w).clamp(0.0, 1.0) as f64;
            let raw = min + (max - min) * pct;
            let q = quantize(raw, step).clamp(min, max);
            if (q - *value).abs() > 1e-6 {
                *value = q;
                changed = true;
            }
        }
        if resp.hovered() {
            let notches = scroll_notches(ui, id.with("scroll"));
            if notches != 0 {
                let delta = notches as f64 * step;
                let q = quantize((*value + delta).clamp(min, max), step).clamp(min, max);
                if (q - *value).abs() > 1e-6 {
                    *value = q;
                    changed = true;
                }
            }
        }
    }

    // Track line
    ui.painter().line_segment(
        [pos2(start_x, cy), pos2(end_x, cy)],
        Stroke::new(4.0, colors::SLIDER_BODY),
    );

    if enabled {
        let pct = ((*value - min) / (max - min)).clamp(0.0, 1.0) as f32;
        let nx = start_x + track_w * pct;
        let nipple_center = pos2(nx, cy);
        let over_nipple = resp
            .hover_pos()
            .map(|p| (p - nipple_center).length() <= 10.5)
            .unwrap_or(false);
        let active = over_nipple || resp.dragged();
        let radius = if active { 9.0 } else { 7.5 };
        let fill = if resp.dragged() {
            colors::SLIDER_NIPPLE
        } else {
            colors::FORM_BG
        };
        let stroke_color = if active {
            colors::SLIDER_NIPPLE
        } else {
            colors::SLIDER_NIPPLE_IDLE
        };
        ui.painter().circle(
            nipple_center,
            radius,
            fill,
            Stroke::new(1.5, stroke_color),
        );
    }

    changed
}

fn lock_icon_button(
    ui: &mut Ui,
    id: egui::Id,
    rect: Rect,
    locked: bool,
    enabled: bool,
    lock_tex: &TextureHandle,
    unlock_tex: &TextureHandle,
) -> bool {
    let resp = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
    if locked {
        ui.painter().circle_filled(rect.center(), 10.5, Color32::from_rgb(72, 68, 92));
    } else if enabled && resp.hovered() {
        ui.painter().circle_filled(rect.center(), 10.5, Color32::from_rgb(56, 52, 74));
    }
    let tex = if locked { lock_tex } else { unlock_tex };
    let tint = if !enabled {
        colors::DISABLED
    } else if locked {
        Color32::WHITE
    } else {
        Color32::from_rgb(195, 195, 215)
    };
    let icon_rect = Rect::from_center_size(rect.center(), vec2(12.0, 12.0));
    ui.painter().image(
        tex.id(),
        icon_rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        tint,
    );
    enabled && resp.clicked()
}

fn osu_checkbox(
    ui: &mut Ui,
    id: egui::Id,
    rect: Rect,
    text: &str,
    checked: &mut bool,
    text_on_right: bool,
    enabled: bool,
) -> bool {
    let resp = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && resp.hovered();

    let pill_w = 23.0;
    let pill_h = 11.0;
    let pill_x = if text_on_right {
        rect.left() + 10.0
    } else {
        rect.right() - pill_w - 10.0
    };
    let pill_rect = Rect::from_min_size(pos2(pill_x, rect.center().y - pill_h / 2.0), vec2(pill_w, pill_h));

    let label_color = if enabled { colors::PALE_BLUE } else { colors::DISABLED };
    if text_on_right {
        ui.painter().text(
            pos2(pill_rect.right() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(11.5),
            label_color,
        );
    } else {
        ui.painter().text(
            pos2(pill_rect.left() - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            text,
            FontId::proportional(11.5),
            label_color,
        );
    }

    let border_color = if !enabled {
        colors::DISABLED
    } else if hovered {
        colors::CHECK_HOVER
    } else {
        colors::CHECK_ACTIVE
    };
    let fill_color = if *checked {
        border_color
    } else if hovered {
        colors::CHECK_HOVER_FILL
    } else {
        Color32::TRANSPARENT
    };

    ui.painter().rect(
        pill_rect,
        CornerRadius::same(5),
        fill_color,
        Stroke::new(2.0, border_color),
        StrokeKind::Middle,
    );

    if enabled && resp.clicked() {
        *checked = !*checked;
        true
    } else {
        false
    }
}

#[allow(clippy::too_many_arguments)]
fn osu_button(
    ui: &mut Ui,
    id: egui::Id,
    rect: Rect,
    text: &str,
    subtext: &str,
    base_color: Color32,
    text_color: Color32,
    subtext_color: Color32,
    font_size: f32,
    text_y_offset: f32,
    enabled: bool,
    dt: f32,
    anim: &mut OsuButtonAnim,
) -> bool {
    let resp = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    anim.step(dt, hovered, pressed);

    let scaled_size = rect.size() * anim.size_scale;
    let draw_rect = Rect::from_center_size(rect.center(), scaled_size);
    let painter = ui.painter_at(draw_rect);

    painter.rect_filled(draw_rect, CornerRadius::same(4), base_color);

    // Exact .NET ControlPaint.Dark(base, 0.01) / ControlPaint.Light(base, 0.01) palette
    let (dark, light) = button_triangle_palette(base_color);
    for tri in &anim.triangles {
        let sz = tri.size;
        let x = draw_rect.left() + (tri.x * (draw_rect.width() + sz)) - sz * 0.5;
        let y = draw_rect.top() + tri.y * (draw_rect.height() + sz);
        let t = tri.shade as f32 / 25.0;
        let col = lerp_color32(dark, light, t);
        painter.add(egui::Shape::convex_polygon(
            vec![pos2(x, y), pos2(x + sz * 0.5, y - sz), pos2(x + sz, y)],
            col,
            Stroke::NONE,
        ));
    }

    if anim.hover_opacity > 0.5 {
        painter.rect_filled(
            draw_rect,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(255, 255, 255, anim.hover_opacity as u8),
        );
    }

    // Clip rising triangles to a crisp 4px rounded rectangle (matching OsuButton.cs SetClip)
    mask_rounded_corners(&painter, draw_rect, 4.0, colors::FORM_BG);

    let shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 64);
    let text_pos = draw_rect.center() + vec2(0.0, text_y_offset);
    painter.text(
        text_pos + vec2(0.0, 1.0),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(font_size),
        shadow,
    );
    painter.text(
        text_pos,
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(font_size),
        text_color,
    );

    if !subtext.is_empty() {
        let sub_pos = draw_rect.center() + vec2(0.0, 12.0);
        painter.text(
            sub_pos + vec2(0.0, 1.0),
            Align2::CENTER_CENTER,
            subtext,
            FontId::proportional(9.5),
            shadow,
        );
        painter.text(
            sub_pos,
            Align2::CENTER_CENTER,
            subtext,
            FontId::proportional(9.5),
            subtext_color,
        );
    }

    enabled && resp.clicked()
}

fn mask_rounded_corners(painter: &egui::Painter, rect: Rect, radius: f32, bg: Color32) {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    if r <= 0.0 {
        return;
    }
    const SEGMENTS: usize = 8;
    let corners = [
        (pos2(rect.left() - 0.5, rect.top() - 0.5), pos2(rect.left() + r, rect.top() + r), std::f32::consts::PI, std::f32::consts::FRAC_PI_2 * 3.0),
        (pos2(rect.right() + 0.5, rect.top() - 0.5), pos2(rect.right() - r, rect.top() + r), std::f32::consts::FRAC_PI_2 * 3.0, std::f32::consts::TAU),
        (pos2(rect.right() + 0.5, rect.bottom() + 0.5), pos2(rect.right() - r, rect.bottom() - r), 0.0, std::f32::consts::FRAC_PI_2),
        (pos2(rect.left() - 0.5, rect.bottom() + 0.5), pos2(rect.left() + r, rect.bottom() - r), std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
    ];

    let mut mesh = egui::Mesh::default();
    for (corner, center, start_a, end_a) in corners {
        let base_idx = mesh.vertices.len() as u32;
        mesh.colored_vertex(corner, bg);
        for s in 0..=SEGMENTS {
            let t = s as f32 / SEGMENTS as f32;
            let a = start_a + (end_a - start_a) * t;
            mesh.colored_vertex(pos2(center.x + r * a.cos(), center.y + r * a.sin()), bg);
        }
        for s in 0..SEGMENTS {
            mesh.add_triangle(base_idx, base_idx + 1 + s as u32, base_idx + 2 + s as u32);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn full_ln_measure_row(
    ui: &mut Ui,
    id_prefix: &str,
    value: &mut i32,
    unit: &mut LnMeasureUnit,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        for preset in [2, 3, 4, 6, 8] {
            let active = *unit == LnMeasureUnit::BeatSnap && *value == preset;
            if ui
                .selectable_label(active, format!("1/{preset}"))
                .clicked()
                && !active
            {
                *unit = LnMeasureUnit::BeatSnap;
                *value = preset;
                changed = true;
            }
        }
        let is_custom_beat = *unit == LnMeasureUnit::BeatSnap && ![2, 3, 4, 6, 8].contains(value);
        if ui
            .selectable_label(is_custom_beat, "1/N")
            .clicked()
            && *unit != LnMeasureUnit::BeatSnap
        {
            *unit = LnMeasureUnit::BeatSnap;
            *value = 4;
            changed = true;
        }
        if ui
            .selectable_label(*unit == LnMeasureUnit::Ms, "ms")
            .clicked()
            && *unit != LnMeasureUnit::Ms
        {
            *unit = LnMeasureUnit::Ms;
            *value = 50;
            changed = true;
        }

        let (min_v, max_v, prefix, suffix) = match *unit {
            LnMeasureUnit::BeatSnap => (1, 1000, "1/", ""),
            LnMeasureUnit::Ms => (0, 1000, "", "ms"),
        };
        let prev = *value;
        let drag = egui::DragValue::new(value)
            .range(min_v..=max_v)
            .speed(1)
            .prefix(prefix)
            .suffix(suffix);
        if ui.push_id(id_prefix, |ui| ui.add(drag)).inner.changed() && *value != prev {
            changed = true;
        }
    });
    changed
}

fn flat_link_button(ui: &mut Ui, id: egui::Id, rect: Rect, text: &str) -> bool {
    let resp = ui.interact(rect, id, Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(2), Color32::from_rgb(45, 42, 63));
    }
    ui.painter().text(
        pos2(rect.right() - 4.0, rect.center().y),
        Align2::RIGHT_CENTER,
        text,
        FontId::proportional(11.5),
        colors::PALE_BLUE,
    );
    resp.clicked()
}

fn draw_update_progress_icon(painter: &egui::Painter, c: egui::Pos2, percent: u8) {
    let radius = 9.0;
    painter.circle_stroke(
        c,
        radius,
        Stroke::new(1.8, Color32::from_rgba_unmultiplied(255, 255, 255, 56)),
    );

    let frac = (percent.min(100) as f32) / 100.0;
    if frac > 0.01 {
        let segs = ((frac * 32.0).ceil() as usize).max(2);
        let start = -std::f32::consts::FRAC_PI_2;
        let sweep = frac * std::f32::consts::TAU;
        let pts: Vec<egui::Pos2> = (0..=segs)
            .map(|i| {
                let a = start + sweep * (i as f32 / segs as f32);
                pos2(c.x + a.cos() * radius, c.y + a.sin() * radius)
            })
            .collect();
        painter.add(egui::Shape::line(pts, Stroke::new(2.0, colors::PALE_BLUE)));
    }

    // Crisp download arrow centered inside progress ring
    let arrow_col = Color32::from_rgb(240, 240, 240);
    let stroke = Stroke::new(1.6, arrow_col);
    painter.line_segment([pos2(c.x, c.y - 4.0), pos2(c.x, c.y + 3.0)], stroke);
    painter.line_segment([pos2(c.x - 3.0, c.y + 0.3), pos2(c.x, c.y + 3.3)], stroke);
    painter.line_segment([pos2(c.x + 3.0, c.y + 0.3), pos2(c.x, c.y + 3.3)], stroke);
}

fn draw_update_ready_icon(painter: &egui::Painter, c: egui::Pos2, hovered: bool) {
    let fg = if hovered {
        Color32::WHITE
    } else {
        Color32::from_rgb(232, 232, 232)
    };
    let radius = 7.2;
    let stroke = Stroke::new(1.8, fg);

    // Circular restart arc (~290 degrees)
    let start = -0.55_f32;
    let sweep = 5.15_f32;
    let segs = 28usize;
    let pts: Vec<egui::Pos2> = (0..=segs)
        .map(|i| {
            let a = start + sweep * (i as f32 / segs as f32);
            pos2(c.x + a.cos() * radius, c.y + a.sin() * radius)
        })
        .collect();
    painter.add(egui::Shape::line(pts, stroke));

    // Arrowhead at top-right arc start
    let tip = pos2(c.x + start.cos() * radius, c.y + start.sin() * radius);
    painter.line_segment([tip, pos2(tip.x + 0.2, tip.y - 3.8)], stroke);
    painter.line_segment([tip, pos2(tip.x - 3.8, tip.y - 0.5)], stroke);

    // Mint checkmark badge at bottom-right
    let bc = pos2(c.x + 5.8, c.y + 5.2);
    painter.circle_filled(bc, 4.6, colors::EASIER);
    let chk = Stroke::new(1.7, Color32::from_rgb(24, 38, 32));
    painter.line_segment([pos2(bc.x - 2.1, bc.y + 0.1), pos2(bc.x - 0.5, bc.y + 1.6)], chk);
    painter.line_segment([pos2(bc.x - 0.5, bc.y + 1.6), pos2(bc.x + 2.3, bc.y - 1.5)], chk);
}
