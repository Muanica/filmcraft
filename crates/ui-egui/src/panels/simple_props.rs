//! The Properties panel in the Simple workspace: tabs for the picture, the sound and the speed of
//! the selected clip, each a few sections of large controls (a slider with a value box, switches,
//! a rotation dial, alignment buttons). Every row that can be animated ends in the same keyframe
//! navigator, always shown: ‹ previous, ◇ add or remove the keyframe at the playhead (filled when
//! there is one), next ›; a section's header has one for all its rows together.
//!
//! Everything changes the project through engine commands (`effects.setParam`,
//! `effects.addKeyframe`, `effects.reset`, `clip.speedDuration`), as the professional panel does.
//!
//! Automation ids: `props.tab.<video|audio|speed>`, `props.<section>.reset`, `props.<section>.key`,
//! `props.<row>.value`, `props.<row>.slider`, `props.<row>.key` (with `.prev` / `.next`),
//! `props.uniformScale`, `props.align.<left|centerX|right|top|centerY|bottom>`,
//! `props.rotation.dial`, `props.pitch`.

use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use filmcraft_geom::Vec2;
use filmcraft_project::{ClipId, Param, TrackItem, TrackKind};
use filmcraft_time::Tick;
use serde_json::{Value, json};

use crate::FilmcraftApp;
use crate::icons::{self, Icon};
use crate::theme::Tokens;
use crate::widgets::HotNumberOptions;

/// Left and right margin of the rows.
const PAD: f32 = 14.0;
/// Width of a row's keyframe navigator (‹ ◇ ›), at the right edge.
const NAV_W: f32 = 50.0;
/// Width of a value box and of its stepper.
const BOX_W: f32 = 80.0;
const STEP_W: f32 = 20.0;
const ROW_H: f32 = 40.0;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    Text,
    #[default]
    Video,
    Audio,
    Speed,
    Animation,
}

fn tab_id() -> egui::Id {
    egui::Id::unique("simple-props-tab")
}

/// What one frame of the panel asks the engine to do, run after drawing.
type Actions = Vec<(String, Value)>;

/// What a section's reset button resets: a whole effect (none: no button), or some parameters of
/// one (a text layer's transform, not its text).
#[derive(Clone, Copy)]
enum Reset<'a> {
    Effect(Option<(ClipId, usize)>),
    Params(ClipId, &'a str, &'a [&'a str]),
}

/// Draw the panel over `rect` for the selected clip (`clips` as the professional panel picks them:
/// the first selected clip, with its linked sound).
pub(crate) fn show(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect, clips: &[(ClipId, TrackItem, TrackKind)]) {
    let t = app.tokens;
    let video = clips.iter().find(|c| c.2 == TrackKind::Video).cloned();
    let audio = clips.iter().find(|c| c.2 == TrackKind::Audio).cloned();
    // a text clip: its first text layer, as (layer number among the clip's layers, effect index)
    let text = video.as_ref().and_then(|(_, it, _)| text_layer(it));
    let mut tabs = Vec::new();
    if text.is_some() {
        tabs.push((Tab::Text, "text", tl!("Text")));
    } else if video.is_some() {
        tabs.push((Tab::Video, "video", tl!("Video")));
    }
    if audio.is_some() {
        tabs.push((Tab::Audio, "audio", tl!("Audio")));
    }
    if text.is_none() {
        tabs.push((Tab::Speed, "speed", tl!("Speed")));
    }
    if video.is_some() {
        tabs.push((Tab::Animation, "animation", tl!("Animation")));
    }
    let mut tab = ui.ctx().data(|d| d.get_temp::<Tab>(tab_id())).unwrap_or_default();
    if !tabs.iter().any(|x| x.0 == tab) {
        tab = tabs[0].0;
    }
    // ---- tab strip
    let strip = Rect::from_min_size(rect.min, vec2(rect.width(), 40.0));
    ui.painter().line_segment([strip.left_bottom(), strip.right_bottom()], Stroke::new(1.0, t.separator));
    let mut x = strip.min.x + PAD;
    for (which, key, name) in &tabs {
        let galley = ui.painter().layout_no_wrap((*name).to_string(), Tokens::semibold(14.0), t.text);
        let r = Rect::from_min_size(pos2(x - 6.0, strip.min.y + 4.0), vec2(galley.size().x + 12.0, strip.height() - 8.0));
        let resp = ui.interact(r, egui::Id::unique(("simple-props-tab", *key)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, tab == *which, *name));
        app.auto.add_response(&format!("props.tab.{key}"), &resp, name);
        let color = if tab == *which {
            t.accent
        } else if resp.hovered() {
            t.text
        } else {
            t.text_dim
        };
        ui.painter().text(pos2(x, strip.center().y), Align2::LEFT_CENTER, *name, Tokens::semibold(14.0), color);
        crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
        if resp.clicked() {
            tab = *which;
        }
        x += galley.size().x + 26.0;
    }
    ui.ctx().data_mut(|d| d.insert_temp(tab_id(), tab));
    let body = Rect::from_min_max(pos2(rect.min.x, strip.max.y + 6.0), rect.max);
    let mut actions: Actions = Vec::new();
    let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(body).id_salt(("simple-props", tab as u8)));
    egui::ScrollArea::vertical().id_salt("simple-props-scroll").auto_shrink([false, false]).show(&mut bui, |ui| {
        ui.set_max_width((ui.available_width() - 10.0).max(1.0));
        match tab {
            Tab::Text => {
                if let (Some((clip, it, _)), Some(layer)) = (&video, text) {
                    text_tab(app, ui, *clip, it, layer, &mut actions);
                }
            }
            Tab::Video => {
                if let Some((clip, it, _)) = &video {
                    video_tab(app, ui, *clip, it, &mut actions);
                }
            }
            Tab::Audio => {
                if let Some((clip, it, _)) = &audio {
                    audio_tab(app, ui, *clip, it, &mut actions);
                }
            }
            Tab::Animation => {
                if let Some((clip, it, _)) = &video {
                    animation_tab(app, ui, *clip, it, &mut actions);
                }
            }
            Tab::Speed => {
                if let Some((clip, it, kind)) = video.as_ref().or(audio.as_ref()) {
                    speed_tab(app, ui, *clip, it, *kind, &mut actions);
                }
            }
        }
    });
    crate::panels::effect_controls::run(app, ui.ctx(), actions);
}

/// Whether the Simple workspace is on and the selected clip is a text clip, which its Text tab
/// shows (other graphics keep the Graphics properties).
pub(crate) fn text_selected(app: &FilmcraftApp) -> bool {
    crate::simple_bar::active(app)
        && crate::panels::effect_controls::selected_clips(app).first().is_some_and(|(_, it, kind)| *kind == TrackKind::Video && text_layer(it).is_some())
}

/// Media time of `it` at the playhead (clamped into the clip), where its keyframes are read.
fn media_time(app: &FilmcraftApp, it: &TrackItem) -> Tick {
    let ph = app.session.playhead();
    it.effect_time_at(ph.clamp(it.start, (it.end() - Tick(1)).max(it.start)))
}

fn param<'a>(it: &'a TrackItem, effect: &str, p: &str) -> Option<&'a Param> {
    it.effect(effect).and_then(|e| e.param(p))
}

fn f64_at(it: &TrackItem, effect: &str, p: &str, mt: Tick, default: f64) -> f64 {
    param(it, effect, p).and_then(|p| p.value_at(mt).as_f64()).unwrap_or(default)
}

// ---------------------------------------------------------------------------------------------
// Picture

fn video_tab(app: &mut FilmcraftApp, ui: &mut egui::Ui, clip: ClipId, it: &TrackItem, actions: &mut Actions) {
    transform_section(app, ui, clip, it, "motion", actions);
    // Blend: opacity (the effect is always there; its box turns it off)
    let mt = media_time(app, it);
    let opacity = it.effects.iter().position(|e| e.effect == "opacity");
    let enabled = opacity.is_some_and(|i| it.effects[i].enabled);
    let blend = [("opacity", "opacity")];
    if section(
        app,
        ui,
        "blend",
        tl!("Blend"),
        Some((enabled, opacity.map(|i| (clip, i)))),
        Reset::Effect(opacity.map(|i| (clip, i))),
        Some((clip, it, mt, &blend[..])),
        actions,
    ) {
        let t = app.tokens;
        let v = f64_at(it, "opacity", "opacity", mt, 100.0);
        label_line(ui, tl!("Opacity"), &t);
        if let Some(nv) =
            slider_row(app, ui, "opacity", tl!("Opacity"), v, (0.0, 100.0), (0.0, 100.0), 0, "%", 0.5, Some((clip, it, mt, "opacity", "opacity")), actions)
        {
            set(actions, clip, "opacity", "opacity", json!(nv));
        }
    }
}

