//! The Simple workspace's Timeline: a beginner's timeline over the same sequence.
//!
//! - A **main track** (V1) that is magnetic: its clips always sit back to back from the start;
//!   deleting, trimming or moving one closes the gap (`timeline.magnetic`), and dragging a clip
//!   along it reorders the clips.
//! - **Overlays** (the other video tracks: pictures, videos, texts, shapes) above it, shown only
//!   when they hold something; a clip dropped where another sits gets a new track.
//! - A video's **sound stays inside its clip** (a waveform under the pictures) while the two are
//!   linked; Extract audio unlinks them, and the sound then shows on its own audio track.
//!   Music and sounds that came on their own sit on the audio tracks below.
//! - Clips are strips of pictures with their name and length; texts and shapes are coloured bars.
//! - A ruler in minutes and seconds, a white playhead, track headers with only lock, visibility
//!   and sound, a button on each cut of the main track to add a transition.
//! - Selecting: a click (Shift or Ctrl adds), a box dragged from an empty place, Ctrl+A. Dragging
//!   one of several selected clips moves them all: selected main-track clips go together as a
//!   block, the others keep their tracks and move by the same time (one that would land on
//!   another clip goes to a new track).
//! - A scroll bar under the tracks (its ends zoom), and the view follows the playhead while playing.
//! - An up-and-down scroll bar right of the tracks when they don't fit.
//!
//! The professional Timeline (`super::show`) is untouched; this one draws the same sequence and
//! edits it only through engine commands. Automation ids: `timeline.simple` (the area),
//! `timeline.simple.clip.<id>`, `timeline.simple.transition.<id>`, `timeline.simple.addTransition.<clip>`,
//! `timeline.simple.header.<track>.<lock|eye|sound>`, `timeline.simple.zoom`, `timeline.zoomBar`.

use std::collections::{HashMap, HashSet};

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use filmcraft_project::{ClipId, ItemKind, Sequence, TrackId, TrackItem, TrackKind, TransitionId};
use filmcraft_time::Tick;
use serde_json::{Value, json};

use super::layout::{Layout, Row};
use super::waveforms::draw_waveform;
use crate::FilmcraftApp;
use crate::icons::{self, Icon};
use crate::theme::Tokens;

const HEADER_W: f32 = 78.0;
const RULER_H: f32 = 26.0;
const MAIN_H: f32 = 72.0;
const OVERLAY_H: f32 = 40.0;
const AUDIO_H: f32 = 40.0;
const ROW_GAP: f32 = 6.0;
/// The empty strips above the overlays and below the sound: drop there for a new track.
const ZONE_H: f32 = 22.0;
/// How near a clip's end the pointer takes hold of it to trim.
const EDGE: f32 = 8.0;
/// How near (points) a moved clip snaps to the playhead and to other clips' ends.
const SNAP: f32 = 9.0;
/// The scroll bar's strip under the tracks.
const BAR_H: f32 = 18.0;
/// The up-and-down scroll bar's strip right of the tracks.
const VBAR_W: f32 = 12.0;
/// The band under a main-track clip's pictures that shows its sound.
const SOUND_H: f32 = 18.0;
/// The transition the button on a cut adds.
const DEFAULT_TRANSITION: &str = "cross_dissolve";

/// Look of a text clip, a shape clip, and a sound clip.
const TEXT_FILL: Color32 = Color32::from_rgb(0x8e, 0x4b, 0xc9);
const SHAPE_FILL: Color32 = Color32::from_rgb(0x1f, 0x8f, 0x8a);
const AUDIO_FILL: Color32 = Color32::from_rgb(0x1d, 0x5e, 0x8c);
const VIDEO_FILL: Color32 = Color32::from_rgb(0x2a, 0x3a, 0x4a);
const EFFECT_FILL: Color32 = Color32::from_rgb(0xc0, 0x39, 0x7b);
const CAPTION_FILL: Color32 = Color32::from_rgb(0xb8, 0x86, 0x1b);
const CAPTION_H: f32 = 28.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lane {
    /// A caption track: the captions as bars with their words, above everything.
    Captions,
    Overlay,
    Main,
    Audio,
}

#[derive(Clone, Copy, Debug)]
struct LaneRow {
    lane: Lane,
    track: TrackId,
    /// Index among the sequence's video or audio tracks.
    index: usize,
    rect: Rect,
}

/// The layout of one frame.
struct View {
    content: Rect,
    ruler: Rect,
    rows: Vec<LaneRow>,
    top_zone: Rect,
    bottom_zone: Rect,
    pps: f64,
    scroll: f64,
    /// How far the rows scroll up and down (0 when they fit).
    max_off: f32,
    /// Audio clips linked to a video clip: drawn inside it, not on their own track.
    hidden: HashSet<ClipId>,
    /// A video clip's linked sound.
    sound_of: HashMap<ClipId, ClipId>,
}

impl View {
    fn x_of(&self, t: Tick) -> f32 {
        self.content.min.x + ((t.seconds() - self.scroll) * self.pps) as f32
    }
    fn tick_at(&self, x: f32) -> Tick {
        Tick::from_seconds_f64((self.scroll + f64::from(x - self.content.min.x) / self.pps).max(0.0))
    }
    fn row_at(&self, y: f32) -> Option<LaneRow> {
        self.rows.iter().find(|r| y >= r.rect.min.y - ROW_GAP / 2.0 && y < r.rect.max.y + ROW_GAP / 2.0).copied()
    }
    fn main(&self) -> Option<LaneRow> {
        self.rows.iter().find(|r| r.lane == Lane::Main).copied()
    }
    fn clip_rect(&self, row: &LaneRow, it: &TrackItem) -> Rect {
        Rect::from_min_max(pos2(self.x_of(it.start), row.rect.min.y), pos2(self.x_of(it.end()).max(self.x_of(it.start) + 2.0), row.rect.max.y))
    }
}

/// An interaction that lasts while the button is held.
#[derive(Clone, Copy, Debug)]
enum Drag {
    /// Moving the playhead along the ruler or the empty timeline.
    Scrub,
    /// Moving a clip; `grab` is where (seconds) in the clip it was taken; `group`: the selection
    /// moves with it.
    Move { clip: ClipId, grab: f64, group: bool },
    /// Selecting the clips a box from `from` to the pointer touches; `add` keeps the selection.
    Marquee { from: Pos2, add: bool },
    /// Trimming a clip's start (`head`) or end.
    Trim { clip: ClipId, head: bool, from_x: f32 },
}

fn drag_id() -> egui::Id {
    egui::Id::unique("simple-timeline-drag")
}

/// What lies under the pointer.
#[derive(Clone, Copy, Debug)]
enum Hit {
    Ruler,
    Transition(TransitionId),
    /// The add-transition button on the cut after this main-track clip.
    AddTransition(ClipId),
    Clip {
        clip: ClipId,
        edge: Option<bool>,
    },
    Empty,
}

/// Where a dragged clip would go.
#[derive(Clone, Copy, Debug)]
enum Target {
    /// Into the main track, before its `index`th other clip; `x` is the insertion line.
    Main { index: usize, x: f32 },
    /// Onto `track` at `time`.
    Track { track: TrackId, time: Tick },
    /// Onto a new video or audio track at `time`.
    New { audio: bool, time: Tick },
}

/// Draw and run the Timeline over `rect`.
pub(crate) fn show(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect) {
    let project = app.session.project.clone();
    let Some(seq_id) = app.session.state.active_sequence else {
        super::empty_state(app, ui, rect);
        return;
    };
    let Some(seq) = project.sequence(seq_id) else {
        super::empty_state(app, ui, rect);
        return;
    };
    let t = app.tokens;
    let ctx = ui.ctx().clone();
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, 0.0, t.tl_bg);
    let content = Rect::from_min_max(pos2(rect.min.x + HEADER_W, rect.min.y + RULER_H), rect.max - vec2(VBAR_W + 2.0, BAR_H));
    app.last_timeline_width = content.width();
    super::animate_view(app, &ctx, content, seq_id, seq);
    let view = build(app, seq, rect, content);
    // the professional Timeline's layout, for code that reads it (zoom commands, the control channel)
    app.tl.layout = Some(Layout {
        content,
        ruler: view.ruler,
        rows: view
            .rows
            .iter()
            .filter(|r| r.lane != Lane::Captions)
            .map(|r| Row {
                track: r.track,
                kind: if r.lane == Lane::Audio { TrackKind::Audio } else { TrackKind::Video },
                index: r.index,
                rect: r.rect,
                lane: false,
            })
            .collect(),
        pps: view.pps,
        scroll: view.scroll,
        split_y: view.main().map_or(content.center().y, |m| m.rect.max.y),
        v_scroll: app.ui.timeline.v_scroll,
        a_scroll: 0.0,
    });

    let area = Rect::from_min_max(view.ruler.min, content.max);
    let resp = ui.interact(area, egui::Id::unique("simple-timeline-area"), Sense::click_and_drag());
    app.auto.add_response("timeline.simple", &resp, "Timeline");
    wheel(app, ui, &view, &resp, seq);

    draw_ruler(app, &painter, &view, seq);
    draw_rows(app, &ctx, &painter, &view, seq);
    headers(app, ui, &painter, &view, seq, rect);
    let hover = resp.hover_pos();
    let hit = hover.map(|p| hit(app, &view, seq, p));
    draw_cut_buttons(app, &painter, &view, seq, hit);
    interact(app, ui, &view, seq, &resp, hit);
    drops(app, ui, &view, seq);
    draw_playhead(app, &painter, &view);
    // the scroll bar: drag it along, its ends zoom, a press beside it jumps there
    let bar = Rect::from_min_max(pos2(content.min.x, rect.max.y - BAR_H + 4.0), pos2(content.max.x, rect.max.y - 4.0));
    super::scrollbars::zoom_scrollbar(app, ui, bar, extent(seq.duration().seconds()), &t);
    // the up-and-down scroll bar, when the rows don't fit: drag it, or press beside it to jump
    let vbar = Rect::from_min_max(pos2(content.max.x + 1.0, content.min.y + 2.0), pos2(content.max.x + 1.0 + VBAR_W, content.max.y - 2.0));
    let mut v = app.ui.timeline.v_scroll;
    if let Some(r) = super::scrollbars::vertical_scrollbar(ui, vbar, &mut v, view.max_off, true, &t, "simple") {
        app.ui.timeline.v_scroll = v;
        app.auto.add_response("timeline.simple.vScrollBar", &r, tl!("Tracks scroll bar"));
        let (value, max) = (f64::from(view.max_off - v), f64::from(view.max_off));
        r.widget_info(move || {
            let mut info = egui::WidgetInfo::labeled(egui::Role::Slider, true, tl!("Tracks scroll bar"));
            info.value = Some(if max > 0.0 { value / max * 100.0 } else { 0.0 });
            info
        });
    }
    if seq.video_tracks.first().is_none_or(|v1| v1.items.is_empty())
        && seq.audio_tracks.iter().all(|a| a.items.is_empty())
        && let Some(m) = view.main()
    {
        painter.text(m.rect.center(), Align2::CENTER_CENTER, tl!("Drag videos and pictures here"), Tokens::ui(13.0), t.text_dim);
    }
}

