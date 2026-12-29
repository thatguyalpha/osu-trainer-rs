use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::types::{FullLnSettings, GameMode, LnMeasureUnit};

#[derive(Debug, Clone, PartialEq)]
pub enum GeneralInfo {
    AudioFilename(String),
    AudioLeadIn(i32),
    PreviewTime(i32),
    Countdown(i32),
    SampleSet(String),
    StackLeniency(f64),
    Mode(i32),
    LetterboxInBreaks(bool),
    UseSkinSprites(bool),
    OverlayPosition(String),
    SkinPreference(String),
    EpilepsyWarning(bool),
    CountdownOffset(i32),
    SpecialStyle(bool),
    WidescreenStoryboard(bool),
    SamplesMatchPlaybackRate(bool),
    Comment(String),
}

impl GeneralInfo {
    fn write_to(&self, out: &mut String) {
        match self {
            Self::AudioFilename(v) => {
                out.push_str("AudioFilename: ");
                out.push_str(v);
            }
            Self::AudioLeadIn(v) => {
                let _ = write!(out, "AudioLeadIn: {v}");
            }
            Self::PreviewTime(v) => {
                let _ = write!(out, "PreviewTime: {v}");
            }
            Self::Countdown(v) => {
                let _ = write!(out, "Countdown: {v}");
            }
            Self::SampleSet(v) => {
                out.push_str("SampleSet: ");
                out.push_str(v);
            }
            Self::StackLeniency(v) => {
                out.push_str("StackLeniency: ");
                write_f64(out, *v);
            }
            Self::Mode(v) => {
                let _ = write!(out, "Mode: {v}");
            }
            Self::LetterboxInBreaks(v) => {
                let _ = write!(out, "LetterboxInBreaks: {}", i32::from(*v));
            }
            Self::UseSkinSprites(v) => {
                let _ = write!(out, "UseSkinSprites: {}", i32::from(*v));
            }
            Self::OverlayPosition(v) => {
                out.push_str("OverlayPosition: ");
                out.push_str(v);
            }
            Self::SkinPreference(v) => {
                out.push_str("SkinPreference: ");
                out.push_str(v);
            }
            Self::EpilepsyWarning(v) => {
                let _ = write!(out, "EpilepsyWarning: {}", i32::from(*v));
            }
            Self::CountdownOffset(v) => {
                let _ = write!(out, "CountdownOffset: {v}");
            }
            Self::SpecialStyle(v) => {
                let _ = write!(out, "SpecialStyle: {}", i32::from(*v));
            }
            Self::WidescreenStoryboard(v) => {
                let _ = write!(out, "WidescreenStoryboard: {}", i32::from(*v));
            }
            Self::SamplesMatchPlaybackRate(v) => {
                let _ = write!(out, "SamplesMatchPlaybackRate: {}", i32::from(*v));
            }
            Self::Comment(c) => out.push_str(c),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum EditorSetting {
    Bookmarks(Vec<i32>),
    DistanceSpacing(f64),
    BeatDivisor(f64),
    GridSize(i32),
    TimelineZoom(f64),
    Comment(String),
}

impl EditorSetting {
    fn write_to(&self, out: &mut String) {
        match self {
            Self::Bookmarks(list) => {
                out.push_str("Bookmarks: ");
                for (i, v) in list.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    let _ = write!(out, "{v}");
                }
            }
            Self::DistanceSpacing(v) => {
                out.push_str("DistanceSpacing: ");
                write_f64(out, *v);
            }
            Self::BeatDivisor(v) => {
                out.push_str("BeatDivisor: ");
                write_f64(out, *v);
            }
            Self::GridSize(v) => {
                let _ = write!(out, "GridSize: {v}");
            }
            Self::TimelineZoom(v) => {
                out.push_str("TimelineZoom: ");
                write_f64(out, *v);
            }
            Self::Comment(c) => out.push_str(c),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum MetadataInfo {
    Title(String),
    TitleUnicode(String),
    Artist(String),
    ArtistUnicode(String),
    Creator(String),
    Version(String),
    Source(String),
    Tags(Vec<String>),
    BeatmapId(i32),
    BeatmapSetId(i32),
    Comment(String),
}

impl MetadataInfo {
    fn write_to(&self, out: &mut String) {
        match self {
            Self::Title(v) => {
                out.push_str("Title:");
                out.push_str(v);
            }
            Self::TitleUnicode(v) => {
                out.push_str("TitleUnicode:");
                out.push_str(v);
            }
            Self::Artist(v) => {
                out.push_str("Artist:");
                out.push_str(v);
            }
            Self::ArtistUnicode(v) => {
                out.push_str("ArtistUnicode:");
                out.push_str(v);
            }
            Self::Creator(v) => {
                out.push_str("Creator:");
                out.push_str(v);
            }
            Self::Version(v) => {
                out.push_str("Version:");
                out.push_str(v);
            }
            Self::Source(v) => {
                out.push_str("Source:");
                out.push_str(v);
            }
            Self::Tags(tags) => {
                out.push_str("Tags:");
                for (i, t) in tags.iter().enumerate() {
                    if i > 0 {
                        out.push(' ');
                    }
                    out.push_str(t);
                }
            }
            Self::BeatmapId(v) => {
                let _ = write!(out, "BeatmapID:{v}");
            }
            Self::BeatmapSetId(v) => {
                let _ = write!(out, "BeatmapSetID:{v}");
            }
            Self::Comment(c) => out.push_str(c),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DifficultySetting {
    HpDrainRate(f64),
    CircleSize(f64),
    OverallDifficulty(f64),
    ApproachRate(f64),
    SliderMultiplier(f64),
    SliderTickRate(f64),
    Comment(String),
}

impl DifficultySetting {
    fn write_to(&self, out: &mut String) {
        match self {
            Self::HpDrainRate(v) => {
                out.push_str("HPDrainRate:");
                write_f64(out, *v);
            }
            Self::CircleSize(v) => {
                out.push_str("CircleSize:");
                write_f64(out, *v);
            }
            Self::OverallDifficulty(v) => {
                out.push_str("OverallDifficulty:");
                write_f64(out, *v);
            }
            Self::ApproachRate(v) => {
                out.push_str("ApproachRate:");
                write_f64(out, *v);
            }
            Self::SliderMultiplier(v) => {
                out.push_str("SliderMultiplier:");
                write_f64(out, *v);
            }
            Self::SliderTickRate(v) => {
                out.push_str("SliderTickRate:");
                write_f64(out, *v);
            }
            Self::Comment(c) => out.push_str(c),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BackgroundEvent {
    pub start_time: i32,
    pub filename: String,
    pub x_offset: i32,
    pub y_offset: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoEvent {
    pub start_time: i32,
    pub filename: String,
    pub x_offset: i32,
    pub y_offset: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BreakEvent {
    pub start_time: i32,
    pub end_time: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BeatmapEvent {
    Background(BackgroundEvent),
    Video(VideoEvent),
    Break(BreakEvent),
    Comment(String),
}

impl BeatmapEvent {
    fn write_to(&self, out: &mut String) {
        match self {
            Self::Background(bg) => {
                let _ = write!(
                    out,
                    "0,0,\"{}\",{},{}",
                    bg.filename, bg.x_offset, bg.y_offset
                );
            }
            Self::Video(vid) => {
                let _ = write!(out, "Video,{},\"{}\"", vid.start_time, vid.filename);
            }
            Self::Break(br) => {
                let _ = write!(out, "2,{},{}", br.start_time, br.end_time);
            }
            Self::Comment(c) => out.push_str(c),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tp {
    pub time: i32,
    pub beat_length: f64,
    pub meter: i32,
    pub sample_set: i32,
    pub sample_index: i32,
    pub volume: i32,
    pub uninherited: bool,
    pub effects: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TimingPoint {
    TimingPoint(Tp),
    Comment(String),
}

impl TimingPoint {
    fn write_to(&self, out: &mut String) {
        match self {
            Self::TimingPoint(tp) => {
                let _ = write!(out, "{},", tp.time);
                write_f64(out, tp.beat_length);
                let _ = write!(
                    out,
                    ",{},{},{},{},{},{}",
                    tp.meter,
                    tp.sample_set,
                    tp.sample_index,
                    tp.volume,
                    i32::from(tp.uninherited),
                    tp.effects
                );
            }
            Self::Comment(c) => out.push_str(c),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colour {
    pub r: i32,
    pub g: i32,
    pub b: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ColourSetting {
    Combo(i32, Colour),
    SliderTrackOverride(Colour),
    SliderBorder(Colour),
    Comment(String),
}

impl ColourSetting {
    fn write_to(&self, out: &mut String) {
        match self {
            Self::Combo(n, c) => {
                let _ = write!(out, "Combo{n} : {},{},{}", c.r, c.g, c.b);
            }
            Self::SliderTrackOverride(c) => {
                let _ = write!(out, "SliderTrackOverride : {},{},{}", c.r, c.g, c.b);
            }
            Self::SliderBorder(c) => {
                let _ = write!(out, "SliderBorder : {},{},{}", c.r, c.g, c.b);
            }
            Self::Comment(c) => out.push_str(c),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjNoEndTime {
    pub x: i32,
    pub y: i32,
    pub time: i32,
    pub typeval: i32,
    pub hit_sound: i32,
    pub remainder: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjWithEndTime {
    pub x: i32,
    pub y: i32,
    pub time: i32,
    pub typeval: i32,
    pub hit_sound: i32,
    pub end_time: i32,
    pub remainder: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HitObject {
    HitCircle(ObjNoEndTime),
    Slider(ObjNoEndTime),
    Spinner(ObjWithEndTime),
    Hold(ObjWithEndTime),
    Comment(String),
}

impl HitObject {
    fn time(&self) -> Option<i32> {
        match self {
            Self::HitCircle(o) | Self::Slider(o) => Some(o.time),
            Self::Spinner(o) | Self::Hold(o) => Some(o.time),
            Self::Comment(_) => None,
        }
    }

    fn write_to(&self, out: &mut String) {
        match self {
            Self::HitCircle(o) | Self::Slider(o) => {
                let _ = write!(out, "{},{},{},{},{}", o.x, o.y, o.time, o.typeval, o.hit_sound);
                if !o.remainder.is_empty() {
                    out.push(',');
                    out.push_str(&o.remainder);
                }
            }
            Self::Spinner(o) => {
                let _ = write!(
                    out,
                    "{},{},{},{},{},{}",
                    o.x, o.y, o.time, o.typeval, o.hit_sound, o.end_time
                );
                if !o.remainder.is_empty() {
                    out.push(',');
                    out.push_str(&o.remainder);
                }
            }
            Self::Hold(o) => {
                let _ = write!(
                    out,
                    "{},{},{},{},{},{}:{}",
                    o.x, o.y, o.time, o.typeval, o.hit_sound, o.end_time, o.remainder
                );
            }
            Self::Comment(c) => out.push_str(c),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Beatmap {
    pub filename: PathBuf,
    pub general: Vec<GeneralInfo>,
    pub editor: Vec<EditorSetting>,
    pub metadata: Vec<MetadataInfo>,
    pub difficulty: Vec<DifficultySetting>,
    pub events: Arc<[BeatmapEvent]>,
    pub timing_points: Arc<[TimingPoint]>,
    pub colours: Vec<ColourSetting>,
    pub hit_objects: Arc<[HitObject]>,

    original_preview_time: i32,
    original_events: Arc<[BeatmapEvent]>,
    original_timing_points: Arc<[TimingPoint]>,
    original_hit_objects: Arc<[HitObject]>,
}

#[derive(Clone, Copy)]
enum Section {
    None,
    General,
    Editor,
    Metadata,
    Difficulty,
    Events,
    TimingPoints,
    Colours,
    HitObjects,
}

#[allow(dead_code)]
impl Beatmap {
    pub fn from_file(path: &Path) -> Result<Beatmap, String> {
        let content = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read beatmap {}: {e}", path.display()))?;
        Self::from_str(&content, path.to_path_buf())
    }

    pub fn from_str(content: &str, filename: PathBuf) -> Result<Beatmap, String> {
        let content = content.strip_prefix('\u{feff}').unwrap_or(content);

        let mut general = Vec::new();
        let mut editor = Vec::new();
        let mut metadata = Vec::new();
        let mut difficulty = Vec::new();
        let mut events = Vec::new();
        let mut timing_points = Vec::new();
        let mut colours = Vec::new();
        let mut hit_objects = Vec::new();

        let mut section = Section::None;

        for line in content.lines() {
            if let Some(next_section) = match_section_header(line) {
                section = next_section;
                continue;
            }

            match section {
                Section::None => {}
                Section::General => general.push(parse_general_line(line)),
                Section::Editor => editor.push(parse_editor_line(line)),
                Section::Metadata => metadata.push(parse_metadata_line(line)),
                Section::Difficulty => difficulty.push(parse_difficulty_line(line)),
                Section::Events => events.push(parse_event_line(line)),
                Section::TimingPoints => timing_points.push(parse_timing_point_line(line)),
                Section::Colours => colours.push(parse_colour_line(line)),
                Section::HitObjects => hit_objects.push(parse_hit_object_line(line)),
            }
        }

        let original_preview_time = general
            .iter()
            .find_map(|g| match g {
                GeneralInfo::PreviewTime(t) => Some(*t),
                _ => None,
            })
            .unwrap_or(0);

        let events: Arc<[BeatmapEvent]> = Arc::from(events);
        let timing_points: Arc<[TimingPoint]> = Arc::from(timing_points);
        let hit_objects: Arc<[HitObject]> = Arc::from(hit_objects);

        let mut beatmap = Self {
            filename,
            general,
            editor,
            metadata,
            difficulty,
            original_events: Arc::clone(&events),
            original_timing_points: Arc::clone(&timing_points),
            original_hit_objects: Arc::clone(&hit_objects),
            events,
            timing_points,
            colours,
            hit_objects,
            original_preview_time,
        };

        // Match BeatmapEditor.cs: older .osu files omit ApproachRate and default it to OD.
        let ar = beatmap.approach_rate();
        if ar < 0.0 {
            let od = beatmap.overall_difficulty();
            if od >= 0.0 {
                beatmap.set_approach_rate(od);
            }
        }

        Ok(beatmap)
    }

    pub fn valid(&self) -> bool {
        !self.general.is_empty()
    }

    pub fn audio_filename(&self) -> &str {
        self.general
            .iter()
            .find_map(|g| match g {
                GeneralInfo::AudioFilename(s) => Some(s.as_str()),
                _ => None,
            })
            .unwrap_or("")
    }

    pub fn set_audio_filename(&mut self, s: String) {
        for item in &mut self.general {
            if matches!(item, GeneralInfo::AudioFilename(_)) {
                *item = GeneralInfo::AudioFilename(s);
                return;
            }
        }
        self.general.push(GeneralInfo::AudioFilename(s));
    }

    pub fn mode(&self) -> GameMode {
        let raw = self
            .general
            .iter()
            .find_map(|g| match g {
                GeneralInfo::Mode(m) => Some(*m),
                _ => None,
            })
            .unwrap_or(0);
        GameMode::from_i32(raw)
    }

    pub fn set_mode(&mut self, m: GameMode) {
        let raw = m.as_i32();
        for item in &mut self.general {
            if matches!(item, GeneralInfo::Mode(_)) {
                *item = GeneralInfo::Mode(raw);
                return;
            }
        }
        self.general.push(GeneralInfo::Mode(raw));
    }

    pub fn title(&self) -> &str {
        self.metadata
            .iter()
            .find_map(|m| match m {
                MetadataInfo::Title(s) => Some(s.as_str()),
                _ => None,
            })
            .unwrap_or("")
    }

    pub fn title_unicode(&self) -> &str {
        self.metadata
            .iter()
            .find_map(|m| match m {
                MetadataInfo::TitleUnicode(s) => Some(s.as_str()),
                _ => None,
            })
            .unwrap_or("")
    }

    pub fn artist(&self) -> &str {
        self.metadata
            .iter()
            .find_map(|m| match m {
                MetadataInfo::Artist(s) => Some(s.as_str()),
                _ => None,
            })
            .unwrap_or("")
    }

    pub fn artist_unicode(&self) -> &str {
        self.metadata
            .iter()
            .find_map(|m| match m {
                MetadataInfo::ArtistUnicode(s) => Some(s.as_str()),
                _ => None,
            })
            .unwrap_or("")
    }

    pub fn creator(&self) -> &str {
        self.metadata
            .iter()
            .find_map(|m| match m {
                MetadataInfo::Creator(s) => Some(s.as_str()),
                _ => None,
            })
            .unwrap_or("")
    }

    pub fn version(&self) -> &str {
        self.metadata
            .iter()
            .find_map(|m| match m {
                MetadataInfo::Version(s) => Some(s.as_str()),
                _ => None,
            })
            .unwrap_or("")
    }

    pub fn set_version(&mut self, s: String) {
        for item in &mut self.metadata {
            if matches!(item, MetadataInfo::Version(_)) {
                *item = MetadataInfo::Version(s);
                return;
            }
        }
        self.metadata.push(MetadataInfo::Version(s));
    }

    pub fn source(&self) -> &str {
        self.metadata
            .iter()
            .find_map(|m| match m {
                MetadataInfo::Source(s) => Some(s.as_str()),
                _ => None,
            })
            .unwrap_or("")
    }

    pub fn tags(&self) -> Vec<String> {
        self.metadata
            .iter()
            .find_map(|m| match m {
                MetadataInfo::Tags(t) => Some(t.clone()),
                _ => None,
            })
            .unwrap_or_default()
    }

    pub fn set_tags(&mut self, tags: Vec<String>) {
        for item in &mut self.metadata {
            if matches!(item, MetadataInfo::Tags(_)) {
                *item = MetadataInfo::Tags(tags);
                return;
            }
        }
        self.metadata.push(MetadataInfo::Tags(tags));
    }

    pub fn beatmap_id(&self) -> i32 {
        self.metadata
            .iter()
            .find_map(|m| match m {
                MetadataInfo::BeatmapId(id) => Some(*id),
                _ => None,
            })
            .unwrap_or(0)
    }

    pub fn beatmap_set_id(&self) -> i32 {
        self.metadata
            .iter()
            .find_map(|m| match m {
                MetadataInfo::BeatmapSetId(id) => Some(*id),
                _ => None,
            })
            .unwrap_or(0)
    }

    pub fn hp_drain_rate(&self) -> f64 {
        self.difficulty
            .iter()
            .find_map(|d| match d {
                DifficultySetting::HpDrainRate(v) => Some(*v),
                _ => None,
            })
            .unwrap_or(-1.0)
    }

    pub fn set_hp_drain_rate(&mut self, v: f64) {
        for item in &mut self.difficulty {
            if matches!(item, DifficultySetting::HpDrainRate(_)) {
                *item = DifficultySetting::HpDrainRate(v);
                return;
            }
        }
        self.difficulty.push(DifficultySetting::HpDrainRate(v));
    }

    pub fn circle_size(&self) -> f64 {
        self.difficulty
            .iter()
            .find_map(|d| match d {
                DifficultySetting::CircleSize(v) => Some(*v),
                _ => None,
            })
            .unwrap_or(-1.0)
    }

    pub fn set_circle_size(&mut self, v: f64) {
        for item in &mut self.difficulty {
            if matches!(item, DifficultySetting::CircleSize(_)) {
                *item = DifficultySetting::CircleSize(v);
                return;
            }
        }
        self.difficulty.push(DifficultySetting::CircleSize(v));
    }

    pub fn overall_difficulty(&self) -> f64 {
        self.difficulty
            .iter()
            .find_map(|d| match d {
                DifficultySetting::OverallDifficulty(v) => Some(*v),
                _ => None,
            })
            .unwrap_or(-1.0)
    }

    pub fn set_overall_difficulty(&mut self, v: f64) {
        for item in &mut self.difficulty {
            if matches!(item, DifficultySetting::OverallDifficulty(_)) {
                *item = DifficultySetting::OverallDifficulty(v);
                return;
            }
        }
        self.difficulty
            .push(DifficultySetting::OverallDifficulty(v));
    }

    pub fn approach_rate(&self) -> f64 {
        self.difficulty
            .iter()
            .find_map(|d| match d {
                DifficultySetting::ApproachRate(v) => Some(*v),
                _ => None,
            })
            .unwrap_or(-1.0)
    }

    pub fn set_approach_rate(&mut self, v: f64) {
        for item in &mut self.difficulty {
            if matches!(item, DifficultySetting::ApproachRate(_)) {
                *item = DifficultySetting::ApproachRate(v);
                return;
            }
        }
        self.difficulty.push(DifficultySetting::ApproachRate(v));
    }

    pub fn slider_tick_rate(&self) -> f64 {
        self.difficulty
            .iter()
            .find_map(|d| match d {
                DifficultySetting::SliderTickRate(v) => Some(*v),
                _ => None,
            })
            .unwrap_or(-1.0)
    }

    pub fn background(&self) -> &str {
        self.events
            .iter()
            .find_map(|e| match e {
                BeatmapEvent::Background(bg) => Some(bg.filename.as_str()),
                _ => None,
            })
            .unwrap_or("")
    }

    pub fn hit_object_count(&self) -> usize {
        self.hit_objects
            .iter()
            .filter(|o| !matches!(o, HitObject::Comment(_)))
            .count()
    }

    fn uninherited_timing_points(&self) -> Vec<&Tp> {
        self.timing_points
            .iter()
            .filter_map(|tp| match tp {
                TimingPoint::TimingPoint(t) if t.uninherited && t.beat_length > 0.0 && t.beat_length.is_finite() => Some(t),
                _ => None,
            })
            .collect()
    }

    pub fn bpm(&self) -> f64 {
        let last_object_time = match self.hit_objects.iter().rev().find_map(HitObject::time) {
            Some(t) => t,
            None => return 0.0,
        };

        let red_lines = self.uninherited_timing_points();
        if red_lines.is_empty() {
            return 0.0;
        }

        // Group by beat_length bits while preserving first-seen order for exact F# maxBy tie-breaking.
        let mut sums: HashMap<u64, (usize, f64, i64)> = HashMap::new();
        let mut next_order = 0usize;

        for (i, tp) in red_lines.iter().enumerate() {
            let duration = if let Some(next_tp) = red_lines.get(i + 1) {
                (next_tp.time as i64 - tp.time as i64).max(0)
            } else {
                (last_object_time as i64 - tp.time as i64).max(0)
            };

            let key = tp.beat_length.to_bits();
            let entry = sums.entry(key).or_insert_with(|| {
                let order = next_order;
                next_order += 1;
                (order, tp.beat_length, 0)
            });
            entry.2 += duration;
        }

        let Some((_, max_beat_length, _)) = sums
            .into_values()
            .max_by(|a, b| a.2.cmp(&b.2).then_with(|| b.0.cmp(&a.0)))
        else {
            return 0.0;
        };

        if max_beat_length <= 0.0 {
            0.0
        } else {
            60_000.0 / max_beat_length
        }
    }

    pub fn min_bpm(&self) -> f64 {
        let red_lines = self.uninherited_timing_points();
        match red_lines
            .iter()
            .map(|tp| tp.beat_length)
            .reduce(f64::max)
        {
            Some(max_bl) if max_bl > 0.0 => 60_000.0 / max_bl,
            _ => 0.0,
        }
    }

    pub fn max_bpm(&self) -> f64 {
        let red_lines = self.uninherited_timing_points();
        match red_lines
            .iter()
            .map(|tp| tp.beat_length)
            .reduce(f64::min)
        {
            Some(min_bl) if min_bl > 0.0 => 60_000.0 / min_bl,
            _ => 0.0,
        }
    }

    pub fn set_rate(&mut self, rate: f64) {
        if rate <= 0.0 || !rate.is_finite() {
            return;
        }

        let new_preview_time = divide_i32(self.original_preview_time, rate);
        let mut updated_preview = false;
        for item in &mut self.general {
            if matches!(item, GeneralInfo::PreviewTime(_)) {
                *item = GeneralInfo::PreviewTime(new_preview_time);
                updated_preview = true;
                break;
            }
        }
        if !updated_preview {
            self.general
                .push(GeneralInfo::PreviewTime(new_preview_time));
        }

        let new_events: Vec<BeatmapEvent> = self
            .original_events
            .iter()
            .map(|ev| match ev {
                BeatmapEvent::Video(v) => BeatmapEvent::Video(VideoEvent {
                    start_time: divide_i32(v.start_time, rate),
                    filename: v.filename.clone(),
                    x_offset: v.x_offset,
                    y_offset: v.y_offset,
                }),
                BeatmapEvent::Break(b) => BeatmapEvent::Break(BreakEvent {
                    start_time: divide_i32(b.start_time, rate),
                    end_time: divide_i32(b.end_time, rate),
                }),
                other => other.clone(),
            })
            .collect();

        let new_timing_points: Vec<TimingPoint> = self
            .original_timing_points
            .iter()
            .map(|tp| match tp {
                TimingPoint::TimingPoint(t) => TimingPoint::TimingPoint(Tp {
                    time: divide_i32(t.time, rate),
                    beat_length: if t.uninherited {
                        t.beat_length / rate
                    } else {
                        t.beat_length
                    },
                    meter: t.meter,
                    sample_set: t.sample_set,
                    sample_index: t.sample_index,
                    volume: t.volume,
                    uninherited: t.uninherited,
                    effects: t.effects,
                }),
                TimingPoint::Comment(c) => TimingPoint::Comment(c.clone()),
            })
            .collect();

        let new_hit_objects: Vec<HitObject> = self
            .original_hit_objects
            .iter()
            .map(|obj| match obj {
                HitObject::HitCircle(c) => HitObject::HitCircle(ObjNoEndTime {
                    x: c.x,
                    y: c.y,
                    time: divide_i32(c.time, rate),
                    typeval: c.typeval,
                    hit_sound: c.hit_sound,
                    remainder: c.remainder.clone(),
                }),
                HitObject::Slider(s) => HitObject::Slider(ObjNoEndTime {
                    x: s.x,
                    y: s.y,
                    time: divide_i32(s.time, rate),
                    typeval: s.typeval,
                    hit_sound: s.hit_sound,
                    remainder: s.remainder.clone(),
                }),
                HitObject::Spinner(s) => HitObject::Spinner(ObjWithEndTime {
                    x: s.x,
                    y: s.y,
                    time: divide_i32(s.time, rate),
                    typeval: s.typeval,
                    hit_sound: s.hit_sound,
                    end_time: divide_i32(s.end_time, rate),
                    remainder: s.remainder.clone(),
                }),
                HitObject::Hold(h) => HitObject::Hold(ObjWithEndTime {
                    x: h.x,
                    y: h.y,
                    time: divide_i32(h.time, rate),
                    typeval: h.typeval,
                    hit_sound: h.hit_sound,
                    end_time: divide_i32(h.end_time, rate),
                    remainder: h.remainder.clone(),
                }),
                HitObject::Comment(c) => HitObject::Comment(c.clone()),
            })
            .collect();

        self.events = Arc::from(new_events);
        self.timing_points = Arc::from(new_timing_points);
        self.hit_objects = Arc::from(new_hit_objects);
    }

    pub fn remove_spinners(&mut self) {
        let source = if self
            .hit_objects
            .iter()
            .any(|o| !matches!(o, HitObject::Comment(_)))
        {
            &self.hit_objects
        } else {
            &self.original_hit_objects
        };

        let filtered: Vec<HitObject> = source
            .iter()
            .filter(|o| !matches!(o, HitObject::Spinner(_)))
            .cloned()
            .collect();

        self.hit_objects = Arc::from(filtered);
    }

    pub fn has_long_notes(&self) -> bool {
        self.original_hit_objects
            .iter()
            .any(|o| matches!(o, HitObject::Hold(_)))
    }

    pub fn has_hit_circles(&self) -> bool {
        self.original_hit_objects
            .iter()
            .any(|o| matches!(o, HitObject::HitCircle(_)))
    }

    pub fn has_sv(&self) -> bool {
        if self.mode() != GameMode::Mania {
            return false;
        }
        let red_lines = self.uninherited_timing_points();
        if let Some(first) = red_lines.first() {
            let first_bits = first.beat_length.to_bits();
            if red_lines.iter().any(|tp| tp.beat_length.to_bits() != first_bits) {
                return true;
            }
        }
        self.timing_points.iter().any(|tp| match tp {
            TimingPoint::TimingPoint(t) if !t.uninherited => (t.beat_length + 100.0).abs() > 1e-3,
            _ => false,
        })
    }

    /// Removes osu!mania SV variations and normalizes scroll speed to the map's
    /// longest-duration BPM across BPM changes while keeping red-line beat timing
    /// and metadata-changing inherited lines (volume, samples, kiai) intact.
    pub fn remove_sv(&mut self) {
        if self.mode() != GameMode::Mania {
            return;
        }

        let mut red_lines: Vec<&Tp> = self.uninherited_timing_points();
        if red_lines.is_empty() {
            return;
        }
        red_lines.sort_by_key(|tp| tp.time);

        let last_object_time = self
            .hit_objects
            .iter()
            .filter_map(|o| match o {
                HitObject::Hold(h) => Some(h.end_time.max(h.time)),
                HitObject::Spinner(s) => Some(s.end_time.max(s.time)),
                other => other.time(),
            })
            .max()
            .unwrap_or(red_lines.last().unwrap().time);

        // Dominant beat length by total summed duration (ties broken by first-seen order).
        let mut sums: HashMap<u64, (usize, f64, i64)> = HashMap::new();
        let mut next_order = 0usize;
        for (i, tp) in red_lines.iter().enumerate() {
            let duration = if let Some(next_tp) = red_lines.get(i + 1) {
                (next_tp.time as i64 - tp.time as i64).max(0)
            } else {
                (last_object_time as i64 - tp.time as i64).max(0)
            };
            let entry = sums.entry(tp.beat_length.to_bits()).or_insert_with(|| {
                let order = next_order;
                next_order += 1;
                (order, tp.beat_length, 0)
            });
            entry.2 += duration;
        }
        let base_beat_length = sums
            .into_values()
            .max_by(|a, b| a.2.cmp(&b.2).then_with(|| b.0.cmp(&a.0)))
            .map(|(_, bl, _)| bl)
            .unwrap_or(red_lines[0].beat_length);

        let norm_sv = |red_bl: f64| -> f64 {
            (-(base_beat_length / red_bl) * 100.0).clamp(-10_000.0, -10.0)
        };

        // Keep comments in place at the top; sort timing points stably so red lines
        // precede green lines sharing the same timestamp.
        let mut comments: Vec<TimingPoint> = Vec::new();
        let mut points: Vec<&Tp> = Vec::new();
        for tp in self.timing_points.iter() {
            match tp {
                TimingPoint::Comment(_) => comments.push(tp.clone()),
                TimingPoint::TimingPoint(t) => points.push(t),
            }
        }
        points.sort_by_key(|t| (t.time, !t.uninherited));

        let mut out: Vec<TimingPoint> = Vec::with_capacity(comments.len() + red_lines.len() * 2);
        out.extend(comments);

        let mut active_norm_bl = norm_sv(red_lines[0].beat_length);
        let mut last_meta: Option<(i32, i32, i32, i32)> = None;

        for t in points {
            if t.uninherited {
                if t.beat_length <= 0.0 || !t.beat_length.is_finite() {
                    continue;
                }
                let norm_bl = norm_sv(t.beat_length);
                active_norm_bl = norm_bl;
                out.push(TimingPoint::TimingPoint(t.clone()));
                if (norm_bl + 100.0).abs() > 1e-6 {
                    out.push(TimingPoint::TimingPoint(Tp {
                        time: t.time,
                        beat_length: norm_bl,
                        meter: t.meter,
                        sample_set: t.sample_set,
                        sample_index: t.sample_index,
                        volume: t.volume,
                        uninherited: false,
                        effects: t.effects,
                    }));
                }
                last_meta = Some((t.sample_set, t.sample_index, t.volume, t.effects));
            } else {
                let meta = (t.sample_set, t.sample_index, t.volume, t.effects);
                if last_meta != Some(meta) {
                    out.push(TimingPoint::TimingPoint(Tp {
                        time: t.time,
                        beat_length: active_norm_bl,
                        meter: t.meter,
                        sample_set: t.sample_set,
                        sample_index: t.sample_index,
                        volume: t.volume,
                        uninherited: false,
                        effects: t.effects,
                    }));
                    last_meta = Some(meta);
                }
            }
        }

        self.timing_points = Arc::from(out);
    }

    pub fn remove_long_notes(&mut self) {
        if self.mode() != GameMode::Mania {
            return;
        }
        let source = if self
            .hit_objects
            .iter()
            .any(|o| !matches!(o, HitObject::Comment(_)))
        {
            &self.hit_objects
        } else {
            &self.original_hit_objects
        };

        let converted: Vec<HitObject> = source
            .iter()
            .map(|o| match o {
                HitObject::Hold(h) => HitObject::HitCircle(ObjNoEndTime {
                    x: h.x,
                    y: h.y,
                    time: h.time,
                    typeval: (h.typeval & !128) | 1,
                    hit_sound: h.hit_sound,
                    remainder: h.remainder.clone(),
                }),
                other => other.clone(),
            })
            .collect();

        self.hit_objects = Arc::from(converted);
    }

    /// Converts osu!mania notes into long notes using per-timing-point local BPM,
    /// configurable release gap and minimum LN length (beat snap or ms), and
    /// 2 ms rounding leniency (inspired by osuLNmaster, preserving combo bits and hitsamples).
    /// `ms_scale` scales raw millisecond parameters (pass `1.5` when pre-compensating for DT).
    pub fn convert_to_long_notes(&mut self, settings: FullLnSettings, ms_scale: f64) {
        if self.mode() != GameMode::Mania {
            return;
        }
        const MIN_LEN_LENIENCY_MS: i32 = 2;
        let settings = settings.sanitized();

        let source = if self
            .hit_objects
            .iter()
            .any(|o| !matches!(o, HitObject::Comment(_)))
        {
            &self.hit_objects
        } else {
            &self.original_hit_objects
        };

        let mut red_lines: Vec<(i32, f64)> = self
            .uninherited_timing_points()
            .into_iter()
            .map(|tp| (tp.time, tp.beat_length))
            .collect();
        red_lines.sort_by_key(|&(t, _)| t);

        if red_lines.is_empty()
            && (settings.gap_unit == LnMeasureUnit::BeatSnap
                || settings.min_len_unit == LnMeasureUnit::BeatSnap)
        {
            return;
        }

        let beat_length_at = |time: i32| -> Option<f64> {
            if red_lines.is_empty() {
                return None;
            }
            let idx = red_lines.partition_point(|&(t, _)| t <= time);
            Some(red_lines[idx.saturating_sub(1)].1)
        };
        let beat_length_before = |time: i32| -> Option<f64> {
            if red_lines.is_empty() {
                return None;
            }
            let idx = red_lines.partition_point(|&(t, _)| t < time);
            Some(red_lines[idx.saturating_sub(1)].1)
        };

        let keys = (self.circle_size().round() as i64).max(1);
        let lane_of = |x: i32| -> i64 { ((x.clamp(0, 511) as i64) * keys) / 512 };

        // Sort playable mania notes chronologically to find each note's next note in the same lane.
        let mut order: Vec<(usize, i64, i32)> = source
            .iter()
            .enumerate()
            .filter_map(|(idx, obj)| match obj {
                HitObject::HitCircle(o) => Some((idx, lane_of(o.x), o.time)),
                HitObject::Hold(o) => Some((idx, lane_of(o.x), o.time)),
                _ => None,
            })
            .collect();
        order.sort_by_key(|&(idx, _, time)| (time, idx));

        let mut next_times: Vec<Option<i32>> = vec![None; source.len()];
        let mut last_seen: HashMap<i64, (i32, Option<i32>)> = HashMap::new();
        for &(idx, lane, time) in order.iter().rev() {
            let next_strictly_later = match last_seen.get(&lane).copied() {
                None => {
                    last_seen.insert(lane, (time, None));
                    None
                }
                Some((seen_time, _)) if seen_time > time => {
                    last_seen.insert(lane, (time, Some(seen_time)));
                    Some(seen_time)
                }
                Some((_, seen_next)) => seen_next,
            };
            next_times[idx] = next_strictly_later;
        }

        let ms_scale = if ms_scale.is_finite() && ms_scale > 0.0 {
            ms_scale
        } else {
            1.0
        };

        let converted: Vec<HitObject> = source
            .iter()
            .enumerate()
            .map(|(idx, obj)| {
                let (cur_time, is_hold) = match obj {
                    HitObject::HitCircle(o) => (o.time, false),
                    HitObject::Hold(o) => (o.time, true),
                    other => return other.clone(),
                };

                if is_hold && !settings.override_existing_lns {
                    return obj.clone();
                }

                let Some(next_time) = next_times[idx] else {
                    return obj.clone();
                };

                let gap_ms = match settings.gap_unit {
                    LnMeasureUnit::BeatSnap => {
                        let Some(bl) = beat_length_before(next_time) else {
                            return obj.clone();
                        };
                        bl / (settings.gap_value as f64)
                    }
                    LnMeasureUnit::Ms => (settings.gap_value as f64) * ms_scale,
                };

                let min_len_ms = match settings.min_len_unit {
                    LnMeasureUnit::BeatSnap => {
                        let Some(bl) = beat_length_at(cur_time) else {
                            return obj.clone();
                        };
                        bl / (settings.min_len_value as f64)
                    }
                    LnMeasureUnit::Ms => (settings.min_len_value as f64) * ms_scale,
                };

                let new_end_time = next_time.saturating_sub(gap_ms.round() as i32);
                let threshold = (min_len_ms.round() as i32).saturating_sub(MIN_LEN_LENIENCY_MS);

                if new_end_time <= cur_time || (new_end_time - cur_time) < threshold {
                    match obj {
                        HitObject::Hold(h) => HitObject::HitCircle(ObjNoEndTime {
                            x: h.x,
                            y: h.y,
                            time: h.time,
                            typeval: (h.typeval & !128) | 1,
                            hit_sound: h.hit_sound,
                            remainder: h.remainder.clone(),
                        }),
                        other => other.clone(),
                    }
                } else {
                    match obj {
                        HitObject::HitCircle(c) => HitObject::Hold(ObjWithEndTime {
                            x: c.x,
                            y: c.y,
                            time: c.time,
                            typeval: (c.typeval & !1) | 128,
                            hit_sound: c.hit_sound,
                            end_time: new_end_time,
                            remainder: c.remainder.clone(),
                        }),
                        HitObject::Hold(h) => HitObject::Hold(ObjWithEndTime {
                            x: h.x,
                            y: h.y,
                            time: h.time,
                            typeval: (h.typeval & !1) | 128,
                            hit_sound: h.hit_sound,
                            end_time: new_end_time,
                            remainder: h.remainder.clone(),
                        }),
                        other => other.clone(),
                    }
                }
            })
            .collect();

        self.hit_objects = Arc::from(converted);
    }

    pub fn to_osu_string(&self) -> String {
        let estimated = 128
            + self.general.len() * 24
            + self.editor.len() * 24
            + self.metadata.len() * 32
            + self.difficulty.len() * 24
            + self.events.len() * 48
            + self.timing_points.len() * 40
            + self.colours.len() * 24
            + self.hit_objects.len() * 48;

        let mut out = String::with_capacity(estimated);
        out.push_str("osu file format v14\r\n\r\n");

        write_section(&mut out, "[General]", &self.general, GeneralInfo::write_to, |g| {
            matches!(g, GeneralInfo::Comment(c) if c.is_empty())
        });
        write_section(&mut out, "[Editor]", &self.editor, EditorSetting::write_to, |e| {
            matches!(e, EditorSetting::Comment(c) if c.is_empty())
        });
        write_section(
            &mut out,
            "[Metadata]",
            &self.metadata,
            MetadataInfo::write_to,
            |m| matches!(m, MetadataInfo::Comment(c) if c.is_empty()),
        );
        write_section(
            &mut out,
            "[Difficulty]",
            &self.difficulty,
            DifficultySetting::write_to,
            |d| matches!(d, DifficultySetting::Comment(c) if c.is_empty()),
        );
        write_section(&mut out, "[Events]", &self.events, BeatmapEvent::write_to, |e| {
            matches!(e, BeatmapEvent::Comment(c) if c.is_empty())
        });
        write_section(
            &mut out,
            "[TimingPoints]",
            &self.timing_points,
            TimingPoint::write_to,
            |t| matches!(t, TimingPoint::Comment(c) if c.is_empty()),
        );
        write_section(&mut out, "[Colours]", &self.colours, ColourSetting::write_to, |c| {
            matches!(c, ColourSetting::Comment(s) if s.is_empty())
        });
        write_section(
            &mut out,
            "[HitObjects]",
            &self.hit_objects,
            HitObject::write_to,
            |o| matches!(o, HitObject::Comment(c) if c.is_empty()),
        );

        out
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let content = self.to_osu_string();
        fs::write(path, content.as_bytes())
            .map_err(|e| format!("Failed to save beatmap {}: {e}", path.display()))
    }
}

fn write_section<T>(
    out: &mut String,
    header: &str,
    items: &[T],
    write_item: fn(&T, &mut String),
    is_empty_comment: fn(&T) -> bool,
) {
    if items.is_empty() {
        return;
    }
    out.push_str(header);
    out.push_str("\r\n");
    for item in items {
        write_item(item, out);
        out.push_str("\r\n");
    }
    if let Some(last) = items.last()
        && !is_empty_comment(last)
        && header != "[HitObjects]"
    {
        out.push_str("\r\n");
    }
}

#[inline]
fn divide_i32(value: i32, rate: f64) -> i32 {
    (value as f64 / rate) as i64 as i32
}

fn write_f64(out: &mut String, v: f64) {
    if v == 0.0 || !v.is_finite() {
        out.push('0');
        return;
    }
    let start = out.len();
    let _ = write!(out, "{v}");
    if out[start..].contains('.') {
        while out.ends_with('0') {
            out.pop();
        }
        if out.ends_with('.') {
            out.pop();
        }
    }
}

fn match_section_header(line: &str) -> Option<Section> {
    match line {
        "[General]" => Some(Section::General),
        "[Editor]" => Some(Section::Editor),
        "[Metadata]" => Some(Section::Metadata),
        "[Difficulty]" => Some(Section::Difficulty),
        "[Events]" => Some(Section::Events),
        "[TimingPoints]" => Some(Section::TimingPoints),
        "[Colours]" => Some(Section::Colours),
        "[HitObjects]" => Some(Section::HitObjects),
        _ => None,
    }
}

fn split_kv(line: &str) -> Option<(&str, &str)> {
    let colon = line.find(':')?;
    let key = line[..colon].trim_end();
    if key.is_empty() {
        return None;
    }
    let rest = &line[colon + 1..];
    let val = rest
        .strip_prefix(' ')
        .or_else(|| rest.strip_prefix('\t'))
        .unwrap_or(rest);
    Some((key, val))
}

fn remove_outer_quotes(s: &str) -> &str {
    // Match JunUtils.fs regex `^"(.+)"$` (keeps empty quotes `""` intact).
    if s.len() >= 3 && s.starts_with('"') && s.ends_with('"') {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

fn split_csv(s: &str) -> Vec<Cow<'_, str>> {
    let quote_count = s.bytes().filter(|&b| b == b'"').count();
    if quote_count % 2 == 1 {
        let stripped = s.replace('"', "");
        return stripped
            .split(',')
            .map(|f| Cow::Owned(remove_outer_quotes(f).to_string()))
            .collect();
    }

    let bytes = s.as_bytes();
    let mut result = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;

    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'"' => in_quotes = !in_quotes,
            b',' if !in_quotes => {
                result.push(Cow::Borrowed(remove_outer_quotes(&s[start..i])));
                start = i + 1;
            }
            _ => {}
        }
    }

    result.push(Cow::Borrowed(remove_outer_quotes(&s[start..])));
    result
}

fn parse_i32(s: &str) -> Option<i32> {
    s.trim().parse::<i32>().ok()
}

fn parse_f64(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn parse_bool_strict(s: &str) -> Option<bool> {
    match s.trim() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

fn parse_bool_flag(s: &str) -> bool {
    s.trim() == "1"
}

fn parse_csv_ints(s: &str) -> Option<Vec<i32>> {
    let fields = split_csv(s);
    let mut out = Vec::with_capacity(fields.len());
    for f in fields {
        out.push(parse_i32(f.as_ref())?);
    }
    Some(out)
}

fn parse_general_line(line: &str) -> GeneralInfo {
    let Some((key, val)) = split_kv(line) else {
        return GeneralInfo::Comment(line.to_string());
    };
    if val.is_empty() {
        return GeneralInfo::Comment(line.to_string());
    }

    match key {
        "AudioFilename" => GeneralInfo::AudioFilename(val.to_string()),
        "AudioLeadIn" => parse_i32(val)
            .map(GeneralInfo::AudioLeadIn)
            .unwrap_or_else(|| GeneralInfo::Comment(line.to_string())),
        "PreviewTime" => parse_i32(val)
            .map(GeneralInfo::PreviewTime)
            .unwrap_or_else(|| GeneralInfo::Comment(line.to_string())),
        "Countdown" => parse_i32(val)
            .map(GeneralInfo::Countdown)
            .unwrap_or_else(|| GeneralInfo::Comment(line.to_string())),
        "SampleSet" => GeneralInfo::SampleSet(val.to_string()),
        "StackLeniency" => parse_f64(val)
            .map(GeneralInfo::StackLeniency)
            .unwrap_or_else(|| GeneralInfo::Comment(line.to_string())),
        "Mode" => parse_i32(val)
            .map(GeneralInfo::Mode)
            .unwrap_or_else(|| GeneralInfo::Comment(line.to_string())),
        "LetterboxInBreaks" => GeneralInfo::LetterboxInBreaks(parse_bool_flag(val)),
        "UseSkinSprites" => GeneralInfo::UseSkinSprites(parse_bool_flag(val)),
        "OverlayPosition" => GeneralInfo::OverlayPosition(val.to_string()),
        "SkinPreference" => GeneralInfo::SkinPreference(val.to_string()),
        "EpilepsyWarning" => GeneralInfo::EpilepsyWarning(parse_bool_flag(val)),
        "CountdownOffset" => parse_i32(val)
            .map(GeneralInfo::CountdownOffset)
            .unwrap_or_else(|| GeneralInfo::Comment(line.to_string())),
        "SpecialStyle" => GeneralInfo::SpecialStyle(parse_bool_flag(val)),
        "WidescreenStoryboard" => GeneralInfo::WidescreenStoryboard(parse_bool_flag(val)),
        "SamplesMatchPlaybackRate" => GeneralInfo::SamplesMatchPlaybackRate(parse_bool_flag(val)),
        _ => GeneralInfo::Comment(line.to_string()),
    }
}

fn parse_editor_line(line: &str) -> EditorSetting {
    let Some((key, val)) = split_kv(line) else {
        return EditorSetting::Comment(line.to_string());
    };
    if val.is_empty() {
        return EditorSetting::Comment(line.to_string());
    }

    match key {
        "Bookmarks" => parse_csv_ints(val)
            .map(EditorSetting::Bookmarks)
            .unwrap_or_else(|| EditorSetting::Comment(line.to_string())),
        "DistanceSpacing" => parse_f64(val)
            .map(EditorSetting::DistanceSpacing)
            .unwrap_or_else(|| EditorSetting::Comment(line.to_string())),
        "BeatDivisor" => parse_f64(val)
            .map(EditorSetting::BeatDivisor)
            .unwrap_or_else(|| EditorSetting::Comment(line.to_string())),
        "GridSize" => parse_i32(val)
            .map(EditorSetting::GridSize)
            .unwrap_or_else(|| EditorSetting::Comment(line.to_string())),
        "TimelineZoom" => parse_f64(val)
            .map(EditorSetting::TimelineZoom)
            .unwrap_or_else(|| EditorSetting::Comment(line.to_string())),
        _ => EditorSetting::Comment(line.to_string()),
    }
}

fn parse_metadata_line(line: &str) -> MetadataInfo {
    let Some((key, val)) = split_kv(line) else {
        return MetadataInfo::Comment(line.to_string());
    };

    match key {
        "Title" => MetadataInfo::Title(val.to_string()),
        "TitleUnicode" => MetadataInfo::TitleUnicode(val.to_string()),
        "Artist" => MetadataInfo::Artist(val.to_string()),
        "ArtistUnicode" => MetadataInfo::ArtistUnicode(val.to_string()),
        "Creator" => MetadataInfo::Creator(val.to_string()),
        "Version" => MetadataInfo::Version(val.to_string()),
        "Source" => MetadataInfo::Source(val.to_string()),
        "Tags" => {
            let tags = if val.is_empty() {
                Vec::new()
            } else {
                val.split(' ').map(str::to_string).collect()
            };
            MetadataInfo::Tags(tags)
        }
        "BeatmapID" => parse_i32(val)
            .map(MetadataInfo::BeatmapId)
            .unwrap_or_else(|| MetadataInfo::Comment(line.to_string())),
        "BeatmapSetID" => parse_i32(val)
            .map(MetadataInfo::BeatmapSetId)
            .unwrap_or_else(|| MetadataInfo::Comment(line.to_string())),
        _ => MetadataInfo::Comment(line.to_string()),
    }
}

fn parse_difficulty_line(line: &str) -> DifficultySetting {
    let Some((key, val)) = split_kv(line) else {
        return DifficultySetting::Comment(line.to_string());
    };

    match key {
        "HPDrainRate" => parse_f64(val)
            .map(DifficultySetting::HpDrainRate)
            .unwrap_or_else(|| DifficultySetting::Comment(line.to_string())),
        "CircleSize" => parse_f64(val)
            .map(DifficultySetting::CircleSize)
            .unwrap_or_else(|| DifficultySetting::Comment(line.to_string())),
        "OverallDifficulty" => parse_f64(val)
            .map(DifficultySetting::OverallDifficulty)
            .unwrap_or_else(|| DifficultySetting::Comment(line.to_string())),
        "ApproachRate" => parse_f64(val)
            .map(DifficultySetting::ApproachRate)
            .unwrap_or_else(|| DifficultySetting::Comment(line.to_string())),
        "SliderMultiplier" => parse_f64(val)
            .map(DifficultySetting::SliderMultiplier)
            .unwrap_or_else(|| DifficultySetting::Comment(line.to_string())),
        "SliderTickRate" => parse_f64(val)
            .map(DifficultySetting::SliderTickRate)
            .unwrap_or_else(|| DifficultySetting::Comment(line.to_string())),
        _ => DifficultySetting::Comment(line.to_string()),
    }
}

fn parse_event_line(line: &str) -> BeatmapEvent {
    let vals = split_csv(line);
    let Some(kind) = vals.first().map(|s| s.as_ref()) else {
        return BeatmapEvent::Comment(line.to_string());
    };

    match kind {
        "0" => match vals.len() {
            5 => {
                if let (Some(x), Some(y)) = (parse_i32(&vals[3]), parse_i32(&vals[4])) {
                    return BeatmapEvent::Background(BackgroundEvent {
                        start_time: 0,
                        filename: vals[2].to_string(),
                        x_offset: x,
                        y_offset: y,
                    });
                }
            }
            3 => {
                return BeatmapEvent::Background(BackgroundEvent {
                    start_time: 0,
                    filename: vals[2].to_string(),
                    x_offset: 0,
                    y_offset: 0,
                });
            }
            _ => {}
        },
        "1" | "Video" => match vals.len() {
            5 => {
                if let (Some(s), Some(x), Some(y)) = (
                    parse_i32(&vals[1]),
                    parse_i32(&vals[3]),
                    parse_i32(&vals[4]),
                ) {
                    return BeatmapEvent::Video(VideoEvent {
                        start_time: s,
                        filename: vals[2].to_string(),
                        x_offset: x,
                        y_offset: y,
                    });
                }
            }
            3 => {
                if let Some(s) = parse_i32(&vals[1]) {
                    return BeatmapEvent::Video(VideoEvent {
                        start_time: s,
                        filename: vals[2].to_string(),
                        x_offset: 0,
                        y_offset: 0,
                    });
                }
            }
            _ => {}
        },
        "2" | "Break" => {
            if vals.len() == 3
                && let (Some(s), Some(e)) = (parse_i32(&vals[1]), parse_i32(&vals[2]))
            {
                return BeatmapEvent::Break(BreakEvent {
                    start_time: s,
                    end_time: e,
                });
            }
        }
        _ => {}
    }

    BeatmapEvent::Comment(line.to_string())
}

fn parse_timing_point_line(line: &str) -> TimingPoint {
    let vals = split_csv(line);
    match vals.len() {
        8 => {
            if let (Some(t), Some(bl), Some(m), Some(ss), Some(si), Some(v), Some(ui), Some(fx)) = (
                parse_f64(&vals[0]),
                parse_f64(&vals[1]),
                parse_i32(&vals[2]),
                parse_i32(&vals[3]),
                parse_i32(&vals[4]),
                parse_i32(&vals[5]),
                parse_bool_strict(&vals[6]),
                parse_i32(&vals[7]),
            ) {
                return TimingPoint::TimingPoint(Tp {
                    time: t as i32,
                    beat_length: bl,
                    meter: m,
                    sample_set: ss,
                    sample_index: si,
                    volume: v,
                    uninherited: ui,
                    effects: fx,
                });
            }
        }
        6 => {
            // osu! v5 timing points omit uninherited and effects.
            if let (Some(t), Some(bl), Some(m), Some(ss), Some(si), Some(v)) = (
                parse_f64(&vals[0]),
                parse_f64(&vals[1]),
                parse_i32(&vals[2]),
                parse_i32(&vals[3]),
                parse_i32(&vals[4]),
                parse_i32(&vals[5]),
            ) {
                return TimingPoint::TimingPoint(Tp {
                    time: t as i32,
                    beat_length: bl,
                    meter: m,
                    sample_set: ss,
                    sample_index: si,
                    volume: v,
                    uninherited: true,
                    effects: 0,
                });
            }
        }
        _ => {}
    }

    TimingPoint::Comment(line.to_string())
}

fn parse_colour(s: &str) -> Option<Colour> {
    let nums = parse_csv_ints(s)?;
    if nums.len() == 3 {
        Some(Colour {
            r: nums[0],
            g: nums[1],
            b: nums[2],
        })
    } else {
        None
    }
}

fn parse_colour_line(line: &str) -> ColourSetting {
    let Some((key, val)) = split_kv(line) else {
        return ColourSetting::Comment(line.to_string());
    };

    if let Some(num_str) = key.strip_prefix("Combo")
        && !num_str.is_empty()
        && num_str.bytes().all(|b| b.is_ascii_digit())
        && let (Ok(num), Some(col)) = (num_str.parse::<i32>(), parse_colour(val))
    {
        return ColourSetting::Combo(num, col);
    }

    match key {
        "SliderTrackOverride" => parse_colour(val)
            .map(ColourSetting::SliderTrackOverride)
            .unwrap_or_else(|| ColourSetting::Comment(line.to_string())),
        "SliderBorder" => parse_colour(val)
            .map(ColourSetting::SliderBorder)
            .unwrap_or_else(|| ColourSetting::Comment(line.to_string())),
        _ => ColourSetting::Comment(line.to_string()),
    }
}

fn join_remainder(vals: &[Cow<'_, str>]) -> String {
    let mut out = String::new();
    for (i, v) in vals.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(v);
    }
    out
}

fn parse_obj_no_end_time(vals: &[Cow<'_, str>]) -> Option<ObjNoEndTime> {
    if vals.len() < 5 {
        return None;
    }
    Some(ObjNoEndTime {
        x: parse_i32(&vals[0])?,
        y: parse_i32(&vals[1])?,
        time: parse_i32(&vals[2])?,
        typeval: parse_i32(&vals[3])?,
        hit_sound: parse_i32(&vals[4])?,
        remainder: join_remainder(&vals[5..]),
    })
}

fn parse_spinner(vals: &[Cow<'_, str>]) -> Option<ObjWithEndTime> {
    if vals.len() < 6 {
        return None;
    }
    Some(ObjWithEndTime {
        x: parse_i32(&vals[0])?,
        y: parse_i32(&vals[1])?,
        time: parse_i32(&vals[2])?,
        typeval: parse_i32(&vals[3])?,
        hit_sound: parse_i32(&vals[4])?,
        end_time: parse_i32(&vals[5])?,
        remainder: join_remainder(&vals[6..]),
    })
}

fn parse_hold(vals: &[Cow<'_, str>]) -> Option<ObjWithEndTime> {
    if vals.len() < 6 {
        return None;
    }
    let (end_str, first_rem) = vals[5].split_once(':')?;
    if end_str.is_empty() || !end_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut remainder = first_rem.to_string();
    for v in &vals[6..] {
        remainder.push(',');
        remainder.push_str(v);
    }
    Some(ObjWithEndTime {
        x: parse_i32(&vals[0])?,
        y: parse_i32(&vals[1])?,
        time: parse_i32(&vals[2])?,
        typeval: parse_i32(&vals[3])?,
        hit_sound: parse_i32(&vals[4])?,
        end_time: end_str.parse::<i32>().ok()?,
        remainder,
    })
}

fn parse_hit_object_line(line: &str) -> HitObject {
    let vals = split_csv(line);
    if vals.len() < 4 {
        return HitObject::Comment(line.to_string());
    }
    let Some(typeval) = parse_i32(&vals[3]) else {
        return HitObject::Comment(line.to_string());
    };

    if (typeval & 1) != 0 {
        parse_obj_no_end_time(&vals)
            .map(HitObject::HitCircle)
            .unwrap_or_else(|| HitObject::Comment(line.to_string()))
    } else if (typeval & 2) != 0 {
        parse_obj_no_end_time(&vals)
            .map(HitObject::Slider)
            .unwrap_or_else(|| HitObject::Comment(line.to_string()))
    } else if (typeval & 8) != 0 {
        parse_spinner(&vals)
            .map(HitObject::Spinner)
            .unwrap_or_else(|| HitObject::Comment(line.to_string()))
    } else if (typeval & 128) != 0 {
        parse_hold(&vals)
            .map(HitObject::Hold)
            .unwrap_or_else(|| HitObject::Comment(line.to_string()))
    } else {
        HitObject::Comment(line.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_OSU: &str = "\u{feff}osu file format v14\r\n\
\r\n\
[General]\r\n\
AudioFilename: audio.mp3\r\n\
AudioLeadIn: 0\r\n\
PreviewTime: 45000\r\n\
Countdown: 0\r\n\
SampleSet: Normal\r\n\
StackLeniency: 0.7\r\n\
Mode: 0\r\n\
LetterboxInBreaks: 0\r\n\
WidescreenStoryboard: 1\r\n\
\r\n\
[Editor]\r\n\
Bookmarks: 1000,2000,3000\r\n\
DistanceSpacing: 1.2\r\n\
BeatDivisor: 4\r\n\
GridSize: 8\r\n\
TimelineZoom: 1.5\r\n\
\r\n\
[Metadata]\r\n\
Title:Test: Song\r\n\
TitleUnicode:テスト曲\r\n\
Artist:Artist Name\r\n\
ArtistUnicode:アーティスト\r\n\
Creator:Mapper\r\n\
Version:Insane\r\n\
Source:Anime\r\n\
Tags:tag1 tag2 tag3\r\n\
BeatmapID:123456\r\n\
BeatmapSetID:654321\r\n\
\r\n\
[Difficulty]\r\n\
HPDrainRate:6\r\n\
CircleSize:4.5\r\n\
OverallDifficulty:8\r\n\
ApproachRate:9.2\r\n\
SliderMultiplier:1.4\r\n\
SliderTickRate:1\r\n\
\r\n\
[Events]\r\n\
//Background and Video events\r\n\
0,0,\"bg, with comma.jpg\",0,0\r\n\
Video,1500,\"intro.mp4\"\r\n\
//Break Periods\r\n\
2,10000,15000\r\n\
\r\n\
[TimingPoints]\r\n\
0,500,4,1,0,80,1,0\r\n\
2000,-50,4,1,0,80,0,0\r\n\
4000,333.3333333333333,4,1,0,80,1,0\r\n\
10000,500,4,1,0,80,1,0\r\n\
\r\n\
[Colours]\r\n\
Combo1 : 255,100,50\r\n\
SliderTrackOverride : 10,20,30\r\n\
SliderBorder : 200,210,220\r\n\
\r\n\
[HitObjects]\r\n\
100,100,1000,5,0,0:0:0:0:\r\n\
200,150,3000,6,2,B|250:200|300:150,2,140,2|0|0,0:0|0:0|0:0,0:0:0:0:\r\n\
256,192,6000,12,0,9000,0:0:0:0:\r\n\
64,192,12000,128,0,15000:0:0:0:0:\r\n";

    #[test]
    fn parse_and_getters_work() {
        let map = Beatmap::from_str(SAMPLE_OSU, PathBuf::from("test.osu")).unwrap();
        assert!(map.valid());
        assert_eq!(map.audio_filename(), "audio.mp3");
        assert_eq!(map.mode(), GameMode::Osu);
        assert_eq!(map.title(), "Test: Song");
        assert_eq!(map.title_unicode(), "テスト曲");
        assert_eq!(map.artist(), "Artist Name");
        assert_eq!(map.artist_unicode(), "アーティスト");
        assert_eq!(map.creator(), "Mapper");
        assert_eq!(map.version(), "Insane");
        assert_eq!(map.source(), "Anime");
        assert_eq!(map.tags(), vec!["tag1", "tag2", "tag3"]);
        assert_eq!(map.beatmap_id(), 123456);
        assert_eq!(map.beatmap_set_id(), 654321);
        assert_eq!(map.hp_drain_rate(), 6.0);
        assert_eq!(map.circle_size(), 4.5);
        assert_eq!(map.overall_difficulty(), 8.0);
        assert_eq!(map.approach_rate(), 9.2);
        assert_eq!(map.slider_tick_rate(), 1.0);
        assert_eq!(map.background(), "bg, with comma.jpg");
        assert_eq!(map.hit_object_count(), 4);

        assert!(matches!(
            &map.colours[0],
            ColourSetting::Combo(1, Colour { r: 255, g: 100, b: 50 })
        ));
        assert!(matches!(
            &map.colours[1],
            ColourSetting::SliderTrackOverride(Colour { r: 10, g: 20, b: 30 })
        ));
        assert!(matches!(
            &map.colours[2],
            ColourSetting::SliderBorder(Colour { r: 200, g: 210, b: 220 })
        ));
    }

    #[test]
    fn setters_update_in_place() {
        let mut map = Beatmap::from_str(SAMPLE_OSU, PathBuf::from("test.osu")).unwrap();
        let orig_gen_len = map.general.len();
        map.set_audio_filename("new.mp3".to_string());
        map.set_mode(GameMode::Mania);
        map.set_version("Hard".to_string());
        map.set_tags(vec!["alpha".to_string(), "beta".to_string()]);
        map.set_hp_drain_rate(7.5);
        map.set_circle_size(5.0);
        map.set_overall_difficulty(9.0);
        map.set_approach_rate(10.0);

        assert_eq!(map.general.len(), orig_gen_len);
        assert_eq!(map.audio_filename(), "new.mp3");
        assert_eq!(map.mode(), GameMode::Mania);
        assert_eq!(map.version(), "Hard");
        assert_eq!(map.tags(), vec!["alpha", "beta"]);
        assert_eq!(map.hp_drain_rate(), 7.5);
        assert_eq!(map.circle_size(), 5.0);
        assert_eq!(map.overall_difficulty(), 9.0);
        assert_eq!(map.approach_rate(), 10.0);
    }

    #[test]
    fn odd_quote_count_csv_splitting() {
        let fields = split_csv("0,0,\"broken\"\"name.jpg,0,0");
        let refs: Vec<&str> = fields.iter().map(|c| c.as_ref()).collect();
        assert_eq!(refs, vec!["0", "0", "brokenname.jpg", "0", "0"]);

        let empty_quotes = split_csv("0,0,\"\",0,0");
        assert_eq!(empty_quotes[2].as_ref(), "\"\"");
    }

    #[test]
    fn v5_timing_points_default_uninherited_and_effects() {
        let osu = "osu file format v5\n\
[General]\n\
AudioFilename: a.mp3\n\
[TimingPoints]\n\
1000.9,400,4,1,0,70\n\
[HitObjects]\n\
0,0,5000,1,0,0:0:0:0:\n";
        let map = Beatmap::from_str(osu, PathBuf::from("v5.osu")).unwrap();
        match &map.timing_points[0] {
            TimingPoint::TimingPoint(tp) => {
                assert_eq!(tp.time, 1000);
                assert_eq!(tp.beat_length, 400.0);
                assert!(tp.uninherited);
                assert_eq!(tp.effects, 0);
            }
            _ => panic!("expected timing point"),
        }
        assert!((map.bpm() - 150.0).abs() < 1e-9);
    }

    #[test]
    fn dominant_min_max_bpm() {
        let map = Beatmap::from_str(SAMPLE_OSU, PathBuf::from("test.osu")).unwrap();
        // 500ms/beat (120 BPM): [0, 4000) + [10000, 12000) = 6000ms
        // 333.333ms/beat (180 BPM): [4000, 10000) = 6000ms
        // Exact tie -> first seen (120 BPM) wins, matching F# List.maxBy.
        assert!((map.bpm() - 120.0).abs() < 1e-6);
        assert!((map.min_bpm() - 120.0).abs() < 1e-6);
        assert!((map.max_bpm() - 180.0).abs() < 1e-6);
    }

    #[test]
    fn bpm_handles_empty_and_invalid_timing_points() {
        let empty = "[General]\nAudioFilename: a.mp3\n[TimingPoints]\n0,-100,4,1,0,50,0,0\n100,0,4,1,0,50,1,0\n200,-500,4,1,0,50,1,0\n[HitObjects]\n0,0,1000,1,0\n";
        let map = Beatmap::from_str(empty, PathBuf::from("empty.osu")).unwrap();
        assert_eq!(map.bpm(), 0.0);
        assert_eq!(map.min_bpm(), 0.0);
        assert_eq!(map.max_bpm(), 0.0);
    }

    #[test]
    fn missing_approach_rate_falls_back_to_od() {
        let osu = "[General]\nAudioFilename: a.mp3\n[Difficulty]\nHPDrainRate:5\nCircleSize:4\nOverallDifficulty:7.5\n";
        let map = Beatmap::from_str(osu, PathBuf::from("old.osu")).unwrap();
        assert_eq!(map.approach_rate(), 7.5);
    }

    #[test]
    fn set_rate_is_idempotent_and_preserves_slider_variant() {
        let mut map_twice = Beatmap::from_str(SAMPLE_OSU, PathBuf::from("test.osu")).unwrap();
        let mut map_once = map_twice.clone();

        map_twice.set_rate(1.5);
        map_twice.set_rate(1.25);
        map_once.set_rate(1.25);

        // No-op on non-positive rates.
        let before = map_once.to_osu_string();
        map_once.set_rate(0.0);
        map_once.set_rate(-2.0);
        assert_eq!(map_once.to_osu_string(), before);

        assert_eq!(map_twice.to_osu_string(), map_once.to_osu_string());

        // Check preview time, video, break, timing points, and hit objects.
        assert!(matches!(
            map_once.general.iter().find(|g| matches!(g, GeneralInfo::PreviewTime(_))),
            Some(GeneralInfo::PreviewTime(36000))
        ));
        assert!(matches!(
            &map_once.events[2],
            BeatmapEvent::Video(VideoEvent { start_time: 1200, .. })
        ));
        assert!(matches!(
            &map_once.events[4],
            BeatmapEvent::Break(BreakEvent { start_time: 8000, end_time: 12000 })
        ));
        // Uninherited TP divides both time and beat_length.
        match &map_once.timing_points[0] {
            TimingPoint::TimingPoint(tp) => {
                assert_eq!(tp.time, 0);
                assert!((tp.beat_length - 400.0).abs() < 1e-9);
            }
            _ => panic!("expected timing point"),
        }
        // Inherited TP divides time only.
        match &map_once.timing_points[1] {
            TimingPoint::TimingPoint(tp) => {
                assert_eq!(tp.time, 1600);
                assert_eq!(tp.beat_length, -50.0);
            }
            _ => panic!("expected timing point"),
        }
        // HitObjects: HitCircle, Slider kept as Slider, Spinner, Hold.
        assert!(matches!(&map_once.hit_objects[0], HitObject::HitCircle(o) if o.time == 800));
        assert!(matches!(&map_once.hit_objects[1], HitObject::Slider(o) if o.time == 2400 && o.typeval == 6));
        assert!(matches!(&map_once.hit_objects[2], HitObject::Spinner(o) if o.time == 4800 && o.end_time == 7200));
        assert!(matches!(&map_once.hit_objects[3], HitObject::Hold(o) if o.time == 9600 && o.end_time == 12000));
    }

    #[test]
    fn remove_spinners_after_set_rate() {
        let mut map = Beatmap::from_str(SAMPLE_OSU, PathBuf::from("test.osu")).unwrap();
        map.set_rate(2.0);
        map.remove_spinners();
        assert_eq!(map.hit_object_count(), 3);
        assert!(map.hit_objects.iter().all(|o| !matches!(o, HitObject::Spinner(_))));
        assert!(matches!(&map.hit_objects[0], HitObject::HitCircle(o) if o.time == 500));
    }

    #[test]
    fn remove_long_notes_converts_mania_holds_only() {
        // Non-mania maps are untouched
        let mut std_map = Beatmap::from_str(SAMPLE_OSU, PathBuf::from("std.osu")).unwrap();
        assert!(std_map.has_long_notes());
        std_map.remove_long_notes();
        assert!(std_map.hit_objects.iter().any(|o| matches!(o, HitObject::Hold(_))));

        // Mania map converts holds into normal hit circles preserving new-combo bit & hitsample
        let mania_osu = "[General]\nAudioFilename: a.mp3\nMode: 3\n\
[Difficulty]\nCircleSize: 4\nOverallDifficulty: 8\n\
[HitObjects]\n\
64,192,1000,1,0,0:0:0:0:\n\
192,192,2000,128,2,4000:0:0:0:0:custom.wav\n\
320,192,3000,132,0,5000:0:0:0:0:\n";
        let mut map = Beatmap::from_str(mania_osu, PathBuf::from("mania.osu")).unwrap();
        assert!(map.has_long_notes());
        map.set_rate(2.0);
        map.remove_long_notes();

        assert_eq!(map.hit_object_count(), 3);
        assert!(map.hit_objects.iter().all(|o| !matches!(o, HitObject::Hold(_))));
        assert!(matches!(
            &map.hit_objects[0],
            HitObject::HitCircle(o) if o.x == 64 && o.time == 500 && o.typeval == 1
        ));
        assert!(matches!(
            &map.hit_objects[1],
            HitObject::HitCircle(o)
                if o.x == 192 && o.time == 1000 && o.typeval == 1 && o.hit_sound == 2 && o.remainder == "0:0:0:0:custom.wav"
        ));
        assert!(matches!(
            &map.hit_objects[2],
            HitObject::HitCircle(o) if o.x == 320 && o.time == 1500 && o.typeval == 5
        ));

        // Round-trip serialization preserves converted hit circles
        let reparsed = Beatmap::from_str(&map.to_osu_string(), PathBuf::from("mania2.osu")).unwrap();
        assert!(!reparsed.has_long_notes());
        assert_eq!(reparsed.hit_object_count(), 3);
    }

    #[test]
    fn convert_to_long_notes_handles_bpm_changes_override_and_edge_cases() {
        // Non-mania maps are untouched
        let mut std_map = Beatmap::from_str(SAMPLE_OSU, PathBuf::from("std.osu")).unwrap();
        let before = std_map.to_osu_string();
        std_map.convert_to_long_notes(FullLnSettings::default(), 1.0);
        assert_eq!(std_map.to_osu_string(), before);

        // 7K mania map with BPM change, pre-red-line note, existing LN, stacked duplicate,
        // custom hitsounds/samples, and combo bits.
        // 600ms beat = 100 BPM (1/4 = 150ms); 300ms beat = 200 BPM (1/4 = 75ms)
        let mania_7k = "[General]\nAudioFilename: a.mp3\nMode: 3\n\
[Difficulty]\nCircleSize: 7\nOverallDifficulty: 8\n\
[TimingPoints]\n\
1000,600,4,1,0,100,1,0\n\
2000,300,4,1,0,100,1,0\n\
[HitObjects]\n\
36,192,500,5,2,0:0:0:0:hit.wav\n\
36,192,1000,1,0,0:0:0:0:\n\
36,192,1200,1,0,0:0:0:0:\n\
36,192,1200,1,0,0:0:0:0:\n\
36,192,3000,128,4,3500:0:0:0:0:ln.wav\n\
36,192,4000,1,0,0:0:0:0:\n\
475,192,1000,1,0,0:0:0:0:\n\
475,192,1600,1,0,0:0:0:0:\n";

        // FLN mode (override_existing_lns = true)
        let mut fln = Beatmap::from_str(mania_7k, PathBuf::from("7k.osu")).unwrap();
        assert!(fln.has_hit_circles());
        fln.convert_to_long_notes(FullLnSettings::default(), 1.0);

        // t=500 -> next=1000 (red line at 1000 not strictly before 1000 -> uses 600ms -> gap 150ms) => 850 (len 350 >= 148)
        assert!(matches!(
            &fln.hit_objects[0],
            HitObject::Hold(h) if h.time == 500 && h.end_time == 850 && h.typeval == 132 && h.hit_sound == 2 && h.remainder == "0:0:0:0:hit.wav"
        ));
        // t=1000 -> next=1200 (gap 150ms) => 1050 (len 50 < 148) => stays rice
        assert!(matches!(
            &fln.hit_objects[1],
            HitObject::HitCircle(c) if c.time == 1000
        ));
        // Both stacked notes at t=1200 -> next=3000 (red line at 2000 < 3000 -> uses 300ms -> gap 75ms) => 2925
        assert!(matches!(
            &fln.hit_objects[2],
            HitObject::Hold(h) if h.time == 1200 && h.end_time == 2925
        ));
        assert!(matches!(
            &fln.hit_objects[3],
            HitObject::Hold(h) if h.time == 1200 && h.end_time == 2925
        ));
        // Existing LN at t=3000..3500 overridden -> next=4000 (300ms -> gap 75ms) => 3925, preserving sample
        assert!(matches!(
            &fln.hit_objects[4],
            HitObject::Hold(h) if h.time == 3000 && h.end_time == 3925 && h.hit_sound == 4 && h.remainder == "0:0:0:0:ln.wav"
        ));
        // Last note in lane 0 stays rice
        assert!(matches!(
            &fln.hit_objects[5],
            HitObject::HitCircle(c) if c.time == 4000
        ));
        // Lane 6 (x=475): t=1000 -> next=1600 (gap 150ms) => 1450
        assert!(matches!(
            &fln.hit_objects[6],
            HitObject::Hold(h) if h.x == 475 && h.time == 1000 && h.end_time == 1450
        ));
        assert!(matches!(
            &fln.hit_objects[7],
            HitObject::HitCircle(c) if c.x == 475 && c.time == 1600
        ));

        // INV mode (override_existing_lns = false) keeps existing LN tail at 3500 untouched
        let mut inv = Beatmap::from_str(mania_7k, PathBuf::from("7k_inv.osu")).unwrap();
        let inv_settings = FullLnSettings {
            override_existing_lns: false,
            ..FullLnSettings::default()
        };
        inv.convert_to_long_notes(inv_settings, 1.0);
        assert!(matches!(
            &inv.hit_objects[4],
            HitObject::Hold(h) if h.time == 3000 && h.end_time == 3500
        ));

        // Ms mode with DT ms_scale = 1.5 and 2ms leniency
        let mut ms_map = Beatmap::from_str(
            "[General]\nAudioFilename: a.mp3\nMode: 3\n\
[Difficulty]\nCircleSize: 4\nOverallDifficulty: 8\n\
[HitObjects]\n\
64,192,1000,1,0,0:0:0:0:\n\
64,192,1297,1,0,0:0:0:0:\n",
            PathBuf::from("ms.osu"),
        )
        .unwrap();
        let ms_settings = FullLnSettings {
            gap_value: 100,
            gap_unit: LnMeasureUnit::Ms,
            min_len_value: 100,
            min_len_unit: LnMeasureUnit::Ms,
            override_existing_lns: true,
        };
        // ms_scale=1.0 -> gap=100, end=1197, len=197 >= 98 -> Hold
        ms_map.convert_to_long_notes(ms_settings, 1.0);
        assert!(matches!(
            &ms_map.hit_objects[0],
            HitObject::Hold(h) if h.time == 1000 && h.end_time == 1197
        ));
        // ms_scale=1.5 -> gap=150, end=1148, len=148 >= threshold (150 - 2 = 148) -> Hold
        let mut ms_dt = Beatmap::from_str(
            "[General]\nAudioFilename: a.mp3\nMode: 3\n\
[Difficulty]\nCircleSize: 4\nOverallDifficulty: 8\n\
[HitObjects]\n\
64,192,1000,1,0,0:0:0:0:\n\
64,192,1298,1,0,0:0:0:0:\n",
            PathBuf::from("ms_dt.osu"),
        )
        .unwrap();
        ms_dt.convert_to_long_notes(ms_settings, 1.5);
        assert!(matches!(
            &ms_dt.hit_objects[0],
            HitObject::Hold(h) if h.time == 1000 && h.end_time == 1148
        ));

        // Round-trip serialization preserves converted holds
        let reparsed = Beatmap::from_str(&fln.to_osu_string(), PathBuf::from("7k_out.osu")).unwrap();
        assert_eq!(reparsed.hit_object_count(), fln.hit_object_count());
        assert!(matches!(
            &reparsed.hit_objects[4],
            HitObject::Hold(h) if h.end_time == 3925 && h.remainder == "0:0:0:0:ln.wav"
        ));
    }

    #[test]
    fn convert_to_long_notes_turns_short_existing_hold_into_rice_in_fln_mode() {
        let osu = "[General]\nAudioFilename: a.mp3\nMode: 3\n\
[Difficulty]\nCircleSize: 4\nOverallDifficulty: 8\n\
[TimingPoints]\n\
0,500,4,1,0,100,1,0\n\
[HitObjects]\n\
64,192,0,128,0,100:0:0:0:0:\n\
64,192,200,1,0,0:0:0:0:\n";
        let mut map = Beatmap::from_str(osu, PathBuf::from("short_ln.osu")).unwrap();
        map.convert_to_long_notes(FullLnSettings::default(), 1.0);
        // gap=125ms -> new_end=75, len=75 < 123 -> converted to rice
        assert!(matches!(
            &map.hit_objects[0],
            HitObject::HitCircle(c) if c.time == 0 && c.typeval == 1
        ));
    }

    #[test]
    fn remove_sv_normalizes_bpm_and_preserves_metadata_changes() {
        // Non-mania maps are untouched
        let mut std_map = Beatmap::from_str(SAMPLE_OSU, PathBuf::from("std.osu")).unwrap();
        assert!(!std_map.has_sv());
        let before = std_map.to_osu_string();
        std_map.remove_sv();
        assert_eq!(std_map.to_osu_string(), before);

        // Multi-BPM mania map: 300ms (200 BPM) dominates (0..4000 vs 4000..5000 vs 5000..6000)
        // 600ms (100 BPM) -> normalized SV = -(300/600)*100 = -50 (2.0x)
        // 150ms (400 BPM) -> normalized SV = -(300/150)*100 = -200 (0.5x)
        let osu = "[General]\nAudioFilename: a.mp3\nMode: 3\n\
[Difficulty]\nCircleSize: 4\nOverallDifficulty: 8\n\
[TimingPoints]\n\
0,300,4,1,0,80,1,0\n\
1000,-25,4,1,0,80,0,0\n\
2000,-400,4,2,3,50,0,1\n\
2500,-50,4,2,3,50,0,1\n\
4000,600,4,1,0,80,1,0\n\
5000,150,4,1,0,80,1,0\n\
[HitObjects]\n\
64,192,0,1,0,0:0:0:0:\n\
64,192,6000,1,0,0:0:0:0:\n";
        let mut map = Beatmap::from_str(osu, PathBuf::from("nsv.osu")).unwrap();
        assert!(map.has_sv());
        map.remove_sv();

        let tps: Vec<&Tp> = map
            .timing_points
            .iter()
            .filter_map(|tp| match tp {
                TimingPoint::TimingPoint(t) => Some(t),
                TimingPoint::Comment(_) => None,
            })
            .collect();

        // Expect:
        // 0: red 300ms (base -> 1.0x, no extra green line needed)
        // 2000: green -100 (kept because sample/volume/kiai changed)
        // 4000: red 600ms + green -50
        // 5000: red 150ms + green -200
        assert_eq!(tps.len(), 6);
        assert!(tps[0].uninherited && tps[0].time == 0 && (tps[0].beat_length - 300.0).abs() < 1e-6);
        assert!(
            !tps[1].uninherited
                && tps[1].time == 2000
                && (tps[1].beat_length + 100.0).abs() < 1e-6
                && tps[1].sample_set == 2
                && tps[1].sample_index == 3
                && tps[1].volume == 50
                && tps[1].effects == 1
        );
        assert!(tps[2].uninherited && tps[2].time == 4000 && (tps[2].beat_length - 600.0).abs() < 1e-6);
        assert!(!tps[3].uninherited && tps[3].time == 4000 && (tps[3].beat_length + 50.0).abs() < 1e-6);
        assert!(tps[4].uninherited && tps[4].time == 5000 && (tps[4].beat_length - 150.0).abs() < 1e-6);
        assert!(!tps[5].uninherited && tps[5].time == 5000 && (tps[5].beat_length + 200.0).abs() < 1e-6);

        // Single-BPM map with no SV reports has_sv() == false
        let plain = "[General]\nAudioFilename: a.mp3\nMode: 3\n\
[Difficulty]\nCircleSize: 4\nOverallDifficulty: 8\n\
[TimingPoints]\n\
0,500,4,1,0,80,1,0\n\
2000,500,4,1,0,80,1,0\n\
[HitObjects]\n\
64,192,0,1,0,0:0:0:0:\n";
        let plain_map = Beatmap::from_str(plain, PathBuf::from("plain.osu")).unwrap();
        assert!(!plain_map.has_sv());
    }

    #[test]
    fn round_trip_serialization() {
        let map = Beatmap::from_str(SAMPLE_OSU, PathBuf::from("test.osu")).unwrap();
        let serialized = map.to_osu_string();
        assert!(serialized.starts_with("osu file format v14\r\n\r\n"));
        assert!(serialized.contains("[General]\r\n"));
        assert!(serialized.contains("[Editor]\r\n"));
        assert!(serialized.contains("[Metadata]\r\n"));
        assert!(serialized.contains("[Difficulty]\r\n"));
        assert!(serialized.contains("[Events]\r\n"));
        assert!(serialized.contains("[TimingPoints]\r\n"));
        assert!(serialized.contains("[Colours]\r\n"));
        assert!(serialized.contains("[HitObjects]\r\n"));

        let reparsed = Beatmap::from_str(&serialized, PathBuf::from("test2.osu")).unwrap();
        assert_eq!(reparsed.to_osu_string(), serialized);
    }

    #[test]
    fn format_f64_trims_cleanly() {
        let mut s = String::new();
        write_f64(&mut s, 5.0);
        assert_eq!(s, "5");
        s.clear();
        write_f64(&mut s, -0.0);
        assert_eq!(s, "0");
        s.clear();
        write_f64(&mut s, 9.25);
        assert_eq!(s, "9.25");
        s.clear();
        write_f64(&mut s, 333.3333333333333);
        assert_eq!(s, "333.3333333333333");
    }
}