/// Transform: Scale, Uniform scale, Position, Rotate and the alignment buttons, on the clip's
/// Motion (`effect` "motion") or on a text layer's own transform (`effect` the layer kind).
fn transform_section(app: &mut FilmcraftApp, ui: &mut egui::Ui, clip: ClipId, it: &TrackItem, effect: &str, actions: &mut Actions) {
    let mt = media_time(app, it);
    let t = app.tokens;
    let animated = [(effect, "scale"), (effect, "position"), (effect, "rotation")];
    let reset = if effect == "motion" {
        Reset::Effect(it.effects.iter().position(|e| e.effect == "motion").map(|i| (clip, i)))
    } else {
        Reset::Params(clip, effect, &["scale", "scale_width", "uniform_scale", "position", "rotation"])
    };
    if section(app, ui, "transform", tl!("Transform"), None, reset, Some((clip, it, mt, &animated[..])), actions) {
        let uniform = param(it, effect, "uniform_scale").and_then(|p| p.value.as_bool()).unwrap_or(true);
        // Scale (Scale Height when not uniform), then Scale Width
        let scale = f64_at(it, effect, "scale", mt, 100.0);
        label_line(ui, tl!("Scale"), &t);
        if let Some(v) =
            slider_row(app, ui, "scale", tl!("Scale"), scale, (0.0, 400.0), (0.0, 10000.0), 0, "%", 0.5, Some((clip, it, mt, effect, "scale")), actions)
        {
            set(actions, clip, effect, "scale", json!(v));
        }
        if !uniform {
            let w = f64_at(it, effect, "scale_width", mt, 100.0);
            label_line(ui, tl!("Scale Width"), &t);
            if let Some(v) = slider_row(
                app,
                ui,
                "scaleWidth",
                tl!("Scale Width"),
                w,
                (0.0, 400.0),
                (0.0, 10000.0),
                0,
                "%",
                0.5,
                Some((clip, it, mt, effect, "scale_width")),
                actions,
            ) {
                set(actions, clip, effect, "scale_width", json!(v));
            }
        }
        // Uniform scale: a switch, not animated
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
        ui.painter().text(pos2(r.min.x + PAD, r.center().y), Align2::LEFT_CENTER, tl!("Uniform scale"), Tokens::ui(13.0), t.text);
        let sw = Rect::from_center_size(pos2(r.max.x - PAD - 26.0, r.center().y), vec2(52.0, 24.0));
        if switch(app, ui, sw, uniform, "props.uniformScale", tl!("Uniform scale")) {
            set(actions, clip, effect, "uniform_scale", json!(!uniform));
        }
        // Position, as an offset from the middle of the frame
        let (fw, fh) = app.session.active_sequence().map_or((1920.0, 1080.0), |q| (f64::from(q.settings.width), f64::from(q.settings.height)));
        let pos = param(it, effect, "position").map_or(Vec2::new(f64::NAN, f64::NAN), |p| p.vec2_at(mt));
        let (px, py) = (if pos.x.is_nan() { fw / 2.0 } else { pos.x }, if pos.y.is_nan() { fh / 2.0 } else { pos.y });
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
        ui.painter().text(pos2(r.min.x + PAD, r.center().y), Align2::LEFT_CENTER, tl!("Position"), Tokens::ui(13.0), t.text);
        let right = r.max.x - PAD - NAV_W - 6.0;
        let yb = Rect::from_min_size(pos2(right - BOX_W - STEP_W, r.center().y - 15.0), vec2(BOX_W, 30.0));
        let xb = Rect::from_min_size(pos2(yb.min.x - 10.0 - STEP_W - BOX_W, yb.min.y), vec2(BOX_W, 30.0));
        let nx = value_box(app, ui, xb, "positionX", tl!("Position X"), px - fw / 2.0, (-100_000.0, 100_000.0), 0, "", 1.0, Some("X"));
        let ny = value_box(app, ui, yb, "positionY", tl!("Position Y"), py - fh / 2.0, (-100_000.0, 100_000.0), 0, "", 1.0, Some("Y"));
        if nx.is_some() || ny.is_some() {
            set(actions, clip, effect, "position", json!([nx.map_or(px, |v| v + fw / 2.0), ny.map_or(py, |v| v + fh / 2.0)]));
        }
        row_nav(app, ui, r, clip, it, mt, &[(effect, "position")], "position", actions);
        // Rotate: a value box and a dial
        let rot = f64_at(it, effect, "rotation", mt, 0.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
        ui.painter().text(pos2(r.min.x + PAD, r.center().y), Align2::LEFT_CENTER, tl!("Rotate"), Tokens::ui(13.0), t.text);
        let dial_c = pos2(right - 40.0, r.center().y);
        let rb = Rect::from_min_size(pos2(dial_c.x - 40.0 - STEP_W - BOX_W, r.center().y - 15.0), vec2(BOX_W, 30.0));
        let nv = value_box(app, ui, rb, "rotation", tl!("Rotate"), rot, (-36000.0, 36000.0), 2, "°", 0.5, None).or_else(|| dial(app, ui, dial_c, rot));
        if let Some(v) = nv {
            set(actions, clip, effect, "rotation", json!(v));
        }
        row_nav(app, ui, r, clip, it, mt, &[(effect, "rotation")], "rotation", actions);
        align_row(app, ui, clip, it, mt, effect, (px, py), actions);
    }
}

/// The eight alignment buttons: the clip's box against the frame's left, middle and right edges,
/// then top, middle and bottom (moving the clip by its position); two spacing buttons that need
/// several clips stay off.
#[allow(clippy::too_many_arguments)]
fn align_row(app: &mut FilmcraftApp, ui: &mut egui::Ui, clip: ClipId, it: &TrackItem, mt: Tick, effect: &str, pos: (f64, f64), actions: &mut Actions) {
    let t = app.tokens;
    ui.add_space(6.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    let bar = Rect::from_min_size(pos2(r.min.x + PAD, r.min.y + 2.0), vec2((8.0f32 * 34.0 + 12.0).min(r.width() - 2.0 * PAD), 30.0));
    ui.painter().rect_filled(bar, 4.0, t.field_bg);
    let bounds = if effect == "motion" { clip_bounds(app, it, mt) } else { layer_bounds(app, it, effect, mt) };
    let frame = app.session.active_sequence().map(|q| (f64::from(q.settings.width), f64::from(q.settings.height)));
    let items = [
        ("left", tl!("Align left")),
        ("centerX", tl!("Align centre horizontally")),
        ("right", tl!("Align right")),
        ("top", tl!("Align top")),
        ("centerY", tl!("Align centre vertically")),
        ("bottom", tl!("Align bottom")),
        ("spaceX", tl!("Space evenly across")),
        ("spaceY", tl!("Space evenly down")),
    ];
    for (i, (key, name)) in items.into_iter().enumerate() {
        let x = bar.min.x + 4.0 + i as f32 * 34.0 + if i >= 6 { 8.0 } else { 0.0 };
        let b = Rect::from_min_size(pos2(x, bar.min.y + 1.0), vec2(32.0, 28.0));
        if i == 6 {
            ui.painter().line_segment([pos2(x - 5.0, bar.min.y + 6.0), pos2(x - 5.0, bar.max.y - 6.0)], Stroke::new(1.0, t.separator));
        }
        let enabled = i < 6 && bounds.is_some() && frame.is_some();
        let resp = ui.interact(b, egui::Id::unique(("props-align", key)), if enabled { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
        app.auto.add_response(&format!("props.align.{key}"), &resp, name);
        if enabled && resp.hovered() {
            ui.painter().rect_filled(b, 3.0, t.hover);
        }
        paint_align(ui.painter(), b, key, if enabled { t.text } else { t.text_faint });
        crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
        let resp = resp.on_hover_text(name);
        if resp.clicked()
            && let (Some((min, max)), Some((fw, fh))) = (bounds, frame)
        {
            let (dx, dy) = match key {
                "left" => (-min.0, 0.0),
                "centerX" => (fw / 2.0 - (min.0 + max.0) / 2.0, 0.0),
                "right" => (fw - max.0, 0.0),
                "top" => (0.0, -min.1),
                "centerY" => (0.0, fh / 2.0 - (min.1 + max.1) / 2.0),
                _ => (0.0, fh - max.1),
            };
            set(actions, clip, effect, "position", json!([pos.0 + dx, pos.1 + dy]));
        }
    }
}

/// Where the clip's picture lies in the frame at media time `mt`: the corners of its box, as the
/// render places it (`filmcraft_render::motion_matrix`).
fn clip_bounds(app: &FilmcraftApp, it: &TrackItem, mt: Tick) -> Option<((f64, f64), (f64, f64))> {
    let seq = app.session.active_sequence()?;
    let project = &app.session.project;
    let size = filmcraft_render::source_size(project, it.item).unwrap_or((seq.settings.width, seq.settings.height));
    let m = filmcraft_render::motion_matrix(seq, it, size, filmcraft_render::source_par(project, it.item), mt);
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    let pts = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| m.apply(Vec2::new(x, y)));
    let min = pts.iter().fold((f64::INFINITY, f64::INFINITY), |a, p| (a.0.min(p.x), a.1.min(p.y)));
    let max = pts.iter().fold((f64::NEG_INFINITY, f64::NEG_INFINITY), |a, p| (a.0.max(p.x), a.1.max(p.y)));
    (min.0.is_finite() && max.0.is_finite() && min.1.is_finite() && max.1.is_finite()).then_some((min, max))
}

/// An alignment button's drawing: an edge or centre line and two bars against it.
fn paint_align(p: &egui::Painter, b: Rect, key: &str, color: Color32) {
    let c = b.center();
    let s = Stroke::new(1.5, color);
    let line = |a: Pos2, z: Pos2| p.line_segment([a, z], s);
    let bar = |r: Rect| p.rect_filled(r, 1.0, color);
    match key {
        "left" | "centerX" | "right" => {
            let x = match key {
                "left" => c.x - 7.0,
                "right" => c.x + 7.0,
                _ => c.x,
            };
            line(pos2(x, c.y - 8.0), pos2(x, c.y + 8.0));
            for (dy, len) in [(-3.5, 10.0), (3.5, 6.0)] {
                let x0 = match key {
                    "left" => x + 1.5,
                    "right" => x - 1.5 - len,
                    _ => x - len / 2.0,
                };
                bar(Rect::from_min_size(pos2(x0, c.y + dy - 1.5), vec2(len, 3.0)));
            }
        }
        "top" | "centerY" | "bottom" => {
            let y = match key {
                "top" => c.y - 7.0,
                "bottom" => c.y + 7.0,
                _ => c.y,
            };
            line(pos2(c.x - 8.0, y), pos2(c.x + 8.0, y));
            for (dx, len) in [(-3.5, 10.0), (3.5, 6.0)] {
                let y0 = match key {
                    "top" => y + 1.5,
                    "bottom" => y - 1.5 - len,
                    _ => y - len / 2.0,
                };
                bar(Rect::from_min_size(pos2(c.x + dx - 1.5, y0), vec2(3.0, len)));
            }
        }
        "spaceX" => {
            line(pos2(c.x - 7.0, c.y - 7.0), pos2(c.x - 7.0, c.y + 7.0));
            line(pos2(c.x + 7.0, c.y - 7.0), pos2(c.x + 7.0, c.y + 7.0));
            bar(Rect::from_center_size(c, vec2(3.0, 8.0)));
        }
        _ => {
            line(pos2(c.x - 7.0, c.y - 7.0), pos2(c.x + 7.0, c.y - 7.0));
            line(pos2(c.x - 7.0, c.y + 7.0), pos2(c.x + 7.0, c.y + 7.0));
            bar(Rect::from_center_size(c, vec2(8.0, 3.0)));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Sound

fn audio_tab(app: &mut FilmcraftApp, ui: &mut egui::Ui, clip: ClipId, it: &TrackItem, actions: &mut Actions) {
    let mt = media_time(app, it);
    let t = app.tokens;
    let volume = it.effects.iter().position(|e| e.effect == "volume");
    let enabled = volume.is_none_or(|i| it.effects[i].enabled);
    let keyed = [("volume", "level")];
    if section(
        app,
        ui,
        "basic",
        tl!("Basic"),
        Some((enabled, volume.map(|i| (clip, i)))),
        Reset::Effect(volume.map(|i| (clip, i))),
        Some((clip, it, mt, &keyed[..])),
        actions,
    ) {
        let v = f64_at(it, "volume", "level", mt, 0.0);
        label_line(ui, tl!("Volume"), &t);
        if let Some(nv) =
            slider_row(app, ui, "volume", tl!("Volume"), v, (-60.0, 20.0), (-96.0, 20.0), 1, "dB", 0.1, Some((clip, it, mt, "volume", "level")), actions)
        {
            if volume.is_none() {
                actions.push(("effects.apply".into(), json!({"clips": [clip.0], "effect": "volume"})));
            }
            set(actions, clip, "volume", "level", json!(nv));
        }
        // fades at the start and at the end: their lengths, read from the Volume keyframes
        let most = (it.duration.seconds() / 2.0).clamp(0.1, 10.0);
        for (key, name, head) in [("fadeIn", tl!("Fade-in"), true), ("fadeOut", tl!("Fade-out"), false)] {
            // while the slider is held the length only shows; it is written once, on release
            let pending_id = egui::Id::unique(("simple-props-fade", clip.0, key));
            let pending: Option<f64> = ui.ctx().data(|d| d.get_temp(pending_id));
            let now = pending.unwrap_or_else(|| filmcraft_engine::animations::fade_length(it, head).seconds());
            label_line(ui, name, &t);
            let changed = slider_row(app, ui, key, name, now, (0.0, most), (0.0, most), 1, "s", 0.05, None, actions);
            let down = ui.input(|i| i.pointer.any_down());
            let value = changed.or(pending.filter(|_| !down));
            match value {
                Some(v) if down => ui.ctx().data_mut(|d| {
                    d.insert_temp(pending_id, v);
                }),
                Some(v) => {
                    ui.ctx().data_mut(|d| d.remove::<f64>(pending_id));
                    actions.push(("audio.fade".into(), json!({"clip": clip.0, if head { "in" } else { "out" }: (v * 10.0).round() / 10.0})));
                }
                None => {}
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Speed

fn speed_tab(app: &mut FilmcraftApp, ui: &mut egui::Ui, clip: ClipId, it: &TrackItem, kind: TrackKind, actions: &mut Actions) {
    let t = app.tokens;
    ui.add_space(6.0);
    label_line(ui, tl!("Speed"), &t);
    let speed = it.speed.abs();
    // a logarithmic slider, 0.1× to 10×
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let right = r.max.x - PAD - NAV_W - 6.0;
    let vb = Rect::from_min_size(pos2(right - BOX_W - STEP_W, r.center().y - 15.0), vec2(BOX_W, 30.0));
    let track = Rect::from_min_max(pos2(r.min.x + PAD, r.center().y - 1.5), pos2(vb.min.x - 16.0, r.center().y + 1.5));
    let (lo, hi) = (0.1f64.ln(), 10f64.ln());
    for k in [0.1, 0.5, 1.0, 2.0, 5.0, 10.0f64] {
        let x = track.min.x + track.width() * ((k.ln() - lo) / (hi - lo)) as f32;
        ui.painter().line_segment([pos2(x, track.center().y - 5.0), pos2(x, track.center().y + 5.0)], Stroke::new(1.0, t.text_faint));
    }
    let frac = ((speed.max(0.1).ln() - lo) / (hi - lo)).clamp(0.0, 1.0);
    let mut out = slider(app, ui, track, frac, "speed", tl!("Speed")).map(|f| (lo + f * (hi - lo)).exp());
    if let Some(v) = value_box(app, ui, vb, "speed", tl!("Speed"), speed, (0.01, 100.0), 2, "×", 0.01, None) {
        out = Some(v);
    }
    // the duration it gives, from the clip's length at normal speed
    let base = it.duration.seconds() * speed;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let shown = out.map_or(it.duration.seconds(), |v| base / v.max(0.01));
    ui.painter().text(
        pos2(r.min.x + PAD, r.center().y),
        Align2::LEFT_CENTER,
        tlf!("Duration: {from} → {to}", from = format!("{base:.1}s"), to = format!("{shown:.1}s")),
        Tokens::ui(12.5),
        t.text_dim,
    );
    // Change audio pitch: on lets the pitch follow the speed (Maintain Audio Pitch off)
    let pitch_follows = !it.maintain_pitch;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    ui.painter().text(pos2(r.min.x + PAD, r.center().y), Align2::LEFT_CENTER, tl!("Change audio pitch"), Tokens::ui(13.0), t.text);
    let sw = Rect::from_center_size(pos2(r.max.x - PAD - 26.0, r.center().y), vec2(52.0, 24.0));
    let pitch = switch(app, ui, sw, pitch_follows, "props.pitch", tl!("Change audio pitch"));
    if out.is_some() || pitch {
        let pct = out.map_or(speed, |v| v.clamp(0.01, 100.0)) * 100.0;
        let p = json!({"clips": [clip.0], "speed": pct, "ripple": true, "reverse": it.speed < 0.0, "maintainPitch": if pitch { pitch_follows } else { !pitch_follows }});
        // on the main track the rest closes up behind a faster clip
        let main = kind == TrackKind::Video && app.session.active_sequence().and_then(|q| q.video_tracks.first()).is_some_and(|v1| v1.item(clip).is_some());
        if main {
            actions.push(("timeline.magnetic".into(), json!({"command": "clip.speedDuration", "params": p})));
        } else {
            actions.push(("clip.speedDuration".into(), p));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Controls

fn set(actions: &mut Actions, clip: ClipId, effect: &str, p: &str, value: Value) {
    actions.push(("effects.setParam".into(), json!({"clip": clip.0, "effect": effect, "param": p, "value": value})));
}

/// A row label on a line of its own (Scale, Opacity, Volume: their slider comes on the next line).
fn label_line(ui: &mut egui::Ui, text: &str, t: &Tokens) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    ui.painter().text(pos2(r.min.x + PAD, r.max.y - 4.0), Align2::LEFT_BOTTOM, text, Tokens::ui(13.0), t.text);
}

/// A section's header: an optional on/off box, the bold name with a ▴ (open) or ▾ (closed), a
/// reset button and a keyframe navigator for all the section's animated rows. Returns whether the
/// section is open.
#[allow(clippy::too_many_arguments)]
fn section(
    app: &mut FilmcraftApp,
    ui: &mut egui::Ui,
    key: &str,
    name: &str,
    toggle: Option<(bool, Option<(ClipId, usize)>)>,
    reset: Reset<'_>,
    keyed: Option<(ClipId, &TrackItem, Tick, &[(&str, &str)])>,
    actions: &mut Actions,
) -> bool {
    let t = app.tokens;
    let store = format!("simple-props:{key}");
    let open = !app.ui.collapsed_fx.contains(&store);
    ui.add_space(6.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    ui.painter().line_segment([pos2(r.min.x + PAD, r.min.y), pos2(r.max.x - PAD, r.min.y)], Stroke::new(1.0, t.separator));
    let mut x = r.min.x + PAD;
    if let Some((on, effect)) = toggle {
        let b = Rect::from_center_size(pos2(x + 8.0, r.center().y), vec2(16.0, 16.0));
        let resp = ui.interact(b.expand(3.0), egui::Id::unique(("props-section-on", key)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, name));
        app.auto.add_response(&format!("props.{key}.enabled"), &resp, name);
        if on {
            ui.painter().rect_filled(b, 3.0, t.accent);
            ui.painter().line_segment([b.center() + vec2(-4.0, 0.0), b.center() + vec2(-1.0, 3.5)], Stroke::new(1.8, t.on_accent));
            ui.painter().line_segment([b.center() + vec2(-1.0, 3.5), b.center() + vec2(4.5, -3.5)], Stroke::new(1.8, t.on_accent));
        } else {
            ui.painter().rect_stroke(b, 3.0, Stroke::new(1.3, t.text_dim), StrokeKind::Inside);
        }
        crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
        if resp.clicked() {
            match effect {
                Some((clip, idx)) => actions.push(("effects.toggleEnabled".into(), json!({"clip": clip.0, "index": idx}))),
                // no effect to turn off: the caller reads the click (a text layer's Stroke…)
                None => ui.ctx().data_mut(|d| {
                    d.insert_temp(egui::Id::unique(("props-section-toggled", key)), true);
                }),
            }
        }
        x += 26.0;
    }
    let title = ui.painter().layout_no_wrap(name.to_string(), Tokens::semibold(14.0), t.text);
    let tr = Rect::from_min_size(pos2(x, r.center().y - title.size().y / 2.0), title.size() + vec2(18.0, 0.0));
    let resp = ui.interact(tr.expand(4.0), egui::Id::unique(("props-section", key)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, name));
    app.auto.add_response(&format!("props.{key}"), &resp, name);
    ui.painter().galley(tr.min, title, t.text);
    // ▴ while open, ▾ while closed
    let c = pos2(tr.max.x - 6.0, r.center().y);
    let pts = if open {
        vec![c + vec2(-4.0, 2.5), c + vec2(4.0, 2.5), c + vec2(0.0, -2.5)]
    } else {
        vec![c + vec2(-4.0, -2.5), c + vec2(4.0, -2.5), c + vec2(0.0, 2.5)]
    };
    ui.painter().add(egui::Shape::convex_polygon(pts, t.text_dim, Stroke::NONE));
    crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
    if resp.clicked() {
        if open {
            app.ui.collapsed_fx.push(store);
        } else {
            app.ui.collapsed_fx.retain(|k| *k != store);
        }
    }
    let nav_c = pos2(r.max.x - PAD - NAV_W / 2.0, r.center().y);
    if !matches!(reset, Reset::Effect(None) | Reset::Params(_, _, [])) {
        let rr = Rect::from_center_size(pos2(nav_c.x - NAV_W / 2.0 - 18.0, r.center().y), vec2(18.0, 18.0));
        let resp = ui.interact(rr.expand(3.0), egui::Id::unique(("props-reset", key)), Sense::click());
        let label = tl!("Reset");
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        app.auto.add_response(&format!("props.{key}.reset"), &resp, label);
        icons::paint(ui.painter(), rr, Icon::Reset, if resp.hovered() { t.text } else { t.text_dim });
        crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
        if resp.on_hover_text(label).clicked() {
            match reset {
                Reset::Effect(Some((clip, idx))) => actions.push(("effects.reset".into(), json!({"clip": clip.0, "index": idx}))),
                Reset::Params(clip, effect, params) => {
                    for p in params {
                        actions.push(("effects.resetParam".into(), json!({"clip": clip.0, "effect": effect, "param": p})));
                    }
                }
                Reset::Effect(None) => {}
            }
        }
    }
    if let Some((clip, it, mt, params)) = keyed {
        group_nav(app, ui, nav_c, clip, it, mt, params, &format!("props.{key}.key"), actions);
    }
    open
}

/// A slider line: the slider, a value box with its stepper and the row's keyframe navigator.
/// `shown` is the slider's range, `range` what the box accepts. Returns the new value.
#[allow(clippy::too_many_arguments)]
fn slider_row(
    app: &mut FilmcraftApp,
    ui: &mut egui::Ui,
    key: &str,
    name: &str,
    value: f64,
    shown: (f64, f64),
    range: (f64, f64),
    decimals: usize,
    suffix: &str,
    speed: f64,
    keyed: Option<(ClipId, &TrackItem, Tick, &str, &str)>,
    actions: &mut Actions,
) -> Option<f64> {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let right = r.max.x - PAD - NAV_W - 6.0;
    let vb = Rect::from_min_size(pos2(right - BOX_W - STEP_W, r.center().y - 15.0), vec2(BOX_W, 30.0));
    let track = Rect::from_min_max(pos2(r.min.x + PAD, r.center().y - 1.5), pos2(vb.min.x - 16.0, r.center().y + 1.5));
    let frac = ((value - shown.0) / (shown.1 - shown.0)).clamp(0.0, 1.0);
    let mut out = slider(app, ui, track, frac, key, name).map(|f| {
        let v = shown.0 + f * (shown.1 - shown.0);
        let k = 10f64.powi(decimals as i32);
        (v * k).round() / k
    });
    if let Some(v) = value_box(app, ui, vb, key, name, value, range, decimals, suffix, speed, None) {
        out = Some(v);
    }
    if let Some((clip, it, mt, effect, p)) = keyed {
        row_nav(app, ui, r, clip, it, mt, &[(effect, p)], key, actions);
    }
    out
}

/// A slider over `track`: a thin line, white up to the value, and a rounded knob. Returns the new
/// fraction (0…1) while it is dragged or clicked.
fn slider(app: &mut FilmcraftApp, ui: &mut egui::Ui, track: Rect, frac: f64, key: &str, name: &str) -> Option<f64> {
    let t = app.tokens;
    let hit = track.expand2(vec2(8.0, 12.0));
    let resp = ui.interact(hit, egui::Id::unique(("props-slider", key)), Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::slider(true, frac * 100.0, name));
    app.auto.add_response(&format!("props.{key}.slider"), &resp, name);
    let mut out = None;
    if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
        out = Some(f64::from(((p.x - track.min.x) / track.width().max(1.0)).clamp(0.0, 1.0)));
    }
    // arrow keys step by a hundredth while focused
    if resp.has_focus() {
        let step = ui.input(|i| f64::from(i.key_pressed(egui::Key::ArrowRight) as u8) - f64::from(i.key_pressed(egui::Key::ArrowLeft) as u8));
        if step != 0.0 {
            out = Some((frac + step / 100.0).clamp(0.0, 1.0));
        }
    }
    let shown = out.unwrap_or(frac) as f32;
    let p = ui.painter();
    p.rect_filled(track, 1.5, t.field_border);
    let kx = track.min.x + track.width() * shown;
    p.rect_filled(Rect::from_min_max(track.min, pos2(kx, track.max.y)), 1.5, t.text);
    let knob = Rect::from_center_size(pos2(kx, track.center().y), vec2(12.0, 18.0));
    p.rect_filled(knob, 4.0, Color32::WHITE);
    p.rect_stroke(knob, 4.0, Stroke::new(1.0, t.field_border), StrokeKind::Outside);
    crate::dock::paint_widget_focus(p, &resp, &t);
    out
}

/// A dark value box (a number to drag or type, as hot text, with an optional `tag` such as "X"
/// before it) and its ▴▾ stepper. Returns the new value.
#[allow(clippy::too_many_arguments)]
fn value_box(
    app: &mut FilmcraftApp,
    ui: &mut egui::Ui,
    b: Rect,
    key: &str,
    name: &str,
    value: f64,
    range: (f64, f64),
    decimals: usize,
    suffix: &str,
    speed: f64,
    tag: Option<&str>,
) -> Option<f64> {
    let t = app.tokens;
    ui.painter().rect_filled(b, 4.0, t.field_bg);
    let inner = if let Some(tag) = tag {
        ui.painter().text(pos2(b.min.x + 10.0, b.center().y), Align2::LEFT_CENTER, tag, Tokens::ui(12.5), t.text_dim);
        Rect::from_min_max(pos2(b.min.x + 22.0, b.min.y), b.max)
    } else {
        b
    };
    let mut vui =
        ui.new_child(egui::UiBuilder::new().max_rect(inner.shrink2(vec2(4.0, 3.0))).layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)));
    let shown = if value.is_finite() { value } else { 0.0 };
    let (resp, mut out) =
        crate::widgets::hot_number(&mut vui, name, egui::Id::unique(("props-value", key)), shown, HotNumberOptions::new(speed, range, decimals, suffix, &t));
    app.auto.add_response(&format!("props.{key}.value"), &resp, name);
    // the stepper: ▴ adds one step, ▾ takes one away
    let st = Rect::from_min_size(pos2(b.max.x + 2.0, b.min.y), vec2(STEP_W - 4.0, b.height()));
    ui.painter().rect_filled(st, 4.0, t.field_bg);
    let step = if decimals == 0 { 1.0 } else { 10f64.powi(-(decimals.min(2) as i32)) * if decimals >= 2 { 10.0 } else { 1.0 } };
    for (up, half) in [(true, Rect::from_min_max(st.min, pos2(st.max.x, st.center().y))), (false, Rect::from_min_max(pos2(st.min.x, st.center().y), st.max))] {
        let resp = ui.interact(half, egui::Id::unique(("props-step", key, up)), Sense::click());
        let label = if up { tlf!("Increase {name}", name = name) } else { tlf!("Decrease {name}", name = name) };
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
        app.auto.add_response(&format!("props.{key}.{}", if up { "up" } else { "down" }), &resp, &label);
        let c = half.center() + vec2(0.0, if up { 2.0 } else { -2.0 });
        let d = if up { -1.0 } else { 1.0 };
        let col = if resp.hovered() { t.text } else { t.text_dim };
        ui.painter().line_segment([c + vec2(-3.5, -d * 2.0), c + vec2(0.0, d * 2.0)], Stroke::new(1.4, col));
        ui.painter().line_segment([c + vec2(0.0, d * 2.0), c + vec2(3.5, -d * 2.0)], Stroke::new(1.4, col));
        if resp.clicked() {
            out = Some((shown + if up { step } else { -step }).clamp(range.0, range.1));
        }
    }
    out
}

/// An on/off switch over `r`. Returns whether it was clicked.
fn switch(app: &mut FilmcraftApp, ui: &mut egui::Ui, r: Rect, on: bool, id: &str, name: &str) -> bool {
    let t = app.tokens;
    let resp = ui.interact(r.expand(3.0), egui::Id::unique(("props-switch", id)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, on, name));
    app.auto.add_response(id, &resp, name);
    let rad = r.height() / 2.0;
    let p = ui.painter();
    if on {
        p.rect_filled(r, rad, t.accent);
        p.circle_filled(pos2(r.max.x - rad, r.center().y), rad - 4.0, t.on_accent);
    } else {
        p.rect_filled(r, rad, t.field_border);
        p.circle_filled(pos2(r.min.x + rad, r.center().y), rad - 4.0, t.text_dim);
    }
    crate::dock::paint_widget_focus(p, &resp, &t);
    resp.clicked()
}

/// The rotation dial: a ring with a mark at the angle; dragging around it turns the clip. Returns
/// the new angle.
fn dial(app: &mut FilmcraftApp, ui: &mut egui::Ui, c: Pos2, deg: f64) -> Option<f64> {
    let t = app.tokens;
    let r = Rect::from_center_size(c, vec2(28.0, 28.0));
    let resp = ui.interact(r.expand(2.0), egui::Id::unique("props-rotation-dial"), Sense::drag());
    let name = tl!("Rotation dial");
    resp.widget_info(|| egui::WidgetInfo::slider(true, deg, name));
    app.auto.add_response("props.rotation.dial", &resp, name);
    let p = ui.painter();
    p.circle_stroke(c, 12.0, Stroke::new(1.5, if resp.hovered() || resp.dragged() { t.text } else { t.text_dim }));
    let a = (deg as f32).to_radians();
    let dir = vec2(a.cos(), a.sin());
    p.line_segment([c + dir * 5.0, c + dir * 10.0], Stroke::new(2.0, t.accent));
    let pointer = resp.interact_pointer_pos().filter(|_| resp.dragged())?;
    let v = pointer - c;
    if v.length() < 3.0 {
        return None;
    }
    // keep whole turns: the new angle is the nearest to the old one with this direction
    let raw = f64::from(v.y.atan2(v.x).to_degrees());
    let turns = ((deg - raw) / 360.0).round();
    Some(((raw + turns * 360.0) * 100.0).round() / 100.0)
}

/// A row's keyframe navigator for one or more parameters, at the row's right edge.
#[allow(clippy::too_many_arguments)]
fn row_nav(
    app: &mut FilmcraftApp,
    ui: &mut egui::Ui,
    row: Rect,
    clip: ClipId,
    it: &TrackItem,
    mt: Tick,
    params: &[(&str, &str)],
    key: &str,
    actions: &mut Actions,
) {
    let c = pos2(row.max.x - PAD - NAV_W / 2.0, row.center().y);
    group_nav(app, ui, c, clip, it, mt, params, &format!("props.{key}.key"), actions);
}

/// ‹ ◇ › centred at `c` for `params` of the clip together: ‹ › go to the previous / next keyframe
/// of any of them (dim when there is none), ◇ is filled while every one has a keyframe at the
/// playhead. A click on ◇ then removes those keyframes; otherwise it adds one to each parameter
/// that has none there (turning its animation on).
#[allow(clippy::too_many_arguments)]
fn group_nav(
    app: &mut FilmcraftApp,
    ui: &mut egui::Ui,
    c: Pos2,
    clip: ClipId,
    it: &TrackItem,
    mt: Tick,
    params: &[(&str, &str)],
    auto: &str,
    actions: &mut Actions,
) {
    let t = app.tokens;
    let ps: Vec<(&str, &str, Option<&Param>)> = params.iter().map(|(e, p)| (*e, *p, param(it, e, p))).collect();
    let has_key = |p: Option<&Param>| p.is_some_and(|p| p.keyframes.iter().any(|k| k.time == mt));
    let all = !ps.is_empty() && ps.iter().all(|x| has_key(x.2));
    let prev = ps.iter().filter_map(|x| x.2.filter(|p| p.is_animated()).and_then(|p| p.prev_keyframe(mt))).max();
    let next = ps.iter().filter_map(|x| x.2.filter(|p| p.is_animated()).and_then(|p| p.next_keyframe(mt))).min();
    for (d, target, name, tip) in [(-1.0f32, prev, "prev", tl!("Go to previous keyframe")), (1.0, next, "next", tl!("Go to next keyframe"))] {
        let r = Rect::from_center_size(c + vec2(d * 17.0, 0.0), vec2(14.0, 22.0));
        let resp = ui.interact(r, egui::Id::unique(("props-nav", auto, name)), if target.is_some() { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, target.is_some(), tip));
        app.auto.add_response(&format!("{auto}.{name}"), &resp, tip);
        let col = if target.is_none() {
            t.text_faint
        } else if resp.hovered() {
            t.text
        } else {
            t.text_dim
        };
        let m = r.center();
        // ‹ on the left (d = -1), › on the right: the point faces away from the diamond
        ui.painter().line_segment([m + vec2(-2.5 * d, -5.0), m + vec2(2.5 * d, 0.0)], Stroke::new(1.5, col));
        ui.painter().line_segment([m + vec2(2.5 * d, 0.0), m + vec2(-2.5 * d, 5.0)], Stroke::new(1.5, col));
        if resp.on_hover_text(tip).clicked()
            && let Some(k) = target
        {
            let offset = if it.reverse { it.source_out() - k - Tick(1) } else { k - it.source_in };
            let at = it.start + Tick((offset.0 as f64 / it.speed.abs().max(1e-6)).round() as i64);
            actions.push(("playhead.set".into(), json!({"time": at.0})));
        }
    }
    let r = Rect::from_center_size(c, vec2(18.0, 18.0));
    let tip = if all { tl!("Remove keyframe") } else { tl!("Add keyframe") };
    let resp = ui.interact(r, egui::Id::unique(("props-nav", auto, "key")), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, all, tip));
    app.auto.add_response(auto, &resp, tip);
    let s = 5.5;
    let diamond = vec![c + vec2(0.0, -s), c + vec2(s, 0.0), c + vec2(0.0, s), c + vec2(-s, 0.0)];
    if all {
        ui.painter().add(egui::Shape::convex_polygon(diamond, t.text, Stroke::new(1.0, t.text)));
    } else {
        ui.painter().add(egui::Shape::closed_line(diamond, Stroke::new(1.4, if resp.hovered() { t.text } else { t.text_dim })));
    }
    crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
    if resp.on_hover_text(tip).clicked() {
        for (effect, p, prm) in ps {
            // effects.addKeyframe adds one at the playhead, or removes the one there
            if all || !has_key(prm) {
                if it.effect(effect).is_none() {
                    actions.push(("effects.apply".into(), json!({"clips": [clip.0], "effect": effect})));
                }
                actions.push(("effects.addKeyframe".into(), json!({"clip": clip.0, "effect": effect, "param": p})));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Text

/// The clip's first text layer: (its number among the clip's graphic layers, its effect index).
fn text_layer(it: &TrackItem) -> Option<(usize, usize)> {
    it.effects
        .iter()
        .enumerate()
        .filter(|(_, e)| filmcraft_project::graphic::is_layer(e))
        .enumerate()
        .find(|(_, (_, e))| e.effect == filmcraft_project::graphic::TEXT_LAYER)
        .map(|(n, (i, _))| (n, i))
}

/// A text layer's box in the frame at media time `mt`, as the render lays it out.
fn layer_bounds(app: &FilmcraftApp, it: &TrackItem, effect: &str, mt: Tick) -> Option<((f64, f64), (f64, f64))> {
    let q = app.session.active_sequence()?;
    let n = it.effects.iter().filter(|e| filmcraft_project::graphic::is_layer(e)).position(|e| e.effect == effect)?;
    let gt = filmcraft_render::graphic_clip::graphic_time(it, mt).0;
    let specs = filmcraft_render::graphic_clip::graphic_specs(&it.effects, gt, (q.settings.width, q.settings.height));
    let b = filmcraft_render::graphic_clip::layer_bounds(specs.get(n)?);
    b.iter().all(|v| v.is_finite()).then_some(((b[0], b[1]), (b[2], b[3])))
}

/// `graphics.set` on the clip's text layer `layer`.
fn set_text(actions: &mut Actions, clip: ClipId, layer: usize, props: Value) {
    actions.push(("graphics.set".into(), json!({"clip": clip.0, "layer": layer, "props": props})));
}

fn text_value(it: &TrackItem, eidx: usize, p: &str, mt: Tick) -> Option<filmcraft_project::ParamValue> {
    let e = it.effects.get(eidx)?;
    let t = filmcraft_render::graphic_clip::graphic_time(it, mt).0;
    e.param(p).map(|x| x.value_at(t)).or_else(|| e.def().and_then(|d| d.param(p)).map(|d| d.default.clone()))
}

fn text_bool(it: &TrackItem, eidx: usize, p: &str, mt: Tick) -> bool {
    text_value(it, eidx, p, mt).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn text_f64(it: &TrackItem, eidx: usize, p: &str, mt: Tick) -> f64 {
    text_value(it, eidx, p, mt).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

fn text_color(it: &TrackItem, eidx: usize, p: &str, mt: Tick) -> Color32 {
    match text_value(it, eidx, p, mt) {
        Some(filmcraft_project::ParamValue::Color(c)) => {
            let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
            Color32::from_rgba_unmultiplied(b(c[0]), b(c[1]), b(c[2]), b(c[3]))
        }
        _ => Color32::WHITE,
    }
}

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// The Text tab: the words, then their look (font, size, style, case, colour, spacing,
/// alignment, ready-made styles), then the layer's Transform and Blend, Stroke, Background and
/// Shadow sections.
fn text_tab(app: &mut FilmcraftApp, ui: &mut egui::Ui, clip: ClipId, it: &TrackItem, (layer, eidx): (usize, usize), actions: &mut Actions) {
    let t = app.tokens;
    let mt = media_time(app, it);
    let kind = filmcraft_project::graphic::TEXT_LAYER;
    // ---- the words: typed into the box, kept as the layer's text while typing
    ui.add_space(4.0);
    let now = match text_value(it, eidx, "text", mt) {
        Some(filmcraft_project::ParamValue::Text(s)) => s,
        _ => String::new(),
    };
    let draft_id = egui::Id::unique(("simple-props-text", clip.0, eidx));
    let mut draft: String = ui.ctx().data(|d| d.get_temp(draft_id)).unwrap_or_else(|| now.clone());
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
    let boxr = Rect::from_min_max(pos2(r.min.x + PAD, r.min.y), pos2(r.max.x - PAD, r.max.y));
    ui.painter().rect_filled(boxr, 6.0, t.field_bg);
    let mut tui = ui.new_child(egui::UiBuilder::new().max_rect(boxr.shrink(10.0)));
    let edit = tui.add_sized(
        boxr.shrink(10.0).size(),
        egui::TextEdit::multiline(&mut draft).frame(egui::Frame::NONE).font(Tokens::ui(13.5)).hint_text(tl!("Type your text")).id(draft_id.with("edit")),
    );
    let edit = crate::widgets::accessible_name(edit, tl!("Text"));
    app.auto.add_response("props.text.value", &edit, tl!("Text"));
    if edit.changed() && draft != now {
        actions.push(("graphics.set".into(), json!({"clip": clip.0, "layer": layer, "props": {"text": draft.clone()}, "merge": true})));
    }
    if edit.has_focus() {
        ui.ctx().data_mut(|d| d.insert_temp(draft_id, draft));
    } else {
        ui.ctx().data_mut(|d| d.remove::<String>(draft_id));
    }
    ui.add_space(8.0);
    text_font_size(app, ui, clip, it, (layer, eidx), actions);
    text_style_case(app, ui, clip, it, (layer, eidx), &now, actions);
    text_colour_spacing(app, ui, clip, it, (layer, eidx), actions);
    text_presets(app, ui, clip, layer, actions);
    // ---- the layer's place and look
    transform_section(app, ui, clip, it, kind, actions);
    let keyed = |p: &'static str| [(kind, p)];
    let op = keyed("opacity");
    if section(app, ui, "textBlend", tl!("Blend"), None, Reset::Params(clip, kind, &["opacity"]), Some((clip, it, mt, &op[..])), actions) {
        label_line(ui, tl!("Opacity"), &t);
        if let Some(v) = slider_row(
            app,
            ui,
            "textOpacity",
            tl!("Opacity"),
            text_f64(it, eidx, "opacity", mt),
            (0.0, 100.0),
            (0.0, 100.0),
            0,
            "%",
            0.5,
            Some((clip, it, mt, kind, "opacity")),
            actions,
        ) {
            set_text(actions, clip, layer, json!({"opacity": v}));
        }
    }
    // Stroke, Background and Shadow: a box turns each on; its colour and its amount
    for (key, name, on_p, color_p, amount_p, amount_name, shown, suffix) in [
        ("stroke", tl!("Stroke"), "stroke", "stroke_color", "stroke_width", tl!("Width"), (0.0, 60.0), ""),
        ("background", tl!("Background"), "background", "background_color", "background_opacity", tl!("Opacity"), (0.0, 100.0), "%"),
        ("shadow", tl!("Shadow"), "shadow", "shadow_color", "shadow_blur", tl!("Blur"), (0.0, 200.0), ""),
    ] {
        let on = text_bool(it, eidx, on_p, mt);
        let params = [(kind, color_p), (kind, amount_p)];
        let toggle = Some((on, None));
        let reset: &[&str] = match key {
            "stroke" => &["stroke_color", "stroke_width"],
            "background" => &["background_color", "background_opacity"],
            _ => &["shadow_color", "shadow_blur"],
        };
        let open = section(app, ui, key, name, toggle, Reset::Params(clip, kind, reset), Some((clip, it, mt, &params[..])), actions);
        // the section's box: `section` reports the click through its automation id; flip it here
        if ui.ctx().data_mut(|d| d.remove_temp::<bool>(egui::Id::unique(("props-section-toggled", key)))).is_some() {
            set_text(actions, clip, layer, json!({on_p: !on}));
        }
        if open && on {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
            ui.painter().text(pos2(r.min.x + PAD, r.center().y), Align2::LEFT_CENTER, tl!("Colour"), Tokens::ui(13.0), t.text);
            let c = text_color(it, eidx, color_p, mt);
            if let Some(c) = colour_button(
                app,
                ui,
                Rect::from_min_size(pos2(r.min.x + 120.0, r.center().y - 15.0), vec2(120.0, 30.0)),
                c,
                &format!("props.{key}.color"),
                name,
            ) {
                set_text(actions, clip, layer, json!({color_p: hex(c)}));
            }
            row_nav(app, ui, r, clip, it, mt, &[(kind, color_p)], &format!("{key}Color"), actions);
            label_line(ui, amount_name, &t);
            let v = text_f64(it, eidx, amount_p, mt);
            if let Some(v) = slider_row(
                app,
                ui,
                &format!("{key}Amount"),
                amount_name,
                v,
                shown,
                (0.0, 1000.0),
                0,
                suffix,
                0.5,
                Some((clip, it, mt, kind, amount_p)),
                actions,
            ) {
                set_text(actions, clip, layer, json!({amount_p: v}));
            }
        }
    }
}

/// Font and size rows.
fn text_font_size(app: &mut FilmcraftApp, ui: &mut egui::Ui, clip: ClipId, it: &TrackItem, (layer, eidx): (usize, usize), actions: &mut Actions) {
    let t = app.tokens;
    let mt = media_time(app, it);
    let kind = filmcraft_project::graphic::TEXT_LAYER;
    // ---- font
    let font = match text_value(it, eidx, "font", mt) {
        Some(filmcraft_project::ParamValue::Text(s)) => s,
        _ => "Inter".into(),
    };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    ui.painter().text(pos2(r.min.x + PAD, r.center().y), Align2::LEFT_CENTER, tl!("Font"), Tokens::ui(13.0), t.text);
    let fr = Rect::from_min_max(pos2(r.min.x + 120.0, r.center().y - 15.0), pos2(r.max.x - PAD, r.center().y + 15.0));
    let fresp = crate::widgets::dropdown_text(ui, fr, &font, &t, egui::Id::unique("props-font"));
    let fname = tl!("Font");
    fresp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, format!("{fname}: {font}")));
    app.auto.add_response("props.font", &fresp, fname);
    egui::Popup::menu(&fresp).show(|ui| {
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (family, _) in filmcraft_text::fonts::families() {
                if ui.selectable_label(family == font, &family).clicked() && family != font {
                    set_text(actions, clip, layer, json!({"font": family, "font_style": "Regular"}));
                }
            }
        });
    });
    // ---- size
    label_line(ui, tl!("Font size"), &t);
    let size = text_f64(it, eidx, "size", mt);
    if let Some(v) =
        slider_row(app, ui, "fontSize", tl!("Font size"), size, (6.0, 400.0), (1.0, 2000.0), 0, "", 0.5, Some((clip, it, mt, kind, "size")), actions)
    {
        set_text(actions, clip, layer, json!({"size": v.max(1.0)}));
    }
}

/// Bold, underline, italic and case rows (`now`: the layer's text).
fn text_style_case(app: &mut FilmcraftApp, ui: &mut egui::Ui, clip: ClipId, it: &TrackItem, (layer, eidx): (usize, usize), now: &str, actions: &mut Actions) {
    let t = app.tokens;
    let mt = media_time(app, it);
    // ---- style: bold, underline, italic
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    ui.painter().text(pos2(r.min.x + PAD, r.center().y), Align2::LEFT_CENTER, tl!("Style"), Tokens::ui(13.0), t.text);
    for (i, (p, letter, name)) in
        [("faux_bold", "B", tl!("Bold")), ("underline", "U", tl!("Underline")), ("faux_italic", "I", tl!("Italic"))].into_iter().enumerate()
    {
        let on = text_bool(it, eidx, p, mt);
        let b = Rect::from_min_size(pos2(r.min.x + 120.0 + i as f32 * 44.0, r.center().y - 15.0), vec2(36.0, 30.0));
        if toggle_button(app, ui, b, letter, on, &format!("props.{p}"), name) {
            set_text(actions, clip, layer, json!({p: !on}));
        }
    }
    // ---- case: all capitals, all small letters, a capital at each word
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    ui.painter().text(pos2(r.min.x + PAD, r.center().y), Align2::LEFT_CENTER, tl!("Case"), Tokens::ui(13.0), t.text);
    let caps = text_value(it, eidx, "caps", mt).and_then(|v| v.as_f64()).unwrap_or(0.0) as u32;
    for (i, (key, letters, name)) in
        [("upper", "TT", tl!("All capitals")), ("lower", "tt", tl!("All small letters")), ("title", "Tt", tl!("Capital at each word"))].into_iter().enumerate()
    {
        let on = key == "upper" && caps == 1;
        let b = Rect::from_min_size(pos2(r.min.x + 120.0 + i as f32 * 44.0, r.center().y - 15.0), vec2(40.0, 30.0));
        if toggle_button(app, ui, b, letters, on, &format!("props.case.{key}"), name) {
            match key {
                "upper" => set_text(actions, clip, layer, json!({"caps": if on { "normal" } else { "all caps" }})),
                "lower" => set_text(actions, clip, layer, json!({"caps": "normal", "text": now.to_lowercase()})),
                _ => set_text(actions, clip, layer, json!({"caps": "normal", "text": title_case(now)})),
            }
        }
    }
}

/// Colour, spacing and alignment rows.
fn text_colour_spacing(app: &mut FilmcraftApp, ui: &mut egui::Ui, clip: ClipId, it: &TrackItem, (layer, eidx): (usize, usize), actions: &mut Actions) {
    let t = app.tokens;
    let mt = media_time(app, it);
    let kind = filmcraft_project::graphic::TEXT_LAYER;
    // ---- colour
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    ui.painter().text(pos2(r.min.x + PAD, r.center().y), Align2::LEFT_CENTER, tl!("Colour"), Tokens::ui(13.0), t.text);
    let fill = text_color(it, eidx, "fill_color", mt);
    if let Some(c) =
        colour_button(app, ui, Rect::from_min_size(pos2(r.min.x + 120.0, r.center().y - 15.0), vec2(120.0, 30.0)), fill, "props.fillColor", tl!("Colour"))
    {
        set_text(actions, clip, layer, json!({"fill_color": hex(c)}));
    }
    row_nav(app, ui, r, clip, it, mt, &[(kind, "fill_color")], "fillColor", actions);
    // ---- spacing between letters and between lines
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    ui.painter().text(pos2(r.min.x + PAD, r.center().y), Align2::LEFT_CENTER, tl!("Letters"), Tokens::ui(13.0), t.text);
    let lb = Rect::from_min_size(pos2(r.min.x + 80.0, r.center().y - 15.0), vec2(BOX_W - 10.0, 30.0));
    if let Some(v) = value_box(app, ui, lb, "tracking", tl!("Letter spacing"), text_f64(it, eidx, "tracking", mt), (-1000.0, 10_000.0), 0, "", 1.0, None) {
        set_text(actions, clip, layer, json!({"tracking": v}));
    }
    let lx = lb.max.x + STEP_W + 18.0;
    ui.painter().text(pos2(lx, r.center().y), Align2::LEFT_CENTER, tl!("Lines"), Tokens::ui(13.0), t.text);
    let nb = Rect::from_min_size(pos2(lx + 50.0, r.center().y - 15.0), vec2(BOX_W - 10.0, 30.0));
    if let Some(v) = value_box(app, ui, nb, "leading", tl!("Line spacing"), text_f64(it, eidx, "leading", mt), (-5000.0, 5000.0), 0, "", 1.0, None) {
        set_text(actions, clip, layer, json!({"leading": v}));
    }
    // ---- alignment of the lines
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    ui.painter().text(pos2(r.min.x + PAD, r.center().y), Align2::LEFT_CENTER, tl!("Alignment"), Tokens::ui(13.0), t.text);
    let align = text_value(it, eidx, "align", mt).and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
    let bar = Rect::from_min_size(pos2(r.min.x + 120.0, r.center().y - 15.0), vec2(4.0 * 36.0 + 4.0, 30.0));
    ui.painter().rect_filled(bar, 4.0, t.field_bg);
    for (i, (key, name)) in
        [("left", tl!("Align text left")), ("center", tl!("Centre text")), ("right", tl!("Align text right")), ("justify", tl!("Justify text"))]
            .into_iter()
            .enumerate()
    {
        let b = Rect::from_min_size(pos2(bar.min.x + 2.0 + i as f32 * 36.0, bar.min.y + 1.0), vec2(34.0, 28.0));
        let resp = ui.interact(b, egui::Id::unique(("props-text-align", key)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, align == i, name));
        app.auto.add_response(&format!("props.align.text.{key}"), &resp, name);
        if align == i {
            ui.painter().rect_filled(b, 3.0, t.hover);
        } else if resp.hovered() {
            ui.painter().rect_filled(b, 3.0, t.hover.gamma_multiply(0.6));
        }
        let col = if align == i { t.text } else { t.text_dim };
        for (k, w) in [10.0f32, 6.0, 10.0, 7.0].into_iter().enumerate() {
            let w = if key == "justify" { 12.0 } else { w + 2.0 };
            let y = b.min.y + 8.0 + k as f32 * 4.0;
            let (x0, x1) = match key {
                "left" => (b.center().x - 6.0, b.center().x - 6.0 + w),
                "right" => (b.center().x + 6.0 - w, b.center().x + 6.0),
                _ => (b.center().x - w / 2.0, b.center().x + w / 2.0),
            };
            ui.painter().line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(1.4, col));
        }
        crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
        if resp.on_hover_text(name).clicked() && align != i {
            set_text(actions, clip, layer, json!({"align": key}));
        }
    }
}

/// The grid of ready-made looks.
fn text_presets(app: &mut FilmcraftApp, ui: &mut egui::Ui, clip: ClipId, layer: usize, actions: &mut Actions) {
    let t = app.tokens;
    // ---- ready-made styles: "Aa" in each style's colours; a click puts that look on the text
    ui.add_space(4.0);
    label_line(ui, tl!("Ready-made styles"), &t);
    let styles = crate::simple_lib::text_styles();
    let cols = ((ui.available_width() - 2.0 * PAD) / 52.0).floor().max(1.0) as usize;
    let rows = styles.len().div_ceil(cols);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * 52.0 + 6.0), Sense::hover());
    for (i, (id, label, fill, outline, background, props)) in styles.into_iter().enumerate() {
        let b = Rect::from_min_size(pos2(r.min.x + PAD + (i % cols) as f32 * 52.0, r.min.y + 4.0 + (i / cols) as f32 * 52.0), vec2(46.0, 46.0));
        let resp = ui.interact(b, egui::Id::unique(("props-text-style", id)), Sense::click());
        let name = crate::i18n::t(label);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        app.auto.add_response(&format!("props.textStyle.{id}"), &resp, name);
        ui.painter().rect_filled(b, 8.0, if resp.hovered() { t.hover } else { t.field_bg });
        if let Some(bg) = background {
            ui.painter().rect_filled(Rect::from_center_size(b.center(), vec2(32.0, 22.0)), 4.0, bg);
        }
        let font = Tokens::semibold(18.0);
        if let Some(o) = outline {
            for d in [vec2(-1.2, 0.0), vec2(1.2, 0.0), vec2(0.0, -1.2), vec2(0.0, 1.2)] {
                ui.painter().text(b.center() + d, Align2::CENTER_CENTER, "Aa", font.clone(), o);
            }
        }
        ui.painter().text(b.center(), Align2::CENTER_CENTER, "Aa", font, fill);
        crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
        if resp.on_hover_text(name).clicked() {
            // the plain look first, so one style's outline doesn't stay under the next
            let mut all = json!({"faux_bold": false, "font_style": "Regular", "fill_color": "#ffffff", "stroke": false, "background": false, "shadow": false});
            if let (Some(o), Some(p)) = (all.as_object_mut(), props.as_object()) {
                for (k, v) in p {
                    o.insert(k.clone(), v.clone());
                }
            }
            set_text(actions, clip, layer, all);
        }
    }
}

/// "the cat sat" → "The Cat Sat".
fn title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for ch in s.chars() {
        if start && ch.is_alphabetic() {
            out.extend(ch.to_uppercase());
            start = false;
        } else {
            out.extend(ch.to_lowercase());
            if ch.is_whitespace() {
                start = true;
            }
        }
    }
    out
}

/// A button showing `letters` (B, U, I, TT…), lit while `on`. Returns whether it was clicked.
fn toggle_button(app: &mut FilmcraftApp, ui: &mut egui::Ui, b: Rect, letters: &str, on: bool, id: &str, name: &str) -> bool {
    let t = app.tokens;
    let resp = ui.interact(b, egui::Id::unique(("props-toggle", id)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    app.auto.add_response(id, &resp, name);
    ui.painter().rect_filled(
        b,
        5.0,
        if on {
            t.accent.gamma_multiply(0.35)
        } else if resp.hovered() {
            t.hover
        } else {
            t.field_bg
        },
    );
    let font = match letters {
        "B" => Tokens::semibold(15.0),
        _ => Tokens::ui(14.0),
    };
    ui.painter().text(b.center(), Align2::CENTER_CENTER, letters, font, if on { t.text } else { t.text_dim });
    if letters == "U" {
        ui.painter().line_segment([b.center() + vec2(-5.0, 9.0), b.center() + vec2(5.0, 9.0)], Stroke::new(1.3, if on { t.text } else { t.text_dim }));
    }
    crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
    resp.on_hover_text(name).clicked()
}

/// A colour swatch with a ▾ that opens a colour picker. Returns the colour chosen.
fn colour_button(app: &mut FilmcraftApp, ui: &mut egui::Ui, b: Rect, c: Color32, id: &str, name: &str) -> Option<Color32> {
    let t = app.tokens;
    let resp = ui.interact(b, egui::Id::unique(("props-colour", id)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColorWell, true, format!("{name}: {}", hex(c))));
    app.auto.add_response(id, &resp, name);
    ui.painter().rect_filled(b, 4.0, t.field_bg);
    let sw = Rect::from_min_max(b.min + vec2(4.0, 4.0), pos2(b.max.x - 24.0, b.max.y - 4.0));
    ui.painter().rect_filled(sw, 2.0, c);
    let ch = pos2(b.max.x - 12.0, b.center().y);
    ui.painter().line_segment([ch + vec2(-4.0, -2.0), ch + vec2(0.0, 2.0)], Stroke::new(1.4, t.text_dim));
    ui.painter().line_segment([ch + vec2(0.0, 2.0), ch + vec2(4.0, -2.0)], Stroke::new(1.4, t.text_dim));
    crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
    let mut out = None;
    egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        let mut picked = c;
        if egui::color_picker::color_picker_color32(ui, &mut picked, egui::color_picker::Alpha::Opaque) && picked != c {
            out = Some(picked);
        }
    });
    out
}

// ---------------------------------------------------------------------------------------------
// Animation

#[derive(Clone, Copy, PartialEq, Eq)]
enum AnimKind {
    In,
    Out,
    Loop,
}

impl AnimKind {
    fn key(self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
            Self::Loop => "loop",
        }
    }
}

/// The Animation tab: In, Out or Loop, a grid of the ready-made animations of that kind (and
/// None), and how long one play lasts. A choice is `effects.animate`; changing the length plays
/// the last choice again with it.
fn animation_tab(app: &mut FilmcraftApp, ui: &mut egui::Ui, clip: ClipId, it: &TrackItem, actions: &mut Actions) {
    let t = app.tokens;
    let kind_id = egui::Id::unique("simple-props-anim-kind");
    let mut kind = ui.ctx().data(|d| d.get_temp::<AnimKind>(kind_id)).unwrap_or(AnimKind::In);
    // ---- In | Out | Loop, a segmented control
    ui.add_space(4.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let bar = Rect::from_min_max(pos2(r.min.x + PAD, r.min.y + 4.0), pos2(r.max.x - PAD, r.max.y - 4.0));
    ui.painter().rect_filled(bar, 6.0, t.field_bg);
    let kinds = [(AnimKind::In, tl!("In")), (AnimKind::Out, tl!("Out")), (AnimKind::Loop, tl!("Loop"))];
    let w = bar.width() / kinds.len() as f32;
    for (i, (k, name)) in kinds.into_iter().enumerate() {
        let b = Rect::from_min_size(pos2(bar.min.x + i as f32 * w, bar.min.y), vec2(w, bar.height())).shrink(2.0);
        let resp = ui.interact(b, egui::Id::unique(("props-anim-kind", k.key())), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, kind == k, name));
        app.auto.add_response(&format!("props.animation.{}", k.key()), &resp, name);
        if kind == k {
            ui.painter().rect_filled(b, 5.0, t.hover);
        }
        ui.painter().text(b.center(), Align2::CENTER_CENTER, name, Tokens::ui(13.0), if kind == k { t.text } else { t.text_dim });
        crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
        if resp.clicked() {
            kind = k;
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(kind_id, kind));
    // the last choice for this clip and kind, and the length of one play
    let chosen_id = egui::Id::unique(("simple-props-anim-chosen", clip.0, kind.key()));
    let len_id = egui::Id::unique(("simple-props-anim-len", kind.key()));
    let chosen: Option<String> = ui.ctx().data(|d| d.get_temp(chosen_id));
    let default_len = if kind == AnimKind::Loop { 1.0 } else { 0.5 };
    let len: f64 = ui.ctx().data(|d| d.get_temp(len_id)).unwrap_or(default_len);
    // ---- the grid
    let presets: Vec<(&str, &str)> = filmcraft_engine::animations::PRESETS
        .iter()
        .filter(|(_, _, k)| {
            *k == match kind {
                AnimKind::In => filmcraft_engine::animations::Kind::In,
                AnimKind::Out => filmcraft_engine::animations::Kind::Out,
                AnimKind::Loop => filmcraft_engine::animations::Kind::Loop,
            }
        })
        .map(|(id, name, _)| (*id, *name))
        .collect();
    let tiles: Vec<(&str, &str)> = std::iter::once(("none", "None")).chain(presets).collect();
    let tile = 64.0;
    let cols = ((ui.available_width() - 2.0 * PAD) / (tile + 10.0)).floor().max(1.0) as usize;
    let rows = tiles.len().div_ceil(cols);
    ui.add_space(6.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (tile + 30.0)), Sense::hover());
    let mut pick: Option<&str> = None;
    for (i, (id, name)) in tiles.iter().enumerate() {
        let b = Rect::from_min_size(pos2(r.min.x + PAD + (i % cols) as f32 * (tile + 10.0), r.min.y + (i / cols) as f32 * (tile + 30.0)), vec2(tile, tile));
        let name = crate::i18n::t(name);
        let on = chosen.as_deref() == Some(*id) || (chosen.is_none() && *id == "none");
        let resp = ui.interact(b, egui::Id::unique(("props-anim", kind.key(), *id)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
        app.auto.add_response(&format!("props.animation.{}.{id}", kind.key()), &resp, name);
        ui.painter().rect_filled(b, 8.0, if resp.hovered() { t.hover } else { t.field_bg });
        if on {
            ui.painter().rect_stroke(b, 8.0, Stroke::new(2.0, t.accent), StrokeKind::Inside);
        }
        paint_animation(ui.painter(), b.shrink(14.0), id, t.text_dim, t.text);
        let label = ui.painter().layout(name.to_string(), Tokens::ui(11.5), if on { t.text } else { t.text_dim }, tile + 8.0);
        ui.painter().galley(pos2(b.center().x - label.size().x / 2.0, b.max.y + 4.0), label, t.text);
        crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
        if resp.on_hover_text(name).clicked() {
            pick = Some(id);
        }
    }
    // ---- how long one play lasts
    label_line(ui, tl!("Duration"), &t);
    let most = (it.duration.seconds()).clamp(0.2, 10.0);
    let new_len = slider_row(app, ui, "animationDuration", tl!("Duration"), len, (0.1, most), (0.1, most), 1, "s", 0.05, None, actions);
    if let Some(v) = new_len {
        ui.ctx().data_mut(|d| d.insert_temp(len_id, v));
    }
    let run = pick.map(str::to_string).or_else(|| new_len.and(chosen.clone()));
    if let Some(id) = run {
        let seconds = new_len.unwrap_or(len);
        actions.push(("effects.animate".into(), json!({"clip": clip.0, "kind": kind.key(), "preset": id, "seconds": seconds})));
        ui.ctx().data_mut(|d| {
            if id == "none" {
                d.remove::<String>(chosen_id);
            } else {
                d.insert_temp(chosen_id, id);
            }
        });
    }
}

/// A tile's drawing for animation `id` in `r`: a frame for the picture (dim where it starts,
/// bright where it ends) and a mark for how it moves.
fn paint_animation(p: &egui::Painter, r: Rect, id: &str, dim: Color32, fg: Color32) {
    let c = r.center();
    let line = |a: Pos2, b: Pos2| {
        p.line_segment([a, b], Stroke::new(1.6, fg));
    };
    let frame = |rect: Rect, col: Color32| {
        p.rect_stroke(rect, 3.0, Stroke::new(1.6, col), StrokeKind::Middle);
    };
    let full = Rect::from_center_size(c, vec2(r.width() * 0.7, r.height() * 0.55));
    // the newer animations share the drawing of the one they move like
    let id = match id {
        "flickerIn" | "strobe" => "fade",
        "zoomPunch" | "bounceIn" | "heartbeat" | "jelly" | "beatZoom" => "pop",
        "dropIn" | "hop" => "slideDown",
        "riseUp" => "slideUp",
        "bounceLeft" | "rollIn" => "slideLeft",
        "bounceRight" => "slideRight",
        "swingIn" | "tiltIn" | "wiggle" => "swing",
        "turn" => "spin",
        "shake" | "orbit" => "float",
        other => other,
    };
    let arrow = |from: Pos2, to: Pos2| {
        line(from, to);
        let d = (to - from).normalized();
        let n = vec2(-d.y, d.x);
        line(to, to - d * 5.0 + n * 4.0);
        line(to, to - d * 5.0 - n * 4.0);
    };
    match id {
        "none" => {
            p.circle_stroke(c, r.width() * 0.36, Stroke::new(1.8, fg));
            line(c + vec2(-r.width() * 0.25, r.width() * 0.25), c + vec2(r.width() * 0.25, -r.width() * 0.25));
        }
        "fade" | "blink" => {
            p.rect_filled(full, 3.0, fg.gamma_multiply(0.25));
            p.rect_filled(Rect::from_min_max(full.min, pos2(full.center().x, full.max.y)), 3.0, fg.gamma_multiply(0.6));
            frame(full, fg);
        }
        "zoomIn" | "pulse" | "pop" => {
            frame(full.shrink2(full.size() * 0.3), dim);
            frame(full, fg);
            if id == "pop" {
                for k in 0..8 {
                    let a = k as f32 * std::f32::consts::FRAC_PI_4;
                    let d = vec2(a.cos(), a.sin());
                    line(c + d * (full.width() * 0.62), c + d * (full.width() * 0.72));
                }
            }
        }
        "zoomOut" => {
            frame(full.expand2(full.size() * 0.2), dim);
            frame(full.shrink2(full.size() * 0.15), fg);
        }
        "slideLeft" | "slideRight" | "slideUp" | "slideDown" => {
            let small = Rect::from_center_size(c, full.size() * 0.6);
            frame(small, fg);
            let d = match id {
                "slideLeft" => vec2(-1.0, 0.0),
                "slideRight" => vec2(1.0, 0.0),
                "slideUp" => vec2(0.0, 1.0),
                _ => vec2(0.0, -1.0),
            };
            // where it comes from, and the way it goes
            let reach = r.width() * 0.48;
            arrow(c + d * reach, c + d * (reach * 0.55));
        }
        "spin" | "swing" => {
            let small = Rect::from_center_size(c, full.size() * 0.55);
            frame(small, fg);
            let rad = r.width() * 0.42;
            let (a0, a1) = if id == "spin" { (-2.6f32, 0.6f32) } else { (-2.3f32, -0.8f32) };
            let pts: Vec<Pos2> = (0..=16)
                .map(|k| {
                    let a = a0 + (a1 - a0) * k as f32 / 16.0;
                    c + vec2(a.cos(), a.sin()) * rad
                })
                .collect();
            p.add(egui::Shape::line(pts.clone(), Stroke::new(1.6, fg)));
            if let (Some(a), Some(b)) = (pts.get(pts.len() - 2), pts.last()) {
                arrow(*a, *b);
            }
        }
        "float" => {
            let small = Rect::from_center_size(c - vec2(0.0, 4.0), full.size() * 0.6);
            frame(small, fg);
            let pts: Vec<Pos2> = (0..=20)
                .map(|k| {
                    let x = r.min.x + r.width() * k as f32 / 20.0;
                    pos2(x, r.max.y - 4.0 + (k as f32 * 0.9).sin() * 3.0)
                })
                .collect();
            p.add(egui::Shape::line(pts, Stroke::new(1.4, dim)));
        }
        _ => {
            frame(full, fg);
        }
    }
}