/// How far this Timeline reaches, in seconds: the video and a little after it (a tenth of it, at
/// least 3 s), where the professional Timeline reaches ten minutes past the end.
pub(crate) fn extent(sequence_seconds: f64) -> f64 {
    let s = sequence_seconds.max(0.0);
    s + (s * 0.1).max(3.0)
}

/// The least points a second this Timeline zooms out to: all of [`extent`] in a view `width` wide.
pub(crate) fn zoom_floor(sequence_seconds: f64, width: f32) -> f64 {
    (f64::from(width.max(0.0)) / extent(sequence_seconds)).clamp(1e-6, 24_000.0)
}

/// Lay out the rows: the overlays that hold something (the highest on top), the main track, the
/// audio tracks that hold sound of their own; scrolled when they don't fit.
fn build(app: &mut FilmcraftApp, seq: &Sequence, rect: Rect, content: Rect) -> View {
    let mut video_link: HashMap<u64, ClipId> = HashMap::new();
    for tr in &seq.video_tracks {
        for it in &tr.items {
            if let Some(l) = it.link {
                video_link.insert(l, it.id);
            }
        }
    }
    let mut hidden = HashSet::new();
    let mut sound_of = HashMap::new();
    for tr in &seq.audio_tracks {
        for it in &tr.items {
            if let Some(v) = it.link.and_then(|l| video_link.get(&l)) {
                hidden.insert(it.id);
                sound_of.entry(*v).or_insert(it.id);
            }
        }
    }
    let captions: Vec<usize> = (0..seq.caption_tracks.len()).filter(|i| !seq.caption_tracks[*i].captions.is_empty()).collect();
    let overlays: Vec<usize> = (1..seq.video_tracks.len()).rev().filter(|i| !seq.video_tracks[*i].items.is_empty()).collect();
    let audio: Vec<usize> = (0..seq.audio_tracks.len()).filter(|i| seq.audio_tracks[*i].items.iter().any(|it| !hidden.contains(&it.id))).collect();
    let total = ZONE_H
        + captions.len() as f32 * (CAPTION_H + ROW_GAP)
        + overlays.len() as f32 * (OVERLAY_H + ROW_GAP)
        + MAIN_H
        + ROW_GAP
        + audio.len() as f32 * (AUDIO_H + ROW_GAP)
        + ZONE_H
        + 8.0;
    let avail = content.height();
    let max_off = (total - avail).max(0.0);
    // `v_scroll` counts up from the bottom (the main track in view); its largest value shows the top
    app.ui.timeline.v_scroll = app.ui.timeline.v_scroll.clamp(0.0, max_off);
    let off = max_off - app.ui.timeline.v_scroll;
    let mut y = content.min.y + 4.0 - off;
    let top_zone = Rect::from_min_size(pos2(content.min.x, y), vec2(content.width(), ZONE_H));
    y += ZONE_H;
    let mut rows = Vec::new();
    let mut push = |lane, index: usize, track: TrackId, h: f32, y: &mut f32| {
        rows.push(LaneRow { lane, track, index, rect: Rect::from_min_size(pos2(content.min.x, *y), vec2(content.width(), h)) });
        *y += h + ROW_GAP;
    };
    for i in captions {
        push(Lane::Captions, i, seq.caption_tracks[i].id, CAPTION_H, &mut y);
    }
    for i in overlays {
        push(Lane::Overlay, i, seq.video_tracks[i].id, OVERLAY_H, &mut y);
    }
    if let Some(v1) = seq.video_tracks.first() {
        push(Lane::Main, 0, v1.id, MAIN_H, &mut y);
    }
    for i in audio {
        push(Lane::Audio, i, seq.audio_tracks[i].id, AUDIO_H, &mut y);
    }
    let bottom_zone = Rect::from_min_size(pos2(content.min.x, y - ROW_GAP / 2.0), vec2(content.width(), ZONE_H));
    View {
        content,
        ruler: Rect::from_min_max(pos2(content.min.x, rect.min.y), pos2(content.max.x, rect.min.y + RULER_H)),
        rows,
        top_zone,
        bottom_zone,
        pps: app.ui.timeline.pps,
        scroll: app.ui.timeline.scroll,
        max_off,
        hidden,
        sound_of,
    }
}

/// Mouse wheel: up and down scroll the rows when they don't fit, sideways otherwise; Shift
/// scrolls sideways; Ctrl (⌘) zooms around the pointer.
fn wheel(app: &mut FilmcraftApp, ui: &egui::Ui, view: &View, resp: &egui::Response, seq: &Sequence) {
    if !resp.hovered() {
        return;
    }
    let (d, mods, zoom) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers, i.zoom_delta()));
    let v = &mut app.ui.timeline;
    if mods.command || (zoom - 1.0).abs() > 1e-3 {
        let factor = if (zoom - 1.0).abs() > 1e-3 { f64::from(zoom) } else { (f64::from(d.y) * 0.01).exp() };
        if (factor - 1.0).abs() > 1e-4
            && let Some(p) = resp.hover_pos()
        {
            let at = view.tick_at(p.x).seconds();
            v.target_pps = (v.target_pps * factor).clamp(zoom_floor(seq.duration().seconds(), view.content.width()), 24_000.0);
            app.tl.zoom_anchor = Some((at, p.x));
        }
        return;
    }
    let sideways = if mods.shift { d.y + d.x } else { d.x };
    if sideways.abs() > 0.0 {
        v.target_scroll = (v.target_scroll - f64::from(sideways) / v.pps).max(0.0);
        v.scroll = v.target_scroll;
    }
    if !mods.shift && d.y.abs() > 0.0 {
        if view.max_off > 0.0 {
            v.v_scroll = (v.v_scroll + d.y).clamp(0.0, view.max_off);
        } else {
            // rows that fit leave the wheel to move along time
            v.target_scroll = (v.target_scroll - f64::from(d.y) / v.pps).max(0.0);
            v.scroll = v.target_scroll;
        }
    }
}

/// "mm:ss" (or "h:mm:ss") of `secs`.
fn clock(secs: f64) -> String {
    let s = secs.max(0.0).floor() as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}

fn draw_ruler(app: &FilmcraftApp, p: &egui::Painter, view: &View, seq: &Sequence) {
    let t = app.tokens;
    p.rect_filled(view.ruler, 0.0, t.tl_bg);
    // the labelled step: the first that leaves room for a label
    let steps = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1800.0, 3600.0];
    let step = steps.into_iter().find(|s| s * view.pps >= 72.0).unwrap_or(3600.0);
    let fps = (seq.settings.frame_rate.num as f64 / seq.settings.frame_rate.den.max(1) as f64).max(1.0);
    let frames = view.pps / fps >= 14.0;
    let minor = if frames { 1.0 / fps } else { step / 5.0 };
    let first = (view.scroll / minor).floor() as i64;
    let last = ((view.scroll + f64::from(view.content.width()) / view.pps) / minor).ceil() as i64;
    let rp = p.with_clip_rect(view.ruler);
    for k in first..=last {
        let secs = k as f64 * minor;
        let x = view.x_of(Tick::from_seconds_f64(secs));
        let label = ruler_label(k, minor, step, frames);
        let h = if label.is_some() { 8.0 } else { 4.0 };
        rp.line_segment([pos2(x, view.ruler.max.y - h), pos2(x, view.ruler.max.y)], Stroke::new(1.0, t.text_faint));
        if let Some(at) = label {
            rp.text(pos2(x + 3.0, view.ruler.min.y + 9.0), Align2::LEFT_CENTER, clock(at), Tokens::ui(10.5), t.text_dim);
        } else if frames && view.pps / fps >= 40.0 {
            let f = ((secs - secs.floor()) * fps).round() as i64;
            rp.text(pos2(x + 2.0, view.ruler.min.y + 9.0), Align2::LEFT_CENTER, format!("{f}f"), Tokens::ui(9.0), t.text_faint);
        }
    }
}

/// The time the `k`th tick of the ruler is labelled with (ticks `minor` seconds apart, labels every
/// `step` seconds), or `None`. Frame ticks (`frames`) seldom fall on a whole second (23.976 fps
/// never does), so there the first frame of each labelled second carries its label.
fn ruler_label(k: i64, minor: f64, step: f64, frames: bool) -> Option<f64> {
    let secs = k as f64 * minor;
    if frames {
        let (now, before) = ((secs / step).floor(), ((k - 1) as f64 * minor / step).floor());
        return (now > before).then_some(now * step);
    }
    ((secs / step - (secs / step).round()).abs() < 1e-6).then_some(secs)
}

fn draw_playhead(app: &FilmcraftApp, p: &egui::Painter, view: &View) {
    let x = view.x_of(app.session.playhead());
    if x < view.content.min.x - 1.0 || x > view.content.max.x + 1.0 {
        return;
    }
    let top = view.ruler.min.y + 2.0;
    p.line_segment([pos2(x, top + 8.0), pos2(x, view.content.max.y)], Stroke::new(1.5, Color32::WHITE));
    p.rect_filled(Rect::from_center_size(pos2(x, top + 5.0), vec2(10.0, 12.0)), 3.0, Color32::WHITE);
}

/// What `it` is: a text, a shape, a sound, or a picture.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    /// An effect bar (an adjustment layer): changes what is under it.
    Effect,
    Text,
    Shape,
    Sound,
    Picture,
}

fn look(app: &FilmcraftApp, it: &TrackItem, lane: Lane) -> Look {
    if lane == Lane::Audio {
        return Look::Sound;
    }
    if app.session.project.item(it.item).is_some_and(|pi| matches!(pi.kind, ItemKind::AdjustmentLayer { .. })) {
        return Look::Effect;
    }
    if it.effects.iter().any(|e| e.effect == "graphic_text") {
        return Look::Text;
    }
    if it.effects.iter().any(|e| e.effect == "graphic_shape") || crate::panels::graphics::is_graphic_clip(app, it.id) {
        return Look::Shape;
    }
    Look::Picture
}

fn draw_rows(app: &mut FilmcraftApp, ctx: &egui::Context, painter: &egui::Painter, view: &View, seq: &Sequence) {
    let t = app.tokens;
    let p = painter.with_clip_rect(view.content.intersect(painter.clip_rect()));
    // the drop strips, faint, so there is somewhere to aim a new track at
    for z in [view.top_zone, view.bottom_zone] {
        p.rect_filled(z.shrink2(vec2(0.0, 3.0)), 4.0, t.panel_bg.gamma_multiply(0.4));
    }
    let selected: HashSet<ClipId> = app.session.state.selection.iter().copied().collect();
    let moving = moving_clip(ctx);
    for row in &view.rows {
        if row.lane == Lane::Captions {
            draw_captions(app, &p, view, seq, row);
            continue;
        }
        let track = if row.lane == Lane::Audio { seq.audio_tracks.get(row.index) } else { seq.video_tracks.get(row.index) };
        let Some(track) = track else { continue };
        p.rect_filled(row.rect, 4.0, if row.lane == Lane::Main { t.panel_bg } else { t.panel_bg.gamma_multiply(0.55) });
        for it in &track.items {
            if view.hidden.contains(&it.id) {
                continue;
            }
            let r = view.clip_rect(row, it);
            if r.max.x < view.content.min.x || r.min.x > view.content.max.x {
                continue;
            }
            let lk = look(app, it, row.lane);
            let sound = view.sound_of.get(&it.id).and_then(|s| seq.find_item(*s)).map(|(_, s)| s.clone());
            draw_clip(app, ctx, &p, r, it, lk, sound.as_ref(), selected.contains(&it.id), moving == Some(it.id));
            app.auto.add(&format!("timeline.simple.clip.{}", it.id.0), r.intersect(view.content), &it.name);
        }
        if row.lane == Lane::Main {
            for x in &track.transitions {
                let r = transition_rect(view, row, x.start, x.end());
                let sel = app.session.state.transition_selection.contains(&x.id);
                p.rect_filled(r, 4.0, if sel { t.accent } else { Color32::WHITE });
                icons::paint(&p, r.shrink(3.0), Icon::Slide, if sel { t.on_accent } else { Color32::BLACK });
                app.auto.add(&format!("timeline.simple.transition.{}", x.id.0), r, x.effect.def().map_or("Transition", |d| d.name));
            }
        }
    }
}

/// A caption track's captions: amber bars with their words.
fn draw_captions(app: &mut FilmcraftApp, p: &egui::Painter, view: &View, seq: &Sequence, row: &LaneRow) {
    let Some(track) = seq.caption_tracks.get(row.index) else { return };
    p.rect_filled(row.rect, 4.0, app.tokens.panel_bg.gamma_multiply(0.55));
    for c in &track.captions {
        let r =
            Rect::from_min_max(pos2(view.x_of(c.start), row.rect.min.y), pos2(view.x_of(c.start + c.duration).max(view.x_of(c.start) + 2.0), row.rect.max.y));
        if r.max.x < view.content.min.x || r.min.x > view.content.max.x {
            continue;
        }
        let cp = p.with_clip_rect(r.intersect(p.clip_rect()));
        cp.rect_filled(r, 4.0, if track.enabled { CAPTION_FILL } else { CAPTION_FILL.gamma_multiply(0.4) });
        cp.text(pos2(r.min.x + 5.0, r.center().y), Align2::LEFT_CENTER, c.text.replace('\n', " "), Tokens::ui(10.5), Color32::BLACK);
        cp.rect_stroke(r, 4.0, Stroke::new(1.0, Color32::from_black_alpha(120)), StrokeKind::Inside);
        app.auto.add(&format!("timeline.simple.caption.{}", c.id.0), r.intersect(view.content), &c.text);
    }
}

/// The badge of a transition spanning `start`..`end` on the main track.
fn transition_rect(view: &View, row: &LaneRow, start: Tick, end: Tick) -> Rect {
    let cx = (view.x_of(start) + view.x_of(end)) / 2.0;
    Rect::from_center_size(pos2(cx, row.rect.min.y + (row.rect.height() - SOUND_H) / 2.0), vec2(20.0, 20.0))
}

/// Paint a clip: pictures across it (or a coloured bar for texts, shapes and sound), its sound
/// inside it, its name and length, and when selected a white frame with trim handles.
#[allow(clippy::too_many_arguments)]
fn draw_clip(
    app: &mut FilmcraftApp,
    ctx: &egui::Context,
    p: &egui::Painter,
    r: Rect,
    it: &TrackItem,
    lk: Look,
    sound: Option<&TrackItem>,
    selected: bool,
    moving: bool,
) {
    let t = app.tokens;
    let fill = match lk {
        Look::Effect => EFFECT_FILL,
        Look::Text => TEXT_FILL,
        Look::Shape => SHAPE_FILL,
        Look::Sound => AUDIO_FILL,
        Look::Picture => VIDEO_FILL,
    };
    let cp = p.with_clip_rect(r.intersect(p.clip_rect()));
    cp.rect_filled(r, 4.0, fill);
    let pics = if sound.is_some() { Rect::from_min_max(r.min, pos2(r.max.x, r.max.y - SOUND_H)) } else { r };
    if lk == Look::Picture {
        filmstrip(app, ctx, &cp, pics, it);
    }
    if let Some(s) = sound {
        let band = Rect::from_min_max(pos2(r.min.x, pics.max.y), r.max);
        cp.rect_filled(band, 0.0, Color32::from_rgb(0x12, 0x3c, 0x5a));
        // the waveform spans the sound clip, which may start or end apart from the picture
        let x0 = r.min.x + ((s.start.seconds() - it.start.seconds()) / it.duration.seconds().max(1e-9)) as f32 * r.width();
        let x1 = r.min.x + ((s.end().seconds() - it.start.seconds()) / it.duration.seconds().max(1e-9)) as f32 * r.width();
        draw_waveform(app, &cp, Rect::from_min_max(pos2(x0, band.min.y), pos2(x1, band.max.y)), s, Color32::from_rgb(0x6f, 0xc3, 0xff));
    }
    if lk == Look::Sound {
        draw_waveform(app, &cp, r, it, Color32::from_rgb(0x7f, 0xc8, 0xff));
    }
    // the name and the length, on a dark pill at the top left
    if r.width() > 26.0 {
        let icon = match lk {
            Look::Effect => "✦  ",
            Look::Text => "T  ",
            Look::Shape => "◆  ",
            _ => "",
        };
        let label = format!("{icon}{}  {}", it.name, clock(it.duration.seconds().max(1.0)));
        let g = cp.layout_no_wrap(label, Tokens::ui(10.5), Color32::WHITE);
        let pill = Rect::from_min_size(r.min + vec2(4.0, 3.0), g.size() + vec2(8.0, 2.0));
        cp.rect_filled(pill, 3.0, Color32::from_black_alpha(140));
        cp.galley(pill.min + vec2(4.0, 1.0), g, Color32::WHITE);
    }
    if it.has_standard_effects() && r.width() > 60.0 {
        let b = Rect::from_min_size(pos2(r.max.x - 24.0, r.min.y + 3.0), vec2(20.0, 14.0));
        cp.rect_filled(b, 3.0, Color32::from_black_alpha(140));
        cp.text(b.center(), Align2::CENTER_CENTER, "fx", Tokens::ui(10.0), Color32::from_rgb(0xff, 0xd4, 0x5a));
    }
    if !it.enabled {
        cp.rect_filled(r, 4.0, Color32::from_black_alpha(150));
    }
    if moving {
        cp.rect_filled(r, 4.0, Color32::from_black_alpha(110));
    }
    if selected {
        // the clip's keyframes (any effect, its sound's too): a white diamond where each one is
        let mut xs: Vec<f32> = keyframe_times(it).chain(sound.into_iter().flat_map(keyframe_times)).map(|t| x_in(r, it, t)).collect();
        xs.sort_by(f32::total_cmp);
        xs.dedup_by(|a, b| (*a - *b).abs() < 1.0);
        // one at an end of the clip is drawn just inside it
        for x in xs.into_iter().filter(|x| *x >= r.min.x - 0.5 && *x <= r.max.x + 0.5) {
            let c = pos2(x.clamp(r.min.x + 7.0, (r.max.x - 7.0).max(r.min.x + 7.0)), pics.center().y);
            let d = |s: f32| vec![c + vec2(0.0, -s), c + vec2(s, 0.0), c + vec2(0.0, s), c + vec2(-s, 0.0)];
            cp.add(egui::Shape::convex_polygon(d(6.5), Color32::from_black_alpha(170), Stroke::NONE));
            cp.add(egui::Shape::convex_polygon(d(5.0), Color32::WHITE, Stroke::NONE));
        }
        p.rect_stroke(r, 4.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside);
        for head in [true, false] {
            let h = handle_rect(r, head);
            p.rect_filled(h, 3.0, Color32::WHITE);
            p.line_segment([pos2(h.center().x, h.center().y - 6.0), pos2(h.center().x, h.center().y + 6.0)], Stroke::new(1.5, t.tl_bg));
        }
    } else {
        cp.rect_stroke(r, 4.0, Stroke::new(1.0, Color32::from_black_alpha(160)), StrokeKind::Inside);
    }
}

/// The white grip on a selected clip's start (`head`) or end.
/// Sequence times of the keyframes of every effect of `it`, its graphic layers' included.
fn keyframe_times(it: &TrackItem) -> impl Iterator<Item = Tick> + '_ {
    it.effects.iter().flat_map(|e| e.params.values()).flat_map(|p| p.keyframes.iter()).map(move |k| {
        // keyframes are kept in media time
        let offset = if it.reverse { it.source_out() - k.time - Tick(1) } else { k.time - it.source_in };
        it.start + Tick((offset.0 as f64 / it.speed.abs().max(1e-6)).round() as i64)
    })
}

/// Where sequence time `t` falls across the clip `it` drawn over `r`.
fn x_in(r: Rect, it: &TrackItem, t: Tick) -> f32 {
    r.min.x + ((t.seconds() - it.start.seconds()) / it.duration.seconds().max(1e-9)) as f32 * r.width()
}

fn handle_rect(r: Rect, head: bool) -> Rect {
    let x = if head { r.min.x } else { r.max.x - 7.0 };
    Rect::from_min_size(pos2(x, r.min.y), vec2(7.0, r.height()))
}

/// Pictures across a video or picture clip, each at the moment of the clip it stands for.
fn filmstrip(app: &mut FilmcraftApp, ctx: &egui::Context, p: &egui::Painter, r: Rect, it: &TrackItem) {
    let aspect = app.session.project.item(it.item).and_then(|pi| match &pi.kind {
        ItemKind::Media(m) => m.info.video.as_ref().map(|v| v.width as f32 / v.height.max(1) as f32),
        ItemKind::Sequence(s) => Some(s.settings.width as f32 / s.settings.height.max(1) as f32),
        _ => None,
    });
    let Some(aspect) = aspect.filter(|a| a.is_finite() && *a > 0.0) else { return };
    let tw = (r.height() * aspect).max(8.0);
    let visible = p.clip_rect();
    let rate = app.session.active_sequence().map(|q| q.settings.frame_rate);
    let mut x = r.min.x;
    // tiles start at the clip's start, so they stay put as the view scrolls
    if x < visible.min.x - tw {
        x += ((visible.min.x - x) / tw).floor() * tw;
    }
    while x < r.max.x.min(visible.max.x) {
        let frac = ((x - r.min.x + tw / 2.0) / r.width().max(1.0)).clamp(0.0, 1.0);
        let at = it.start + Tick((it.duration.0 as f64 * f64::from(frac)) as i64);
        let mt = it.source_time_at(at);
        let mt = rate.map_or(mt, |r| r.snap(mt));
        if let Some((tex, _)) = app.thumbnail(ctx, it.item, mt, 160) {
            p.image(tex, Rect::from_min_size(pos2(x, r.min.y), vec2(tw, r.height())), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        x += tw;
    }
}

/// The clip being moved, which draws dimmed where it was.
fn moving_clip(ctx: &egui::Context) -> Option<ClipId> {
    match ctx.data(|d| d.get_temp::<Option<Drag>>(drag_id())).flatten() {
        Some(Drag::Move { clip, .. }) => Some(clip),
        _ => None,
    }
}

/// Track headers: lock, visibility (pictures) and sound, only.
fn headers(app: &mut FilmcraftApp, ui: &egui::Ui, painter: &egui::Painter, view: &View, seq: &Sequence, rect: Rect) {
    let t = app.tokens;
    let col = Rect::from_min_max(pos2(rect.min.x, view.content.min.y), pos2(view.content.min.x - 4.0, view.content.max.y));
    let p = painter.with_clip_rect(col.intersect(painter.clip_rect()));
    let mut actions: Vec<Value> = Vec::new();
    for row in &view.rows {
        if row.lane == Lane::Captions {
            p.text(pos2(col.min.x + 8.0, row.rect.center().y), Align2::LEFT_CENTER, "CC", Tokens::semibold(11.0), t.text_dim);
            continue;
        }
        let tr = if row.lane == Lane::Audio { seq.audio_tracks.get(row.index) } else { seq.video_tracks.get(row.index) };
        let Some(tr) = tr else { continue };
        let y = row.rect.center().y;
        let mut x = col.min.x + 6.0;
        // (key, icon, on, the change it makes)
        let mut buttons: Vec<(&str, Icon, bool, Value)> = vec![("lock", Icon::Lock, tr.locked, json!({"track": tr.id.0, "locked": !tr.locked}))];
        match row.lane {
            Lane::Audio => buttons.push(("sound", Icon::Audio, !tr.muted, json!({"track": tr.id.0, "muted": !tr.muted}))),
            _ => buttons.push(("eye", Icon::Eye, tr.enabled, json!({"track": tr.id.0, "enabled": !tr.enabled}))),
        }
        if row.lane == Lane::Main {
            // the main track's sound is the sound inside its clips: their audio tracks
            let sound_tracks: Vec<&filmcraft_project::Track> =
                seq.audio_tracks.iter().filter(|a| a.items.iter().any(|i| view.hidden.contains(&i.id))).collect();
            if !sound_tracks.is_empty() {
                let muted = sound_tracks.iter().all(|a| a.muted);
                let ids: Vec<u64> = sound_tracks.iter().map(|a| a.id.0).collect();
                buttons.push(("sound", Icon::Audio, !muted, json!({"tracks": ids, "muted": !muted})));
            }
        }
        for (key, icon, on, change) in buttons {
            let r = Rect::from_center_size(pos2(x + 10.0, y), vec2(22.0, 22.0));
            let resp = ui.interact(r.intersect(col), egui::Id::unique(("simple-tl-header", tr.id.0, key)), Sense::click());
            let name = match key {
                "lock" => tl!("Lock Track"),
                "eye" => tl!("Toggle Track Output"),
                _ => tl!("Mute Track"),
            };
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, name));
            app.auto.add_response(&format!("timeline.simple.header.{}.{key}", tr.id.0), &resp, name);
            if resp.hovered() {
                p.rect_filled(r, 4.0, t.hover);
            }
            let color = if (key == "lock") == on { t.accent } else { t.text_dim };
            icons::paint(&p, r.shrink(4.0), icon, if key == "lock" && !on { t.text_faint } else { color });
            if !on && key != "lock" {
                p.line_segment([r.left_bottom() + vec2(5.0, -5.0), r.right_top() + vec2(-5.0, 5.0)], Stroke::new(1.5, t.text_dim));
            }
            let _ = resp.clone().on_hover_text(name);
            if resp.clicked() {
                actions.push(change);
            }
            x += 24.0;
        }
    }
    for a in actions {
        let r = match a.get("tracks").and_then(Value::as_array) {
            Some(ids) => ids.iter().try_for_each(|id| app.session.execute("timeline.setTrack", json!({"track": id, "muted": a["muted"]})).map(|_| ())),
            None => app.session.execute("timeline.setTrack", a).map(|_| ()),
        };
        if let Err(e) = r {
            app.ui.status = e.to_string();
        }
    }
}

/// What is under `p`.
fn hit(app: &FilmcraftApp, view: &View, seq: &Sequence, p: Pos2) -> Hit {
    if view.ruler.contains(p) {
        return Hit::Ruler;
    }
    let Some(row) = view.row_at(p.y).filter(|r| r.rect.expand2(vec2(0.0, ROW_GAP / 2.0)).contains(p) && r.lane != Lane::Captions) else { return Hit::Empty };
    let track = if row.lane == Lane::Audio { seq.audio_tracks.get(row.index) } else { seq.video_tracks.get(row.index) };
    let Some(track) = track else { return Hit::Empty };
    let selected = &app.session.state.selection;
    // a selected clip's grips come first: they trim, even where a cut's buttons sit
    for it in track.items.iter().filter(|i| selected.contains(&i.id) && !view.hidden.contains(&i.id)) {
        let r = view.clip_rect(&row, it);
        if r.expand2(vec2(3.0, 0.0)).contains(p) {
            if p.x - r.min.x <= EDGE {
                return Hit::Clip { clip: it.id, edge: Some(true) };
            }
            if r.max.x - p.x <= EDGE {
                return Hit::Clip { clip: it.id, edge: Some(false) };
            }
        }
    }
    if row.lane == Lane::Main {
        if let Some(x) = track.transitions.iter().find(|x| transition_rect(view, &row, x.start, x.end()).expand(2.0).contains(p)) {
            return Hit::Transition(x.id);
        }
        if let Some(c) = cut_button_at(view, &row, track, p) {
            return Hit::AddTransition(c);
        }
    }
    // other clips: their ends trim at once (no click first), the rest selects and moves
    for it in track.items.iter().filter(|i| !view.hidden.contains(&i.id)) {
        let r = view.clip_rect(&row, it);
        if r.contains(p) {
            let near = EDGE.min(r.width() / 4.0);
            let edge = if p.x - r.min.x <= near {
                Some(true)
            } else if r.max.x - p.x <= near {
                Some(false)
            } else {
                None
            };
            return Hit::Clip { clip: it.id, edge };
        }
    }
    Hit::Empty
}

/// The add-transition button on a cut of the main track with no transition, under `p`: the clip
/// before the cut.
fn cut_button_at(view: &View, row: &LaneRow, track: &filmcraft_project::Track, p: Pos2) -> Option<ClipId> {
    cuts(track).into_iter().find(|(_, cut)| cut_button(view, row, *cut).contains(p)).map(|(c, _)| c)
}

/// The cuts between two clips of `track` that meet and have no transition: (the clip before it, where).
fn cuts(track: &filmcraft_project::Track) -> Vec<(ClipId, Tick)> {
    let mut items: Vec<&TrackItem> = track.items.iter().collect();
    items.sort_by_key(|i| i.start);
    items
        .windows(2)
        .filter(|w| w[0].end() == w[1].start)
        .filter(|w| !track.transitions.iter().any(|x| x.from == Some(w[0].id) || x.to == Some(w[1].id)))
        .map(|w| (w[0].id, w[0].end()))
        .collect()
}

fn cut_button(view: &View, row: &LaneRow, cut: Tick) -> Rect {
    Rect::from_center_size(pos2(view.x_of(cut), row.rect.min.y + (row.rect.height() - SOUND_H) / 2.0), vec2(18.0, 18.0))
}

/// The add-transition buttons: shown on the cut under the pointer.
fn draw_cut_buttons(app: &mut FilmcraftApp, p: &egui::Painter, view: &View, seq: &Sequence, hit: Option<Hit>) {
    let Some(row) = view.main() else { return };
    let Some(track) = seq.video_tracks.first() else { return };
    let hover = p.ctx().pointer_hover_pos();
    for (clip, cut) in cuts(track) {
        let r = cut_button(view, &row, cut);
        app.auto.add(&format!("timeline.simple.addTransition.{}", clip.0), r, "Add transition");
        let near = hover.is_some_and(|h| (h.x - r.center().x).abs() < 30.0 && row.rect.contains(h));
        if near || matches!(hit, Some(Hit::AddTransition(c)) if c == clip) {
            let on = matches!(hit, Some(Hit::AddTransition(c)) if c == clip);
            p.rect_filled(r, 4.0, if on { app.tokens.accent } else { Color32::WHITE });
            icons::paint(p, r.shrink(4.0), Icon::Plus, if on { app.tokens.on_accent } else { Color32::BLACK });
        }
    }
}

/// Run `command` with `params` on the main track's terms: the gaps it leaves close at once, in
/// the same undo step.
fn magnetic(app: &mut FilmcraftApp, command: &str, params: Value) {
    if let Err(e) = app.session.execute("timeline.magnetic", json!({"command": command, "params": params})) {
        app.ui.status = e.to_string();
    }
}

/// Delete the selection, closing the main track's gap (the Delete key and the toolbar's Delete).
pub(crate) fn delete_selection(app: &mut FilmcraftApp) {
    if !app.session.state.transition_selection.is_empty() && app.session.state.selection.is_empty() {
        if let Err(e) = app.session.execute("edit.clear", json!({})) {
            app.ui.status = e.to_string();
        }
        return;
    }
    magnetic(app, "edit.clear", json!({}));
}

fn interact(app: &mut FilmcraftApp, ui: &mut egui::Ui, view: &View, seq: &Sequence, resp: &egui::Response, hover_hit: Option<Hit>) {
    let ctx = ui.ctx().clone();
    let drag: Option<Drag> = ctx.data(|d| d.get_temp::<Option<Drag>>(drag_id())).flatten();
    let pos = resp.interact_pointer_pos().or(resp.hover_pos());
    // the pointer: a hand over clips, resize arrows over their ends
    match (drag, hover_hit) {
        (Some(Drag::Trim { .. }), _) | (None, Some(Hit::Clip { edge: Some(_), .. })) => ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal),
        (Some(Drag::Move { .. }), _) => ctx.set_cursor_icon(egui::CursorIcon::Grabbing),
        (None, Some(Hit::Clip { .. } | Hit::Transition(_) | Hit::AddTransition(_))) => ctx.set_cursor_icon(egui::CursorIcon::PointingHand),
        _ => {}
    }
    // the grip under the pointer shows before the press, on any clip
    if let (None, Some(Hit::Clip { clip, edge: Some(head) })) = (drag, hover_hit)
        && let Some((row, it)) = lane_of(view, seq, clip)
    {
        let h = handle_rect(view.clip_rect(&row, &it), head);
        ui.painter().with_clip_rect(view.content).rect_filled(h, 3.0, Color32::from_white_alpha(210));
    }
    let mods = ui.input(|i| i.modifiers);
    let press = resp.drag_started_by(egui::PointerButton::Primary) || resp.clicked_by(egui::PointerButton::Primary);
    // where the button went down: a drag is only reported once the pointer has moved a little
    if press
        && drag.is_none()
        && let Some(p) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos())
    {
        let what = hit(app, view, seq, p);
        let new = match what {
            Hit::Ruler => {
                set_playhead(app, view, p.x);
                Some(Drag::Scrub)
            }
            Hit::Empty => {
                let add = mods.shift || mods.command;
                if !add {
                    let _ = app.session.execute("timeline.select", json!({"clips": []}));
                }
                // a click places the playhead; a drag draws a box that selects
                if resp.drag_started_by(egui::PointerButton::Primary) {
                    Some(Drag::Marquee { from: p, add })
                } else {
                    set_playhead(app, view, p.x);
                    None
                }
            }
            Hit::Transition(id) => {
                let _ = app.session.execute("timeline.select", json!({"transitions": [id.0]}));
                None
            }
            Hit::AddTransition(clip) => {
                if let Err(e) = app.session.execute("effects.apply", json!({"effect": DEFAULT_TRANSITION, "clip": clip.0, "edge": "out"})) {
                    app.ui.status = e.to_string();
                }
                None
            }
            Hit::Clip { clip, edge } => {
                select_clip(app, seq, clip, mods.shift || mods.command);
                let start = seq.find_item(clip).map_or(Tick::ZERO, |(_, i)| i.start);
                match edge {
                    Some(head) => Some(Drag::Trim { clip, head, from_x: p.x }),
                    None => Some(Drag::Move { clip, grab: view.tick_at(p.x).seconds() - start.seconds(), group: group_of(app, view, clip).len() > 1 }),
                }
            }
        };
        // a click is a press and a release in one frame: only a drag keeps going
        let keep = if resp.clicked_by(egui::PointerButton::Primary) && !resp.drag_started() { None } else { new };
        ctx.data_mut(|d| d.insert_temp(drag_id(), keep));
    }
    let Some(drag) = ctx.data(|d| d.get_temp::<Option<Drag>>(drag_id())).flatten() else {
        context_menu(app, ui, view, seq, resp);
        return;
    };
    let released = ui.input(|i| i.pointer.primary_released()) || !ui.input(|i| i.pointer.primary_down());
    let Some(p) = pos else {
        ctx.data_mut(|d| d.insert_temp::<Option<Drag>>(drag_id(), None));
        return;
    };
    match drag {
        Drag::Scrub => set_playhead(app, view, p.x),
        Drag::Marquee { from, add } => {
            let r = Rect::from_two_pos(from, p);
            let painter = ui.painter().with_clip_rect(view.content);
            painter.rect_filled(r, 2.0, app.tokens.accent.gamma_multiply(0.18));
            painter.rect_stroke(r, 2.0, Stroke::new(1.5, app.tokens.accent), StrokeKind::Inside);
            if released {
                select_in_box(app, view, seq, r, add);
            }
        }
        Drag::Move { clip, grab, group: true } => {
            let plan = group_plan(app, view, seq, clip, grab, p);
            paint_group(app, ui, view, seq, &plan);
            if released {
                finish_group(app, &plan);
            }
        }
        Drag::Move { clip, grab, group: false } => {
            let target = move_target(app, view, seq, clip, grab, p);
            paint_move(app, ui, view, seq, clip, grab, p, target);
            if released && let Some(target) = target {
                finish_move(app, view, seq, clip, target);
            }
        }
        Drag::Trim { clip, head, from_x } => {
            let delta = trim_delta(seq, view, p.x - from_x);
            paint_trim(app, ui, view, seq, clip, head, delta);
            if released && delta.0 != 0 {
                finish_trim(app, view, seq, clip, head, delta);
            }
        }
    }
    if released {
        ctx.data_mut(|d| d.insert_temp::<Option<Drag>>(drag_id(), None));
    }
    ctx.request_repaint();
}

fn set_playhead(app: &mut FilmcraftApp, view: &View, x: f32) {
    let t = view.tick_at(x.clamp(view.content.min.x, view.content.max.x));
    let _ = app.session.execute("playhead.set", json!({"time": t.0}));
}

/// Select the clips (with their linked sound) that the box `r` touches; `add` keeps the clips
/// selected before.
fn select_in_box(app: &mut FilmcraftApp, view: &View, seq: &Sequence, r: Rect, add: bool) {
    let mut clips = Vec::new();
    for row in view.rows.iter().filter(|row| row.lane != Lane::Captions && row.rect.intersects(r)) {
        let track = if row.lane == Lane::Audio { seq.audio_tracks.get(row.index) } else { seq.video_tracks.get(row.index) };
        for it in track.into_iter().flat_map(|t| t.items.iter()).filter(|it| !view.hidden.contains(&it.id)) {
            if view.clip_rect(row, it).intersects(r) {
                clips.push(it.id.0);
            }
        }
    }
    if clips.is_empty() {
        return;
    }
    if let Err(e) = app.session.execute("timeline.select", json!({"clips": clips, "add": add, "linked": true})) {
        app.ui.status = e.to_string();
    }
}

/// The clips a drag of `clip` moves: the selection when `clip` is in it with others (a sound drawn
/// inside its picture counts as the picture), else `clip` alone.
fn group_of(app: &FilmcraftApp, view: &View, clip: ClipId) -> Vec<ClipId> {
    let sel: Vec<ClipId> = app.session.state.selection.iter().copied().filter(|c| !view.hidden.contains(c)).collect();
    if sel.len() >= 2 && sel.contains(&clip) { sel } else { vec![clip] }
}

/// The main track's clips, in their order (`order`: id and length), after the clips of `block`
/// move together, in their order, to before the `index`th of the others: every clip's start,
/// back to back from zero.
fn block_layout(order: &[(ClipId, Tick)], block: &HashSet<ClipId>, index: usize) -> Vec<(ClipId, Tick)> {
    let others: Vec<&(ClipId, Tick)> = order.iter().filter(|(c, _)| !block.contains(c)).collect();
    let moved = order.iter().filter(|(c, _)| block.contains(c));
    let index = index.min(others.len());
    let mut t = Tick::ZERO;
    let mut out = Vec::with_capacity(order.len());
    for (c, d) in others[..index].iter().copied().chain(moved).chain(others[index..].iter().copied()) {
        out.push((*c, t));
        t += *d;
    }
    out
}

/// What a group drag would do: each moving clip's track (`None`: a new one) and start, and the
/// main track's insertion line when its clips move as a block.
struct GroupPlan {
    moves: Vec<(ClipId, Option<TrackId>, Tick)>,
    line: Option<f32>,
}

/// The group drag of the selection holding `clip`, with the pointer at `p`: the selected main-track
/// clips go as a block to where the pointer is among the others (when `clip` is one of them), and
/// the other selected clips move by the same time as `clip`, each on its own track, or to a new
/// one where it would land on a clip that stays.
fn group_plan(app: &FilmcraftApp, view: &View, seq: &Sequence, clip: ClipId, grab: f64, p: Pos2) -> GroupPlan {
    let mut plan = GroupPlan { moves: Vec::new(), line: None };
    let (Some(main), Some((tid, it))) = (seq.video_tracks.first(), seq.find_item(clip)) else { return plan };
    let members: HashSet<ClipId> = group_of(app, view, clip).into_iter().collect();
    let mut order: Vec<&TrackItem> = main.items.iter().collect();
    order.sort_by_key(|i| i.start);
    // how far `clip` moves; the clips off the main track move as far
    let delta = if tid == main.id {
        let at = view.tick_at(p.x);
        let others: Vec<&&TrackItem> = order.iter().filter(|i| !members.contains(&i.id)).collect();
        let index = others.iter().filter(|o| o.start + Tick(o.duration.0 / 2) < at).count();
        plan.line = Some(others.get(index).map_or_else(|| others.last().map_or(view.x_of(Tick::ZERO), |l| view.x_of(l.end())), |o| view.x_of(o.start)));
        let lengths: Vec<(ClipId, Tick)> = order.iter().map(|i| (i.id, i.duration)).collect();
        let layout = block_layout(&lengths, &members, index);
        for (c, t) in &layout {
            if order.iter().any(|i| i.id == *c && i.start != *t) {
                plan.moves.push((*c, Some(main.id), *t));
            }
        }
        layout.iter().find(|(c, _)| *c == clip).map_or(0, |(_, t)| t.0 - it.start.0)
    } else {
        let start = snap_start(app, view, seq, clip, Tick::from_seconds_f64((view.tick_at(p.x).seconds() - grab).max(0.0)), it.duration);
        start.0 - it.start.0
    };
    let off: Vec<(TrackId, &TrackItem)> =
        seq.all_tracks().filter(|t| t.id != main.id).flat_map(|t| t.items.iter().map(move |i| (t.id, i))).filter(|(_, i)| members.contains(&i.id)).collect();
    // never before the start: the earliest keeps to zero and the rest keep their distances
    let earliest = off.iter().map(|(_, i)| i.start.0).min().unwrap_or(0);
    let delta = delta.max(-earliest);
    if delta == 0 && plan.moves.is_empty() {
        return plan;
    }
    // clips that move: the members and the sound linked to them
    let links: HashSet<u64> = seq.all_tracks().flat_map(|t| t.items.iter()).filter(|i| members.contains(&i.id)).filter_map(|i| i.link).collect();
    let moving = |i: &TrackItem| members.contains(&i.id) || i.link.is_some_and(|l| links.contains(&l));
    for (track, i) in off {
        let start = Tick(i.start.0 + delta);
        let range = filmcraft_time::TimeRange::new(start, i.duration);
        let blocked = seq.track(track).is_some_and(|t| t.items.iter().any(|o| !moving(o) && o.range().overlaps(&range)));
        plan.moves.push((i.id, if blocked { None } else { Some(track) }, start));
    }
    plan
}

fn paint_group(app: &FilmcraftApp, ui: &egui::Ui, view: &View, seq: &Sequence, plan: &GroupPlan) {
    let painter = ui.painter().with_clip_rect(view.content.expand2(vec2(0.0, 4.0)));
    let accent = app.tokens.accent;
    for (clip, track, start) in &plan.moves {
        let Some((row, it)) = lane_of(view, seq, *clip) else { continue };
        let r = match track.and_then(|t| view.rows.iter().find(|r| r.track == t)) {
            Some(dest) => dest.rect,
            // a new track: above the overlays, or below the sound for a sound
            None if row.lane == Lane::Audio => view.bottom_zone,
            None => view.top_zone,
        };
        let w = (it.duration.seconds() * view.pps) as f32;
        let ghost = Rect::from_min_size(pos2(view.x_of(*start), r.min.y + 2.0), vec2(w.max(4.0), r.height() - 4.0));
        painter.rect_filled(ghost, 4.0, Color32::from_white_alpha(40));
        painter.rect_stroke(ghost, 4.0, Stroke::new(2.0, accent), StrokeKind::Inside);
    }
    if let (Some(x), Some(m)) = (plan.line, view.main()) {
        painter.line_segment([pos2(x, m.rect.min.y - 2.0), pos2(x, m.rect.max.y + 2.0)], Stroke::new(3.0, accent));
    }
}

/// Run a group drag's moves as one undo step; the main track closes its gaps after.
fn finish_group(app: &mut FilmcraftApp, plan: &GroupPlan) {
    if plan.moves.is_empty() {
        return;
    }
    let moves: Vec<Value> =
        plan.moves.iter().map(|(c, t, s)| json!({"clip": c.0, "track": t.map_or_else(|| json!("new"), |t| json!(t.0)), "time": s.0})).collect();
    if let Err(e) =
        app.session.execute("timeline.magnetic", json!({"command": "timeline.move", "params": {"moves": moves, "linked": true, "soundAside": true}}))
    {
        app.ui.status = e.to_string();
    } else if plan.moves.iter().any(|(_, t, _)| t.is_none()) {
        app.ui.timeline.v_scroll = f32::MAX;
    }
}

/// Select `clip` (with its linked sound); `add` toggles it in the selection. A text or shape
/// selects its first layer too, so its box shows on the Program monitor.
fn select_clip(app: &mut FilmcraftApp, seq: &Sequence, clip: ClipId, add: bool) {
    if !add && app.session.state.selection.contains(&clip) {
        return;
    }
    let _ = app.session.execute("timeline.select", json!({"clips": [clip.0], "toggle": add, "linked": true}));
    let graphic = seq.find_item(clip).is_some_and(|(_, it)| it.effects.iter().any(|e| e.effect == "graphic_text" || e.effect == "graphic_shape"));
    if graphic && !add {
        let _ = app.session.execute("graphics.selectLayer", json!({"clip": clip.0, "layers": [0]}));
    }
}

/// A trim of `dx` points, in whole frames.
fn trim_delta(seq: &Sequence, view: &View, dx: f32) -> Tick {
    let rate = seq.settings.frame_rate;
    let secs = f64::from(dx) / view.pps;
    let fps = rate.num as f64 / rate.den.max(1) as f64;
    let frames = (secs * fps).round() as i64;
    rate.tick_of(frames)
}

fn lane_of(view: &View, seq: &Sequence, clip: ClipId) -> Option<(LaneRow, TrackItem)> {
    let (tid, it) = seq.find_item(clip)?;
    let row = view.rows.iter().find(|r| r.track == tid).copied()?;
    Some((row, it.clone()))
}

fn paint_trim(app: &FilmcraftApp, ui: &egui::Ui, view: &View, seq: &Sequence, clip: ClipId, head: bool, delta: Tick) {
    let Some((row, it)) = lane_of(view, seq, clip) else { return };
    let frame = seq.settings.frame_rate.frame_duration();
    let (mut s, mut e) = (it.start, it.end());
    if head {
        s = (s + delta).min(e - frame).max(Tick::ZERO);
    } else {
        e = (e + delta).max(s + frame);
    }
    let r = Rect::from_min_max(pos2(view.x_of(s), row.rect.min.y), pos2(view.x_of(e), row.rect.max.y));
    let p = ui.painter().with_clip_rect(view.content);
    p.rect_stroke(r, 4.0, Stroke::new(2.0, app.tokens.accent), StrokeKind::Inside);
    p.text(pos2(r.center().x, row.rect.min.y - 8.0), Align2::CENTER_BOTTOM, clock((e - s).seconds().max(1.0)), Tokens::ui(11.0), Color32::WHITE);
}

fn finish_trim(app: &mut FilmcraftApp, view: &View, seq: &Sequence, clip: ClipId, head: bool, delta: Tick) {
    let Some((row, _)) = lane_of(view, seq, clip) else { return };
    let params = json!({"clip": clip.0, "edge": if head { "in" } else { "out" }, "mode": "regular", "delta": delta.0, "linked": true});
    if row.lane == Lane::Main {
        magnetic(app, "timeline.trim", params);
    } else if let Err(e) = app.session.execute("timeline.trim", params) {
        app.ui.status = e.to_string();
    }
}

/// Where the clip being moved would land with the pointer at `p`.
fn move_target(app: &FilmcraftApp, view: &View, seq: &Sequence, clip: ClipId, grab: f64, p: Pos2) -> Option<Target> {
    let (tid, it) = seq.find_item(clip)?;
    let audio = seq.audio_tracks.iter().any(|t| t.id == tid);
    let start = snap_start(app, view, seq, clip, Tick::from_seconds_f64((view.tick_at(p.x).seconds() - grab).max(0.0)), it.duration);
    if !audio && view.top_zone.contains(p) {
        return Some(Target::New { audio: false, time: start });
    }
    if audio && view.bottom_zone.contains(p) {
        return Some(Target::New { audio: true, time: start });
    }
    let row = view.row_at(p.y)?;
    match (row.lane, audio) {
        (Lane::Main, false) => {
            let main = seq.video_tracks.first()?;
            let others: Vec<&TrackItem> = {
                let mut v: Vec<&TrackItem> = main.items.iter().filter(|i| i.id != clip).collect();
                v.sort_by_key(|i| i.start);
                v
            };
            let at = view.tick_at(p.x);
            let index = others.iter().filter(|o| o.start + Tick(o.duration.0 / 2) < at).count();
            let x = others.get(index).map_or_else(|| others.last().map_or(view.x_of(Tick::ZERO), |l| view.x_of(l.end())), |o| view.x_of(o.start));
            Some(Target::Main { index, x })
        }
        (Lane::Overlay, false) | (Lane::Audio, true) => {
            let track = if audio { seq.audio_tracks.get(row.index) } else { seq.video_tracks.get(row.index) }?;
            let range = filmcraft_time::TimeRange::new(start, it.duration);
            let free = !track.items.iter().any(|o| o.id != clip && !view.hidden.contains(&o.id) && o.range().overlaps(&range))
                && !track.items.iter().any(|o| view.hidden.contains(&o.id) && o.range().overlaps(&range));
            Some(if free { Target::Track { track: track.id, time: start } } else { Target::New { audio, time: start } })
        }
        _ => None,
    }
}

/// `start` snapped to the playhead and to the other clips' ends when within [`SNAP`] points.
fn snap_start(app: &FilmcraftApp, view: &View, seq: &Sequence, clip: ClipId, start: Tick, dur: Tick) -> Tick {
    // the toolbar's Snap switch
    if !app.session.state.snapping {
        return seq.settings.frame_rate.snap(start);
    }
    let mut points = vec![app.session.playhead(), Tick::ZERO];
    for tr in seq.all_tracks() {
        for i in tr.items.iter().filter(|i| i.id != clip) {
            points.extend([i.start, i.end()]);
        }
    }
    // the clip's start or its end on a point: the start that puts it there, and how far it moves
    let best = points
        .iter()
        .flat_map(|q| [*q, *q - dur])
        .filter(|s| *s >= Tick::ZERO)
        .map(|s| ((view.x_of(s) - view.x_of(start)).abs(), s))
        .filter(|(d, _)| *d <= SNAP)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    seq.settings.frame_rate.snap(best.map_or(start, |b| b.1))
}

#[allow(clippy::too_many_arguments)]
fn paint_move(app: &mut FilmcraftApp, ui: &egui::Ui, view: &View, seq: &Sequence, clip: ClipId, grab: f64, p: Pos2, target: Option<Target>) {
    let Some((row, it)) = lane_of(view, seq, clip) else { return };
    let painter = ui.painter().with_clip_rect(view.content.expand2(vec2(0.0, 4.0)));
    let accent = app.tokens.accent;
    // the clip follows the pointer
    let w = (it.duration.seconds() * view.pps) as f32;
    let x0 = p.x - (grab * view.pps) as f32;
    let ghost = Rect::from_min_size(pos2(x0, p.y - row.rect.height() / 2.0), vec2(w.max(4.0), row.rect.height()));
    painter.rect_filled(ghost, 4.0, Color32::from_white_alpha(40));
    painter.rect_stroke(ghost, 4.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside);
    match target {
        Some(Target::Main { x, .. }) => {
            if let Some(m) = view.main() {
                painter.line_segment([pos2(x, m.rect.min.y - 2.0), pos2(x, m.rect.max.y + 2.0)], Stroke::new(3.0, accent));
            }
        }
        Some(Target::Track { track, time }) => {
            if let Some(r) = view.rows.iter().find(|r| r.track == track) {
                let rr = Rect::from_min_size(pos2(view.x_of(time), r.rect.min.y), vec2(w, r.rect.height()));
                painter.rect_stroke(rr, 4.0, Stroke::new(2.0, accent), StrokeKind::Inside);
            }
        }
        Some(Target::New { audio, time }) => {
            let z = if audio { view.bottom_zone } else { view.top_zone };
            let rr = Rect::from_min_size(pos2(view.x_of(time), z.min.y + 2.0), vec2(w, z.height() - 4.0));
            painter.rect_filled(rr, 4.0, accent.gamma_multiply(0.5));
        }
        None => {}
    }
    let _ = seq;
}

fn finish_move(app: &mut FilmcraftApp, view: &View, seq: &Sequence, clip: ClipId, target: Target) {
    let Some((row, it)) = lane_of(view, seq, clip) else { return };
    let Some(main) = seq.video_tracks.first() else { return };
    let r = match target {
        Target::Main { index, .. } if row.lane == Lane::Main => {
            // a reorder along the main track (nothing to do when it lands where it was)
            let mut order: Vec<&TrackItem> = main.items.iter().collect();
            order.sort_by_key(|i| i.start);
            let now = order.iter().position(|i| i.id == clip);
            if now == Some(index) {
                return;
            }
            app.session.execute("timeline.magnetic", json!({"reorder": {"clip": clip.0, "index": index}, "soundAside": true}))
        }
        Target::Main { index, .. } => {
            // onto the main track from an overlay: to its end, then into place
            let end = main.items.iter().map(|i| i.end()).max().unwrap_or(Tick::ZERO);
            app.session.execute(
                "timeline.magnetic",
                json!({"command": "timeline.move", "params": {"moves": [{"clip": clip.0, "track": main.id.0, "time": end.0}], "linked": true, "soundAside": true}, "reorder": {"clip": clip.0, "index": index}, "soundAside": true}),
            )
        }
        Target::Track { track, time } => {
            if track == main.id || (seq.find_item(clip).is_some_and(|(t, _)| t == track) && time == it.start) {
                return;
            }
            app.session.execute(
                "timeline.magnetic",
                json!({"command": "timeline.move", "params": {"moves": [{"clip": clip.0, "track": track.0, "time": time.0}], "linked": true, "soundAside": true}}),
            )
        }
        Target::New { time, .. } => app.session.execute(
            "timeline.magnetic",
            json!({"command": "timeline.move", "params": {"moves": [{"clip": clip.0, "track": "new", "time": time.0}], "linked": true, "soundAside": true}}),
        ),
    };
    match r {
        Ok(_) => {
            if matches!(target, Target::New { audio: false, .. }) {
                // the new track is the top one: bring it into view
                app.ui.timeline.v_scroll = f32::MAX;
            }
        }
        Err(e) => app.ui.status = e.to_string(),
    }
}

/// Things dragged in from the library and the media: pictures, videos and sounds, effects,
/// transitions, texts and shapes.
fn drops(app: &mut FilmcraftApp, ui: &egui::Ui, view: &View, seq: &Sequence) {
    let ctx = ui.ctx().clone();
    let Some(p) = ctx.pointer_hover_pos().filter(|p| view.content.contains(*p) || view.top_zone.contains(*p) || view.bottom_zone.contains(*p)) else { return };
    if !ui.rect_contains_pointer(view.content.union(view.ruler)) {
        return;
    }
    let released = ctx.input(|i| i.pointer.any_released());
    let painter = ui.painter().with_clip_rect(view.content);
    let accent = app.tokens.accent;
    if let Some(item) = crate::panels::dragged_project_item(ui) {
        let items = crate::panels::dragged_selection(app, item);
        let audio_only = items.iter().all(|i| is_audio_only(app, *i));
        let target = media_target(app, view, seq, &items, audio_only, p);
        if let Some(target) = target {
            paint_media_target(view, &painter, accent, target);
            if released {
                place_media(app, view, seq, &items, target);
                crate::panels::clear_drag(ui);
            }
        }
        return;
    }
    if let Some(effect) = crate::panels::dragged_effect(ui) {
        let Hit::Clip { clip, .. } = hit(app, view, seq, p) else {
            effect_bar_drop(app, ui, view, seq, &effect, p, released);
            return;
        };
        let Some((row, it)) = lane_of(view, seq, clip) else { return };
        let r = view.clip_rect(&row, &it);
        painter.rect_stroke(r, 4.0, Stroke::new(2.0, accent), StrokeKind::Inside);
        if released {
            let transition = filmcraft_project::find_effect(&effect)
                .is_some_and(|d| matches!(d.kind, filmcraft_project::EffectKind::VideoTransition | filmcraft_project::EffectKind::AudioTransition));
            let params = if transition {
                let edge = if p.x - r.min.x < r.max.x - p.x { "in" } else { "out" };
                json!({"effect": effect, "clip": clip.0, "edge": edge})
            } else {
                crate::simple_fx::apply_params(app, &effect, Some(json!([clip.0])))
            };
            if let Err(e) = app.session.execute("effects.apply", params) {
                app.ui.status = e.to_string();
            }
            crate::panels::clear_drag(ui);
        }
        return;
    }
    if let Some(what) = crate::simple_lib::dragged(ui) {
        let row = view.row_at(p.y).filter(|r| r.lane != Lane::Audio);
        let time = seq.settings.frame_rate.snap(view.tick_at(p.x));
        if let Some(r) = row {
            painter.rect_stroke(Rect::from_min_size(pos2(p.x, r.rect.min.y), vec2(60.0, r.rect.height())), 4.0, Stroke::new(2.0, accent), StrokeKind::Inside);
        }
        if released {
            // texts and shapes never go on the main track: they ride over the pictures
            let track = row.filter(|r| r.lane == Lane::Overlay).map(|r| r.index);
            crate::simple_lib::timeline_drop(app, &what, time, track);
            crate::panels::clear_drag(ui);
        }
    }
}

/// A video effect dropped where there is no clip: a new effect bar there, over the clips.
fn effect_bar_drop(app: &mut FilmcraftApp, ui: &egui::Ui, view: &View, seq: &Sequence, effect: &str, p: Pos2, released: bool) {
    if !filmcraft_project::find_effect(effect).is_some_and(|d| d.kind == filmcraft_project::EffectKind::Video) {
        return;
    }
    if view.row_at(p.y).is_some_and(|r| matches!(r.lane, Lane::Audio | Lane::Captions)) || view.bottom_zone.contains(p) {
        return;
    }
    let time = seq.settings.frame_rate.snap(view.tick_at(p.x));
    let w = (3.0 * view.pps) as f32;
    let row = view.row_at(p.y).filter(|r| r.lane == Lane::Overlay);
    let band = row.map_or(view.top_zone, |r| r.rect);
    ui.painter().with_clip_rect(view.content).rect_filled(
        Rect::from_min_size(pos2(view.x_of(time), band.min.y + 2.0), vec2(w, band.height() - 4.0)),
        4.0,
        EFFECT_FILL.gamma_multiply(0.6),
    );
    if released {
        let free = row.and_then(|r| seq.video_tracks.get(r.index)).filter(|t| {
            let range = filmcraft_time::TimeRange::new(time, Tick::from_seconds_f64(3.0));
            !t.items.iter().any(|i| i.range().overlaps(&range))
        });
        add_effect_bar(app, effect, time, free.map(|t| t.id));
        crate::panels::clear_drag(ui);
    }
}

/// Add an effect bar for `effect` at `time` (on `track`, or the first free track above the clips),
/// with the starting values the Simple workspace gives effects.
pub(crate) fn add_effect_bar(app: &mut FilmcraftApp, effect: &str, time: Tick, track: Option<TrackId>) {
    let mut params = json!({"effect": effect, "time": time.0});
    if let Some(t) = track {
        params["track"] = json!(t.0);
    }
    if let Some(v) = crate::simple_fx::apply_params(app, effect, None).get("values") {
        params["values"] = v.clone();
    }
    match app.session.execute("timeline.addEffectBar", params) {
        Ok(_) => app.ui.timeline.v_scroll = f32::MAX,
        Err(e) => app.ui.status = e.to_string(),
    }
}

fn is_audio_only(app: &FilmcraftApp, item: filmcraft_project::ItemId) -> bool {
    app.session.project.item(item).is_some_and(|pi| match &pi.kind {
        ItemKind::Media(m) => m.info.video.is_none() && !m.info.audio_streams.is_empty(),
        _ => false,
    })
}

fn media_target(app: &FilmcraftApp, view: &View, seq: &Sequence, items: &[filmcraft_project::ItemId], audio: bool, p: Pos2) -> Option<Target> {
    let time = seq.settings.frame_rate.snap(view.tick_at(p.x));
    let dur: Tick = items.iter().filter_map(|i| app.session.project.item(*i)).map(|pi| pi.duration()).fold(Tick::ZERO, |a, b| a + b);
    let range = filmcraft_time::TimeRange::new(time, dur.max(Tick(1)));
    if audio {
        // sound goes on an audio track that holds no picture's sound and is free there
        let free =
            seq.audio_tracks.iter().find(|t| !t.items.iter().any(|i| view.hidden.contains(&i.id)) && !t.items.iter().any(|i| i.range().overlaps(&range)));
        return Some(free.map_or(Target::New { audio: true, time }, |t| Target::Track { track: t.id, time }));
    }
    if view.top_zone.contains(p) {
        return Some(Target::New { audio: false, time });
    }
    match view.row_at(p.y) {
        Some(r) if r.lane == Lane::Overlay => {
            let free = seq.video_tracks.get(r.index).is_some_and(|t| !t.items.iter().any(|i| i.range().overlaps(&range)));
            Some(if free { Target::Track { track: r.track, time } } else { Target::New { audio: false, time } })
        }
        Some(r) if matches!(r.lane, Lane::Audio | Lane::Captions) => None,
        _ => {
            let main = seq.video_tracks.first()?;
            let mut others: Vec<&TrackItem> = main.items.iter().collect();
            others.sort_by_key(|i| i.start);
            let index = others.iter().filter(|o| o.start + Tick(o.duration.0 / 2) < time).count();
            let x = others.get(index).map_or_else(|| others.last().map_or(view.x_of(Tick::ZERO), |l| view.x_of(l.end())), |o| view.x_of(o.start));
            Some(Target::Main { index, x })
        }
    }
}

fn paint_media_target(view: &View, painter: &egui::Painter, accent: Color32, target: Target) {
    match target {
        Target::Main { x, .. } => {
            if let Some(m) = view.main() {
                painter.line_segment([pos2(x, m.rect.min.y - 2.0), pos2(x, m.rect.max.y + 2.0)], Stroke::new(3.0, accent));
            }
        }
        Target::Track { track, time } => {
            if let Some(r) = view.rows.iter().find(|r| r.track == track) {
                painter.rect_stroke(
                    Rect::from_min_size(pos2(view.x_of(time), r.rect.min.y), vec2(80.0, r.rect.height())),
                    4.0,
                    Stroke::new(2.0, accent),
                    StrokeKind::Inside,
                );
            }
        }
        Target::New { audio, time } => {
            let z = if audio { view.bottom_zone } else { view.top_zone };
            painter.rect_filled(Rect::from_min_size(pos2(view.x_of(time), z.min.y + 2.0), vec2(80.0, z.height() - 4.0)), 4.0, accent.gamma_multiply(0.5));
        }
    }
}

/// Place media from the library: onto the main track at `index` (its sound inside it), onto an
/// overlay or a new track at a time, or a sound onto an audio track.
fn place_media(app: &mut FilmcraftApp, view: &View, seq: &Sequence, items: &[filmcraft_project::ItemId], target: Target) {
    let mut result: Result<(), String> = Ok(());
    match target {
        Target::Main { index, .. } => {
            // pictures and videos go on the main track one after another; sound alone (a
            // voice-over, music) never joins that row: it goes under them, from the start
            let (sounds, visuals): (Vec<_>, Vec<_>) = items.iter().copied().partition(|i| is_audio_only(app, *i));
            if !sounds.is_empty() {
                result = place_sounds_from_start(app, view, &sounds);
            }
            for (k, item) in visuals.iter().enumerate() {
                let Some(main) = app.session.active_sequence().and_then(|q| q.video_tracks.first().cloned()) else { break };
                let end = main.items.iter().map(|i| i.end()).max().unwrap_or(Tick::ZERO);
                let dur = app.session.project.item(*item).map_or(Tick(1), |pi| pi.duration());
                let mut params = json!({"item": item.0, "track": main.id.0, "time": end.0});
                // its sound goes on an audio track free there, so it never lands on music
                if let Some(q) = app.session.active_sequence() {
                    let range = filmcraft_time::TimeRange::new(end, dur.max(Tick(1)));
                    params["audioTrack"] = q
                        .audio_tracks
                        .iter()
                        .find(|t| !t.locked && !t.items.iter().any(|i| i.range().overlaps(&range)))
                        .map_or(json!("new"), |t| json!(t.id.0));
                }
                let r = app
                    .session
                    .execute("timeline.magnetic", json!({"command": "timeline.place", "params": params, "reorder": {"index": index + k}, "soundAside": true}));
                if let Err(e) = r {
                    result = Err(e.to_string());
                    break;
                }
            }
        }
        Target::Track { track, time } => {
            let audio = seq.audio_tracks.iter().any(|t| t.id == track);
            let params = if audio {
                json!({"items": ids(items), "audioTrack": track.0, "time": time.0, "video": false})
            } else {
                json!({"items": ids(items), "track": track.0, "time": time.0})
            };
            result = app.session.execute("timeline.place", params).map(|_| ()).map_err(|e| e.to_string());
        }
        Target::New { audio, time } => {
            let params = if audio {
                json!({"items": ids(items), "audioTrack": "new", "time": time.0, "video": false})
            } else {
                json!({"items": ids(items), "track": "new", "time": time.0})
            };
            result = app.session.execute("timeline.place", params).map(|_| ()).map_err(|e| e.to_string());
            if !audio {
                app.ui.timeline.v_scroll = f32::MAX;
            }
        }
    }
    let _ = view;
    if let Err(e) = result {
        app.ui.status = e;
    }
}

/// Sound files dropped together with pictures: one after another from the start of the sequence,
/// on an audio track that holds no picture's sound and is free for all of them (a new one when none
/// is), so they run beside the pictures instead of between them.
fn place_sounds_from_start(app: &mut FilmcraftApp, view: &View, sounds: &[filmcraft_project::ItemId]) -> Result<(), String> {
    let total: Tick = sounds.iter().filter_map(|i| app.session.project.item(*i)).map(|pi| pi.duration()).fold(Tick::ZERO, |a, b| a + b);
    let range = filmcraft_time::TimeRange::new(Tick::ZERO, total.max(Tick(1)));
    let track = app.session.active_sequence().and_then(|q| {
        q.audio_tracks
            .iter()
            .find(|t| !t.locked && !t.items.iter().any(|i| view.hidden.contains(&i.id)) && !t.items.iter().any(|i| i.range().overlaps(&range)))
            .map(|t| json!(t.id.0))
    });
    let params = json!({"items": ids(sounds), "audioTrack": track.unwrap_or_else(|| json!("new")), "time": 0, "video": false});
    app.session.execute("timeline.place", params).map(|_| ()).map_err(|e| e.to_string())
}

fn ids(items: &[filmcraft_project::ItemId]) -> Value {
    json!(items.iter().map(|i| i.0).collect::<Vec<_>>())
}

/// The right-click menu of a clip: the everyday actions, and Extract audio for a video whose
/// sound is inside it.
fn context_menu(app: &mut FilmcraftApp, ui: &egui::Ui, view: &View, seq: &Sequence, resp: &egui::Response) {
    if resp.secondary_clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        let target = match hit(app, view, seq, p) {
            Hit::Clip { clip, .. } => {
                if !app.session.state.selection.contains(&clip) {
                    select_clip(app, seq, clip, false);
                }
                Some(clip)
            }
            _ => None,
        };
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("simple-tl-menu-clip"), target));
    }
    let clip: Option<ClipId> = ui.ctx().data(|d| d.get_temp::<Option<ClipId>>(egui::Id::unique("simple-tl-menu-clip"))).flatten();
    let Some(clip) = clip else { return };
    let has_sound = view.sound_of.contains_key(&clip);
    let mut chosen: Option<&str> = None;
    resp.context_menu(|ui| {
        ui.set_min_width(190.0);
        let items: [(&str, &str); 11] = [
            ("edit.cut", tl!("Cut")),
            ("edit.copy", tl!("Copy")),
            ("edit.paste", tl!("Paste")),
            ("edit.duplicate", tl!("Duplicate")),
            ("sequence.addEdit", tl!("Split")),
            ("edit.clear", tl!("Delete")),
            ("extract", tl!("Extract audio")),
            ("clip.speedDuration", tl!("Speed/Duration…")),
            ("clip.enable", tl!("Enable")),
            ("clip.fitToFrame", tl!("Fit to frame")),
            ("clip.fillFrame", tl!("Fill frame")),
        ];
        for (k, (id, label)) in items.into_iter().enumerate() {
            if id == "extract" && !has_sound {
                continue;
            }
            if matches!(k, 4 | 6 | 7 | 9) {
                ui.separator();
            }
            if ui.button(label).clicked() {
                chosen = Some(id);
                ui.close();
            }
        }
    });
    let Some(id) = chosen else { return };
    let ctx = ui.ctx().clone();
    match id {
        "edit.clear" => delete_selection(app),
        "edit.duplicate" | "edit.cut" => magnetic(app, id, json!({})),
        // the sound comes out of the picture onto its own track below, where it was
        "extract" => {
            if let Err(e) = app.session.execute("clip.link", json!({"clips": [clip.0]})) {
                app.ui.status = e.to_string();
            }
        }
        _ => {
            if let Err(e) = crate::menus::invoke(app, &ctx, id, json!({})) {
                app.ui.status = e;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_reads_minutes_and_seconds() {
        assert_eq!(clock(0.0), "00:00");
        assert_eq!(clock(75.9), "01:15");
        assert!(clock(3700.0).starts_with("1:01:"));
    }

    /// A cut with a transition offers no add button; a cut without one does.
    #[test]
    fn cuts_without_transitions_get_a_button() {
        let mut s = filmcraft_engine::Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        let q = s.active_sequence().unwrap();
        let main = &q.video_tracks[0];
        let all = cuts(main);
        for (left, cut) in &all {
            let it = main.item(*left).unwrap();
            assert_eq!(it.end(), *cut);
            assert!(!main.transitions.iter().any(|x| x.from == Some(*left)));
        }
        let left = main.items.iter().min_by_key(|i| i.start).unwrap().id;
        s.execute("effects.apply", json!({"effect": DEFAULT_TRANSITION, "clip": left.0, "edge": "out"})).unwrap();
        let after = cuts(&s.active_sequence().unwrap().video_tracks[0]);
        assert!(!after.iter().any(|(c, _)| *c == left), "the cut with a transition has no button");
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;

    #[test]
    fn the_ruler_labels_every_second_at_a_fractional_frame_rate() {
        let fps = 24_000.0 / 1001.0;
        let labels: Vec<f64> = (0..(fps * 5.0) as i64).filter_map(|k| ruler_label(k, 1.0 / fps, 1.0, true)).collect();
        assert_eq!(labels, vec![0.0, 1.0, 2.0, 3.0, 4.0], "one label a second, on its first frame");
        // between labelled seconds: none
        assert_eq!(ruler_label(5, 0.2, 1.0, false), Some(1.0));
        assert_eq!(ruler_label(6, 0.2, 1.0, false), None);
    }

    #[test]
    fn selected_main_track_clips_move_as_a_block_and_the_rest_close_up() {
        let s = |n: i64| Tick(n * 1000);
        let (a, b, c, d) = (ClipId(1), ClipId(2), ClipId(3), ClipId(4));
        let order = [(a, s(2)), (b, s(3)), (c, s(1)), (d, s(4))];
        let block: HashSet<ClipId> = [b, d].into_iter().collect();
        // b and d to the front, in their order; then a and c, back to back from zero
        assert_eq!(block_layout(&order, &block, 0), vec![(b, s(0)), (d, s(3)), (a, s(7)), (c, s(9))]);
        // after the last of the others
        assert_eq!(block_layout(&order, &block, 2), vec![(a, s(0)), (c, s(2)), (b, s(3)), (d, s(6))]);
        // an index past the end keeps them last
        assert_eq!(block_layout(&order, &block, 9), block_layout(&order, &block, 2));
    }
}
