//! The Simple workspace's library and timeline toolbar.
//!
//! The library is the left panel: a row of category tabs (media, audio, text, shapes, effects,
//! transitions, captions, colour) over what the chosen one holds. Effects and transitions are a
//! grid of pictures, each showing what it does (a transition plays while the pointer is on it);
//! text styles and shapes are tiles to click (added at the playhead, in the middle of the
//! picture) or to drag onto the Program monitor (added where they are dropped) or the Timeline
//! (added on that track at that time). The toolbar over the Timeline has undo, redo, split,
//! delete, duplicate and zoom.
//!
//! Everything goes through engine commands (`graphics.newText`, `graphics.newShape`,
//! `graphics.set`, `effects.apply` with starting values…). Automation ids: `simple.tab.<id>`,
//! `simple.effect.<id>`, `simple.text.<id>`, `simple.shape.<id>`, `simple.addText`,
//! `simple.import`, `simple.toolbar.<command>`.

use egui::{Align2, Color32, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use filmcraft_project::{EffectDef, EffectKind};
use filmcraft_time::Tick;
use serde_json::{Value, json};

use crate::FilmcraftApp;
use crate::icons::{self, Icon};
use crate::theme::Tokens;

/// Height of the category tabs.
const TAB_H: f32 = 54.0;
/// Height of the timeline toolbar.
pub const TOOLBAR_H: f32 = 34.0;
/// A grid tile: its picture and the label under it.
const TILE_W: f32 = 112.0;
const PIC_H: f32 = 63.0;
const LABEL_H: f32 = 30.0;
const GAP: f32 = 8.0;
/// The prefix of a tile dragged out of the library (`simple:text:<style>`, `simple:shape:<id>`).
const DRAG_PREFIX: &str = "simple:";

/// (id, label, icon). The label is the English source text, translated where drawn.
const CATEGORIES: [(&str, &str, Icon); 10] = [
    ("media", "Media", Icon::Film),
    ("audio", "Audio", Icon::Audio),
    ("text", "Text", Icon::Type),
    ("stickers", "Stickers", Icon::Star),
    ("shapes", "Shapes", Icon::Square),
    ("effects", "Effects", Icon::Fx),
    ("transitions", "Transitions", Icon::Slide),
    ("filters", "Filters", Icon::Sparkle),
    ("captions", "Captions", Icon::Captions),
    ("color", "Color", Icon::Adjust),
];

/// A text style: (id, label, sample fill, sample outline, sample background, font size, props).
struct TextStyle {
    id: &'static str,
    label: &'static str,
    fill: Color32,
    outline: Option<Color32>,
    background: Option<Color32>,
    size: f64,
    props: fn() -> Value,
}

/// The text styles, for the Properties panel's preset grid: (id, label, fill, outline, background,
/// the properties that make the style).
pub(crate) fn text_styles() -> Vec<(&'static str, &'static str, Color32, Option<Color32>, Option<Color32>, Value)> {
    TEXT_STYLES.iter().map(|s| (s.id, s.label, s.fill, s.outline, s.background, (s.props)())).collect()
}

const TEXT_STYLES: [TextStyle; 6] = [
    TextStyle { id: "plain", label: "Plain", fill: Color32::WHITE, outline: None, background: None, size: 90.0, props: || json!({}) },
    TextStyle {
        id: "title",
        label: "Title",
        fill: Color32::WHITE,
        outline: None,
        background: None,
        size: 150.0,
        props: || json!({"font_style": "Bold", "shadow": true, "shadow_opacity": 60.0}),
    },
    TextStyle {
        id: "highlight",
        label: "Highlight",
        fill: Color32::from_rgb(0xff, 0xd4, 0x00),
        outline: Some(Color32::BLACK),
        background: None,
        size: 110.0,
        props: || json!({"font_style": "Bold", "fill_color": "#ffd400", "stroke": true, "stroke_color": "#000000", "stroke_width": 8.0}),
    },
    TextStyle {
        id: "label",
        label: "Label",
        fill: Color32::WHITE,
        outline: None,
        background: Some(Color32::from_rgb(0xd7, 0x26, 0x3d)),
        size: 90.0,
        props: || json!({"font_style": "Bold", "background": true, "background_color": "#d7263d", "background_opacity": 100.0, "background_radius": 40.0, "background_size": 30.0}),
    },
    TextStyle {
        id: "outline",
        label: "Outline",
        fill: Color32::WHITE,
        outline: Some(Color32::from_rgb(0x1e, 0x6f, 0xff)),
        background: None,
        size: 110.0,
        props: || json!({"font_style": "Bold", "stroke": true, "stroke_color": "#1e6fff", "stroke_width": 10.0}),
    },
    TextStyle {
        id: "dark",
        label: "Dark box",
        fill: Color32::WHITE,
        outline: None,
        background: Some(Color32::from_rgb(0x10, 0x10, 0x10)),
        size: 80.0,
        props: || json!({"background": true, "background_color": "#101010", "background_opacity": 75.0, "background_size": 24.0}),
    },
];

/// A shape: (id, label, the `graphics.newShape` shape, size, fill, polygon sides, corner radius).
struct Shape {
    id: &'static str,
    label: &'static str,
    shape: &'static str,
    size: [f64; 2],
    fill: Color32,
    sides: Option<f64>,
    radius: Option<f64>,
}

const SHAPES: [Shape; 7] = [
    Shape {
        id: "rectangle",
        label: "Rectangle",
        shape: "rectangle",
        size: [500.0, 280.0],
        fill: Color32::from_rgb(0x2f, 0x80, 0xed),
        sides: None,
        radius: None,
    },
    Shape {
        id: "rounded",
        label: "Rounded Rectangle",
        shape: "rectangle",
        size: [500.0, 280.0],
        fill: Color32::from_rgb(0x9b, 0x51, 0xe0),
        sides: None,
        radius: Some(60.0),
    },
    Shape { id: "circle", label: "Circle", shape: "ellipse", size: [320.0, 320.0], fill: Color32::from_rgb(0xf2, 0xc9, 0x4c), sides: None, radius: None },
    Shape { id: "ellipse", label: "Ellipse", shape: "ellipse", size: [500.0, 260.0], fill: Color32::from_rgb(0x27, 0xae, 0x60), sides: None, radius: None },
    Shape {
        id: "triangle",
        label: "Triangle",
        shape: "polygon",
        size: [360.0, 360.0],
        fill: Color32::from_rgb(0xeb, 0x57, 0x57),
        sides: Some(3.0),
        radius: None,
    },
    Shape {
        id: "pentagon",
        label: "Pentagon",
        shape: "polygon",
        size: [340.0, 340.0],
        fill: Color32::from_rgb(0xf2, 0x99, 0x4a),
        sides: Some(5.0),
        radius: None,
    },
    Shape { id: "line", label: "Line", shape: "rectangle", size: [800.0, 16.0], fill: Color32::WHITE, sides: None, radius: None },
];

/// A sticker: a drawn outline with a bright fill and a white edge (or a dark one on white).
struct Sticker {
    id: &'static str,
    label: &'static str,
    fill: Color32,
    edge: Color32,
    /// The outline, in a box from -1 to 1, y down.
    points: fn() -> Vec<[f32; 2]>,
}

fn star() -> Vec<[f32; 2]> {
    (0..10)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let r = if i % 2 == 0 { 1.0 } else { 0.45 };
            [a.cos() * r, a.sin() * r + 0.05]
        })
        .collect()
}

fn heart() -> Vec<[f32; 2]> {
    (0..48)
        .map(|i| {
            let t = i as f32 / 48.0 * std::f32::consts::TAU;
            let x = 16.0 * t.sin().powi(3);
            let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
            [x / 17.0, -y / 17.0 + 0.1]
        })
        .collect()
}

fn arrow() -> Vec<[f32; 2]> {
    vec![[-1.0, -0.3], [0.2, -0.3], [0.2, -0.75], [1.0, 0.0], [0.2, 0.75], [0.2, 0.3], [-1.0, 0.3]]
}

fn bubble() -> Vec<[f32; 2]> {
    // a rounded box with a tail at the bottom left
    let (w, h, r) = (1.0f32, 0.62f32, 0.3f32);
    let mut pts = Vec::new();
    let corner = |cx: f32, cy: f32, a0: f32, pts: &mut Vec<[f32; 2]>| {
        for k in 0..=6 {
            let a = a0 + k as f32 / 6.0 * std::f32::consts::FRAC_PI_2;
            pts.push([cx + a.cos() * r, cy + a.sin() * r]);
        }
    };
    let top = -h - 0.1;
    corner(w - r, top + r, -std::f32::consts::FRAC_PI_2, &mut pts);
    corner(w - r, h - 0.1 - r, 0.0, &mut pts);
    pts.extend([[-0.25, h - 0.1], [-0.6, 1.0], [-0.55, h - 0.1]]);
    corner(-w + r, h - 0.1 - r, std::f32::consts::FRAC_PI_2, &mut pts);
    corner(-w + r, top + r, std::f32::consts::PI, &mut pts);
    pts
}

fn bolt() -> Vec<[f32; 2]> {
    vec![[0.15, -1.0], [-0.55, 0.1], [-0.05, 0.1], [-0.25, 1.0], [0.55, -0.15], [0.05, -0.15], [0.35, -1.0]]
}

fn check() -> Vec<[f32; 2]> {
    vec![[-1.0, 0.05], [-0.7, -0.25], [-0.3, 0.2], [0.75, -0.85], [1.0, -0.55], [-0.3, 0.8]]
}

fn plus() -> Vec<[f32; 2]> {
    let (a, b) = (0.3, 1.0);
    vec![[-a, -b], [a, -b], [a, -a], [b, -a], [b, a], [a, a], [a, b], [-a, b], [-a, a], [-b, a], [-b, -a], [-a, -a]]
}

fn sparkle() -> Vec<[f32; 2]> {
    (0..8)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::FRAC_PI_4;
            let r = if i % 2 == 0 { 1.0 } else { 0.22 };
            [a.cos() * r, a.sin() * r]
        })
        .collect()
}

const STICKERS: [Sticker; 8] = [
    Sticker { id: "star", label: "Star", fill: Color32::from_rgb(0xff, 0xd0, 0x1f), edge: Color32::WHITE, points: star },
    Sticker { id: "heart", label: "Heart", fill: Color32::from_rgb(0xff, 0x3b, 0x5c), edge: Color32::WHITE, points: heart },
    Sticker { id: "arrow", label: "Arrow", fill: Color32::from_rgb(0xff, 0x8a, 0x00), edge: Color32::WHITE, points: arrow },
    Sticker { id: "bubble", label: "Speech bubble", fill: Color32::WHITE, edge: Color32::from_rgb(0x20, 0x20, 0x20), points: bubble },
    Sticker { id: "bolt", label: "Lightning", fill: Color32::from_rgb(0xff, 0xe0, 0x3a), edge: Color32::from_rgb(0x20, 0x20, 0x20), points: bolt },
    Sticker { id: "check", label: "Tick", fill: Color32::from_rgb(0x2e, 0xcc, 0x71), edge: Color32::WHITE, points: check },
    Sticker { id: "plus", label: "Plus", fill: Color32::from_rgb(0x2f, 0x80, 0xed), edge: Color32::WHITE, points: plus },
    Sticker { id: "sparkle", label: "Sparkle", fill: Color32::from_rgb(0x9b, 0xe7, 0xff), edge: Color32::WHITE, points: sparkle },
];

/// A sound of the library (`filmcraft_engine::sound_library`): id, label, music or effect.
fn sounds() -> impl Iterator<Item = (&'static str, &'static str, &'static str, f32)> {
    filmcraft_engine::sound_library::SOUNDS.into_iter()
}

/// Where a text or shape goes.
#[derive(Clone, Copy, Debug)]
pub enum Spot {
    /// At the playhead, in the middle of the picture.
    Playhead,
    /// At the playhead, at this point of the sequence frame (pixels).
    Picture([f64; 2]),
    /// On video track `track` (when known) at `time`, in the middle of the picture.
    Timeline { time: Tick, track: Option<usize> },
}

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// Add the text style or shape `what` (`text:<style>` or `shape:<id>`) at `spot`, select it and
/// return its clip and layer.
pub fn place(session: &mut filmcraft_engine::Session, what: &str, spot: Spot) -> Result<(u64, u64), String> {
    let (w, h) = session.active_sequence().map(|q| (q.settings.width, q.settings.height)).ok_or_else(|| tl!("Open a sequence first").to_string())?;
    let (w, h) = (f64::from(w), f64::from(h));
    let mut params = json!({});
    match spot {
        Spot::Playhead => {}
        Spot::Picture(p) => params["position"] = json!(p),
        Spot::Timeline { time, track } => {
            params["time"] = json!(time.0);
            if let Some(t) = track {
                params["track"] = json!(t);
            }
        }
    }
    let centre = match spot {
        Spot::Picture(p) => p,
        _ => [w / 2.0, h / 2.0],
    };
    if let Some(id) = what.strip_prefix("sound:") {
        let mut q = json!({"sound": id});
        if let Spot::Timeline { time, .. } = spot {
            q["time"] = json!(time.0);
        }
        let out = session.execute("library.addSound", q).map_err(|e| e.to_string())?;
        return Ok((out["clips"][0].as_u64().unwrap_or(0), 0));
    }
    let (command, props) = if let Some(id) = what.strip_prefix("sticker:") {
        let st = STICKERS.iter().find(|s| s.id == id).ok_or_else(|| format!("unknown sticker `{id}`"))?;
        let half = 160.0;
        let points: Vec<[f64; 2]> = (st.points)().iter().map(|p| [f64::from(p[0]) * half, f64::from(p[1]) * half]).collect();
        params["shape"] = json!("path");
        params["points"] = json!(points);
        params["size"] = json!([half * 2.0, half * 2.0]);
        params["position"] = json!(centre);
        ("graphics.newShape", json!({"fill_color": hex(st.fill), "stroke": true, "stroke_color": hex(st.edge), "stroke_width": 10.0}))
    } else if let Some(id) = what.strip_prefix("text:") {
        let style = TEXT_STYLES.iter().find(|s| s.id == id).ok_or_else(|| format!("unknown text style `{id}`"))?;
        params["text"] = json!(tl!("Your text"));
        params["size"] = json!(style.size);
        // point text sits on its first baseline: a third of the size below the centre
        params["position"] = json!([centre[0], centre[1] + style.size / 3.0]);
        let mut props = (style.props)();
        props["align"] = json!("center");
        ("graphics.newText", props)
    } else if let Some(id) = what.strip_prefix("shape:") {
        let shape = SHAPES.iter().find(|s| s.id == id).ok_or_else(|| format!("unknown shape `{id}`"))?;
        params["shape"] = json!(shape.shape);
        params["size"] = json!(shape.size);
        params["position"] = json!(centre);
        let mut props = json!({"fill_color": hex(shape.fill)});
        if let Some(n) = shape.sides {
            props["sides"] = json!(n);
        }
        if let Some(r) = shape.radius {
            props["corner_radius"] = json!(r);
        }
        ("graphics.newShape", props)
    } else {
        return Err(format!("unknown library item `{what}`"));
    };
    let made = session.execute(command, params).map_err(|e| e.to_string())?;
    let (clip, layer) = (made["clip"].as_u64().unwrap_or(0), made["layer"].as_u64().unwrap_or(0));
    if props.as_object().is_some_and(|o| !o.is_empty()) {
        session.execute("graphics.set", json!({"clip": clip, "layer": layer, "props": props})).map_err(|e| e.to_string())?;
    }
    // a sticker's clip carries the sticker's name, not "Shape"
    if let Some(st) = what.strip_prefix("sticker:").and_then(|id| STICKERS.iter().find(|s| s.id == id)) {
        session.execute("clip.rename", json!({"clip": clip, "name": crate::i18n::t(st.label)})).map_err(|e| e.to_string())?;
    }
    session.execute("graphics.selectLayer", json!({"clip": clip, "layers": [layer]})).map_err(|e| e.to_string())?;
    Ok((clip, layer))
}

fn place_ui(app: &mut FilmcraftApp, what: &str, spot: Spot) {
    match place(&mut app.session, what, spot) {
        // a sound goes on the audio tracks at the bottom: show the bottom
        Ok(_) if what.starts_with("sound:") => app.ui.timeline.v_scroll = 0.0,
        // a new graphic goes on a track above the others: scroll the Timeline's video tracks to
        // the top, where it is (the layout clamps the scroll to its largest value)
        Ok(_) => app.ui.timeline.v_scroll = f32::MAX,
        Err(e) => app.ui.status = e,
    }
}

/// The library: the category tabs over the chosen category.
pub fn show(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect) {
    let t = app.tokens;
    // a caption job that finished while another category was open
    crate::simple_captions::poll(app, &ui.ctx().clone());
    let tabs = Rect::from_min_size(rect.min, vec2(rect.width(), TAB_H));
    ui.painter().rect_filled(tabs, 0.0, t.header_bg);
    let n = CATEGORIES.len() as f32;
    let tw = ((rect.width() - 8.0) / n).clamp(40.0, 78.0);
    let mut x = rect.min.x + 4.0;
    for (id, label, icon) in CATEGORIES {
        let r = Rect::from_min_size(pos2(x, tabs.min.y + 3.0), vec2(tw - 2.0, TAB_H - 6.0));
        let resp = ui.interact(r, egui::Id::unique(("simple-tab", id)), Sense::click());
        let shown = crate::i18n::t(label);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, app.ui.simple_category == id, shown));
        app.auto.add_response(&format!("simple.tab.{id}"), &resp, shown);
        let active = app.ui.simple_category == id;
        if active || resp.hovered() {
            ui.painter().rect_filled(r, 6.0, t.hover);
        }
        let color = if active { t.accent } else { t.text };
        icons::paint(ui.painter(), Rect::from_center_size(pos2(r.center().x, r.min.y + 15.0), vec2(20.0, 20.0)), icon, color);
        // a long name gets a smaller type so it stays inside its tab
        let wide = ui.painter().layout_no_wrap(shown.to_string(), Tokens::ui(11.5), color).size().x;
        let px = if wide > r.width() - 2.0 { (11.5 * (r.width() - 2.0) / wide).max(8.5) } else { 11.5 };
        ui.painter().text(pos2(r.center().x, r.max.y - 10.0), Align2::CENTER_CENTER, shown, Tokens::ui(px), color);
        crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
        if resp.clicked() {
            choose(app, id);
        }
        x += tw;
    }
    let body = Rect::from_min_max(pos2(rect.min.x, tabs.max.y + 1.0), rect.max);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body).id_salt(("simple-lib", app.ui.simple_category.as_str())));
    child.set_clip_rect(body.intersect(ui.clip_rect()));
    match app.ui.simple_category.as_str() {
        "audio" => audio_tiles(app, &mut child, body),
        "stickers" => sticker_tiles(app, &mut child, body),
        "text" => text_tiles(app, &mut child, body),
        "shapes" => shape_tiles(app, &mut child, body),
        "effects" => effect_grid(app, &mut child, body, EffectKind::Video),
        "transitions" => effect_grid(app, &mut child, body, EffectKind::VideoTransition),
        "filters" => filter_tiles(app, &mut child, body),
        "captions" => crate::simple_captions::show(app, &mut child, body),
        "color" => crate::panels::lumetri::show(app, &mut child, body),
        _ => media(app, &mut child, body),
    }
}

/// Switch the library to category `id`.
pub fn choose(app: &mut FilmcraftApp, id: &str) {
    app.ui.simple_category = id.to_string();
    // the audio category is the Effects tree limited to its audio folders
    app.ui.effects_only = if id == "audio" { vec!["Audio Effects".into(), "Audio Transitions".into()] } else { Vec::new() };
    app.ui.effects_search.clear();
    for f in app.ui.effects_only.clone() {
        if !app.ui.expanded_fx.contains(&f) {
            app.ui.expanded_fx.push(f);
        }
    }
}

/// A large button across `r`: an icon and a label. Returns whether it was clicked.
fn big_button(app: &mut FilmcraftApp, ui: &egui::Ui, r: Rect, auto: &str, icon: Icon, label: &str) -> bool {
    let t = app.tokens;
    let resp = ui.interact(r, egui::Id::unique(("simple-big", auto)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    app.auto.add_response(auto, &resp, label);
    ui.painter().rect_filled(r, 6.0, if resp.hovered() { t.accent } else { t.accent.gamma_multiply(0.85) });
    let text = ui.painter().layout_no_wrap(label.to_string(), Tokens::ui(13.0), Color32::WHITE);
    let total = 20.0 + 6.0 + text.size().x;
    let x = r.center().x - total / 2.0;
    icons::paint(ui.painter(), Rect::from_min_size(pos2(x, r.center().y - 9.0), vec2(18.0, 18.0)), icon, Color32::WHITE);
    ui.painter().galley(pos2(x + 26.0, r.center().y - text.size().y / 2.0), text, Color32::WHITE);
    crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
    resp.clicked()
}

/// The media category: an import button over the Project panel.
fn media(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect) {
    let button = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2((rect.width() - 16.0).max(0.0), 34.0));
    if big_button(app, ui, button, "simple.import", Icon::Import, tl!("Import")) {
        let ctx = ui.ctx().clone();
        if let Err(e) = crate::menus::invoke(app, &ctx, "file.import", json!({})) {
            app.ui.status = e;
        }
    }
    let rest = Rect::from_min_max(pos2(rect.min.x, button.max.y + 6.0), rect.max);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rest).id_salt("simple-media"));
    crate::panels::project::show(app, &mut child, rest);
}

/// The rects of `n` grid tiles of `size` laid out in `rect`'s width, from its top, and the height
/// they take.
fn grid(rect: Rect, size: egui::Vec2, n: usize) -> (Vec<Rect>, f32) {
    let cols = (((rect.width() - GAP) / (size.x + GAP)).floor() as usize).max(1);
    // the room left over spreads between the tiles
    let gap = ((rect.width() - cols as f32 * size.x) / (cols as f32 + 1.0)).max(2.0);
    let rects = (0..n)
        .map(|i| {
            let (c, r) = ((i % cols) as f32, (i / cols) as f32);
            Rect::from_min_size(pos2(rect.min.x + gap + c * (size.x + gap), rect.min.y + GAP + r * (size.y + GAP)), size)
        })
        .collect();
    let rows = n.div_ceil(cols) as f32;
    (rects, GAP + rows * (size.y + GAP))
}

/// A scrolling area over `rect` holding content `height` tall; `draw` gets the content's rect.
fn scrolling(ui: &mut egui::Ui, rect: Rect, salt: &str, height: impl Fn(f32) -> f32, mut draw: impl FnMut(&mut egui::Ui, Rect)) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(salt));
    egui::ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).show(&mut child, |ui| {
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, height(w)), Sense::hover());
        draw(ui, r);
    });
}

/// The grid of video effects or video transitions, each tile a picture of what it does.
fn effect_grid(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect, kind: EffectKind) {
    let t = app.tokens;
    // a search field over the grid, as over the Effects tree
    let sr = Rect::from_min_size(rect.min + vec2(8.0, 6.0), vec2((rect.width() - 16.0).max(0.0), 22.0));
    let mut q = app.ui.effects_search.clone();
    if sr.width() >= 30.0 {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(sr));
        crate::widgets::search_field(&mut child, &mut q, tl!("Search effects"), sr.width(), &t);
    }
    app.ui.effects_search = q.clone();
    let mut defs: Vec<&'static EffectDef> = filmcraft_project::effect_defs()
        .iter()
        .filter(|d| d.kind == kind && crate::simple_fx::listed(d))
        .filter(|d| q.trim().is_empty() || crate::i18n::matches_query(crate::i18n::t(d.name), q.trim()) || crate::i18n::matches_query(d.name, q.trim()))
        .collect();
    defs.sort_by_key(|d| crate::simple_fx::order(d));
    let body = Rect::from_min_max(pos2(rect.min.x, sr.max.y + 4.0), rect.max);
    let size = vec2(TILE_W, PIC_H + LABEL_H);
    let mut apply: Option<&'static str> = None;
    scrolling(
        ui,
        body,
        if kind == EffectKind::Video { "simple-fx-grid" } else { "simple-tr-grid" },
        |w| grid(Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 0.0)), size, defs.len()).1,
        |ui, area| {
            let (rects, _) = grid(area, size, defs.len());
            for (d, r) in defs.iter().zip(rects) {
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let resp = ui.interact(r, egui::Id::unique(("simple-fx", d.id)), Sense::click_and_drag());
                let name = crate::i18n::t(d.name);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                app.auto.add_response(&format!("simple.effect.{}", d.id), &resp, name);
                let pic = Rect::from_min_size(r.min, vec2(r.width(), PIC_H));
                let hovered = resp.hovered();
                let tex = if kind == EffectKind::VideoTransition {
                    crate::panels::effect_preview::transition_tile(app, ui.ctx(), d, hovered)
                } else {
                    crate::panels::effect_preview::effect_tile(app, ui.ctx(), d)
                };
                ui.painter().image(tex, pic, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                ui.painter().rect_stroke(
                    pic,
                    6.0,
                    Stroke::new(if hovered { 2.0 } else { 1.0 }, if hovered { t.accent } else { t.field_border }),
                    StrokeKind::Inside,
                );
                if hovered {
                    // the add badge, as the click does
                    let plus = Rect::from_center_size(pos2(pic.max.x - 12.0, pic.max.y - 12.0), vec2(20.0, 20.0));
                    ui.painter().circle_filled(plus.center(), 10.0, t.accent);
                    icons::paint(ui.painter(), plus.shrink(4.0), Icon::Plus, Color32::WHITE);
                }
                let label = ui.painter().layout(name.to_string(), Tokens::ui(11.0), t.text, r.width() - 4.0);
                ui.painter().with_clip_rect(r).galley(pos2(r.center().x - label.size().x / 2.0, pic.max.y + 4.0), label, t.text);
                crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
                if resp.drag_started_by(egui::PointerButton::Primary) {
                    crate::panels::start_drag_effect(ui, d.id);
                }
                if resp.clicked() {
                    apply = Some(d.id);
                }
            }
        },
    );
    if let Some(id) = apply {
        apply_effect(app, id);
    }
}

/// Apply effect or transition `id` to the selected clips, or else to the top clip at the playhead.
fn apply_effect(app: &mut FilmcraftApp, id: &str) {
    let is_transition = filmcraft_project::find_effect(id).is_some_and(|d| matches!(d.kind, EffectKind::VideoTransition | EffectKind::AudioTransition));
    // with no clip selected, a video effect becomes its own bar at the playhead, over the clips
    if !is_transition && app.session.state.selection.is_empty() && filmcraft_project::find_effect(id).is_some_and(|d| d.kind == EffectKind::Video) {
        let t = app.session.playhead();
        crate::panels::timeline::simple::add_effect_bar(app, id, t, None);
        return;
    }
    let clips = if is_transition || !app.session.state.selection.is_empty() { None } else { clip_at_playhead(app).map(|c| json!([c])) };
    let params = crate::simple_fx::apply_params(app, id, clips);
    match app.session.execute("effects.apply", params) {
        Ok(_) => {}
        Err(_) if is_transition => app.ui.status = tl!("Put the playhead on a cut between two clips, or drag the transition onto the cut").to_string(),
        Err(_) => app.ui.status = tl!("Click a clip on the timeline first, or drag the effect onto it").to_string(),
    }
}

/// The filters category: one tile per Color Grading preset (a look in one click), grouped by a
/// folder menu, and a None tile that takes the look off. A filter swaps the clip's last Color
/// Grading instead of stacking a new one (`lumetri.applyPreset` with `replace`), so trying looks one
/// after another keeps one grade; the Color category grades by hand on top of the look.
fn filter_tiles(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect) {
    use filmcraft_render::lumetri_presets as lp;
    let t = app.tokens;
    let folder_id = egui::Id::unique("simple-filter-folder");
    let mut folder: String = ui.ctx().data(|d| d.get_temp::<String>(folder_id)).unwrap_or_default();
    let bar = Rect::from_min_size(rect.min + vec2(8.0, 6.0), vec2((rect.width() - 16.0).max(0.0), 24.0));
    {
        let shown = if folder.is_empty() { tl!("All filters").to_string() } else { crate::i18n::t(&folder).to_string() };
        let resp = crate::widgets::dropdown_text(ui, bar, &shown, &t, egui::Id::unique("simple-filter-folder-combo"));
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &shown));
        app.auto.add_response("simple.filters.folder", &resp, tl!("Filter group"));
        egui::Popup::menu(&resp).show(|ui| {
            if ui.selectable_label(folder.is_empty(), tl!("All filters")).clicked() {
                folder.clear();
            }
            for f in lp::FOLDERS {
                if ui.selectable_label(folder == f, crate::i18n::t(f)).clicked() {
                    folder = f.to_string();
                }
            }
        });
    }
    ui.ctx().data_mut(|d| d.insert_temp(folder_id, folder.clone()));
    let presets: Vec<lp::LumetriPreset> = lp::presets().into_iter().filter(|p| folder.is_empty() || p.folder == folder).collect();
    let body = Rect::from_min_max(pos2(rect.min.x, bar.max.y + 6.0), rect.max);
    let size = vec2(TILE_W, PIC_H + LABEL_H);
    let n = presets.len() + 1;
    // Some(None): take the filter off; Some(Some(name)): apply
    let mut chosen: Option<Option<&'static str>> = None;
    scrolling(
        ui,
        body,
        "simple-filter-grid",
        |w| grid(Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 0.0)), size, n).1,
        |ui, area| {
            let (rects, _) = grid(area, size, n);
            for (k, r) in rects.into_iter().enumerate() {
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let preset = if k == 0 { None } else { presets.get(k - 1) };
                let key = preset.map_or("none", |p| p.name);
                let name = preset.map_or_else(|| tl!("None").to_string(), |p| crate::i18n::t(p.name).to_string());
                let resp = ui.interact(r, egui::Id::unique(("simple-filter", key)), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                app.auto.add_response(&format!("simple.filter.{}", crate::dock::slug(key)), &resp, &name);
                let pic = Rect::from_min_size(r.min, vec2(r.width(), PIC_H));
                match preset {
                    Some(p) => {
                        let tex = crate::panels::effects::preset_texture(app, ui.ctx(), p, 160);
                        ui.painter().image(tex, pic, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    None => {
                        ui.painter().rect_filled(pic, 6.0, t.field_bg);
                        icons::paint(ui.painter(), Rect::from_center_size(pic.center(), vec2(22.0, 22.0)), Icon::Close, t.text_dim);
                    }
                }
                let hovered = resp.hovered();
                ui.painter().rect_stroke(
                    pic,
                    6.0,
                    Stroke::new(if hovered { 2.0 } else { 1.0 }, if hovered { t.accent } else { t.field_border }),
                    StrokeKind::Inside,
                );
                let label = ui.painter().layout(name.clone(), Tokens::ui(11.0), t.text, r.width() - 4.0);
                ui.painter().with_clip_rect(r).galley(pos2(r.center().x - label.size().x / 2.0, pic.max.y + 4.0), label, t.text);
                crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
                if resp.clicked() {
                    chosen = Some(preset.map(|p| p.name));
                }
            }
        },
    );
    if let Some(pick) = chosen {
        apply_filter(app, pick);
    }
}

/// Apply Color Grading preset `name` as a filter to the selected clips, or else to the top clip at
/// the playhead; `None` takes the filter (the clip's last Color Grading) off.
fn apply_filter(app: &mut FilmcraftApp, name: Option<&str>) {
    let targets: Vec<u64> = if app.session.state.selection.is_empty() {
        clip_at_playhead(app).into_iter().collect()
    } else {
        app.session.state.selection.iter().map(|c| c.0).collect()
    };
    if targets.is_empty() {
        app.ui.status = tl!("Click a clip on the timeline first").to_string();
        return;
    }
    match name {
        Some(name) => {
            if let Err(e) = app.session.execute("lumetri.applyPreset", json!({"name": name, "clips": targets, "replace": true})) {
                app.ui.status = e.to_string();
            }
        }
        None => {
            let Some(seq) = app.session.active_sequence() else { return };
            let last: Vec<(u64, usize)> = targets
                .iter()
                .filter_map(|c| seq.find_item(filmcraft_project::ClipId(*c)).map(|(_, it)| (*c, it)))
                .filter(|(_, it)| it.effects.last().is_some_and(|e| e.effect == "lumetri"))
                .map(|(c, it)| (c, it.effects.len() - 1))
                .collect();
            for (clip, index) in last {
                if let Err(e) = app.session.execute("effects.remove", json!({"clip": clip, "index": index})) {
                    app.ui.status = e.to_string();
                }
            }
        }
    }
}

/// The top enabled video clip under the playhead.
fn clip_at_playhead(app: &FilmcraftApp) -> Option<u64> {
    let seq = app.session.active_sequence()?;
    let t = app.session.playhead();
    seq.video_tracks.iter().rev().filter(|tr| tr.enabled).filter_map(|tr| tr.item_at(t)).find(|it| it.enabled).map(|it| it.id.0)
}

/// The text category: an add-text button over the text styles.
fn text_tiles(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect) {
    let t = app.tokens;
    let button = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2((rect.width() - 16.0).max(0.0), 34.0));
    if big_button(app, ui, button, "simple.addText", Icon::Plus, tl!("Add text")) {
        place_ui(app, "text:plain", Spot::Playhead);
    }
    let body = Rect::from_min_max(pos2(rect.min.x, button.max.y + 4.0), rect.max);
    let size = vec2(TILE_W, PIC_H + LABEL_H);
    let mut chosen: Option<&'static str> = None;
    scrolling(
        ui,
        body,
        "simple-text-grid",
        |w| grid(Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 0.0)), size, TEXT_STYLES.len()).1,
        |ui, area| {
            let (rects, _) = grid(area, size, TEXT_STYLES.len());
            for (s, r) in TEXT_STYLES.iter().zip(rects) {
                let resp = ui.interact(r, egui::Id::unique(("simple-text", s.id)), Sense::click_and_drag());
                let name = crate::i18n::t(s.label);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                app.auto.add_response(&format!("simple.text.{}", s.id), &resp, name);
                let pic = Rect::from_min_size(r.min, vec2(r.width(), PIC_H));
                let p = ui.painter();
                p.rect_filled(pic, 6.0, Color32::from_gray(0x3a));
                let sample = tl!("Text");
                let font = Tokens::ui(if s.id == "title" { 24.0 } else { 18.0 });
                let galley = p.layout_no_wrap(sample.to_string(), font.clone(), s.fill);
                let at = pic.center() - galley.size() / 2.0;
                if let Some(bg) = s.background {
                    p.rect_filled(Rect::from_min_size(at, galley.size()).expand2(vec2(8.0, 3.0)), 8.0, bg);
                }
                if let Some(o) = s.outline {
                    for d in [vec2(-1.5, 0.0), vec2(1.5, 0.0), vec2(0.0, -1.5), vec2(0.0, 1.5)] {
                        p.text(pic.center() + d, Align2::CENTER_CENTER, sample, font.clone(), o);
                    }
                }
                p.galley(at, galley, s.fill);
                p.rect_stroke(
                    pic,
                    6.0,
                    Stroke::new(if resp.hovered() { 2.0 } else { 1.0 }, if resp.hovered() { t.accent } else { t.field_border }),
                    StrokeKind::Inside,
                );
                p.text(pos2(r.center().x, pic.max.y + 12.0), Align2::CENTER_CENTER, name, Tokens::ui(11.0), t.text);
                crate::dock::paint_widget_focus(p, &resp, &t);
                if resp.drag_started_by(egui::PointerButton::Primary) {
                    crate::panels::start_drag_template(ui, &format!("{DRAG_PREFIX}text:{}", s.id), name);
                }
                if resp.clicked() {
                    chosen = Some(s.id);
                }
            }
        },
    );
    if let Some(id) = chosen {
        place_ui(app, &format!("text:{id}"), Spot::Playhead);
    }
}

/// The stickers category.
fn sticker_tiles(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect) {
    let t = app.tokens;
    let size = vec2(TILE_W, PIC_H + LABEL_H);
    let mut chosen: Option<&'static str> = None;
    scrolling(
        ui,
        rect,
        "simple-sticker-grid",
        |w| grid(Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 0.0)), size, STICKERS.len()).1,
        |ui, area| {
            let (rects, _) = grid(area, size, STICKERS.len());
            for (s, r) in STICKERS.iter().zip(rects) {
                let resp = ui.interact(r, egui::Id::unique(("simple-sticker", s.id)), Sense::click_and_drag());
                let name = crate::i18n::t(s.label);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                app.auto.add_response(&format!("simple.sticker.{}", s.id), &resp, name);
                let pic = Rect::from_min_size(r.min, vec2(r.width(), PIC_H));
                let p = ui.painter();
                p.rect_filled(pic, 6.0, Color32::from_gray(0x3a));
                let k = pic.height() * 0.38;
                let pts: Vec<egui::Pos2> = (s.points)().iter().map(|q| pic.center() + vec2(q[0] * k, q[1] * k)).collect();
                fill_outline(p, &pts, s.fill);
                p.add(egui::Shape::closed_line(pts, Stroke::new(2.0, s.edge)));
                p.rect_stroke(
                    pic,
                    6.0,
                    Stroke::new(if resp.hovered() { 2.0 } else { 1.0 }, if resp.hovered() { t.accent } else { t.field_border }),
                    StrokeKind::Inside,
                );
                p.text(pos2(r.center().x, pic.max.y + 12.0), Align2::CENTER_CENTER, name, Tokens::ui(11.0), t.text);
                crate::dock::paint_widget_focus(p, &resp, &t);
                if resp.drag_started_by(egui::PointerButton::Primary) {
                    crate::panels::start_drag_template(ui, &format!("{DRAG_PREFIX}sticker:{}", s.id), name);
                }
                if resp.clicked() {
                    chosen = Some(s.id);
                }
            }
        },
    );
    if let Some(id) = chosen {
        place_ui(app, &format!("sticker:{id}"), Spot::Playhead);
    }
}

/// Fill an outline that may bend inwards (a star, a heart): triangles from its centre, which holds
/// for the stickers' outlines, all of which see every edge from their centre.
fn fill_outline(p: &egui::Painter, pts: &[egui::Pos2], fill: Color32) {
    if pts.len() < 3 {
        return;
    }
    let c = pts.iter().fold(egui::Vec2::ZERO, |a, q| a + q.to_vec2()) / pts.len() as f32;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c.to_pos2(), fill);
    for q in pts {
        mesh.colored_vertex(*q, fill);
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// The audio category: music and sound effects made by FilmCraft (no internet needed), then the
/// audio effects.
fn audio_tiles(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect) {
    let t = app.tokens;
    let size = vec2(TILE_W, 46.0);
    let all: Vec<_> = sounds().collect();
    let (rects, h) = grid(Rect::from_min_size(rect.min + vec2(0.0, 22.0), vec2(rect.width(), 0.0)), size, all.len());
    ui.painter().text(rect.min + vec2(10.0, 14.0), Align2::LEFT_CENTER, tl!("Music and sounds"), Tokens::semibold(12.0), t.text);
    let mut chosen: Option<&'static str> = None;
    for ((id, label, kind, secs), r) in all.iter().zip(rects) {
        let resp = ui.interact(r, egui::Id::unique(("simple-sound", *id)), Sense::click_and_drag());
        let name = crate::i18n::t(label);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        app.auto.add_response(&format!("simple.sound.{id}"), &resp, name);
        let p = ui.painter();
        p.rect_filled(r, 6.0, if *kind == "music" { Color32::from_rgb(0x1d, 0x5e, 0x8c) } else { Color32::from_rgb(0x2b, 0x4a, 0x3a) });
        icons::paint(
            p,
            Rect::from_min_size(r.min + vec2(8.0, 13.0), vec2(18.0, 18.0)),
            if *kind == "music" { Icon::Audio } else { Icon::Sparkle },
            Color32::WHITE,
        );
        p.text(r.min + vec2(32.0, 16.0), Align2::LEFT_CENTER, name, Tokens::semibold(11.5), Color32::WHITE);
        let dur = if *secs >= 1.0 { format!("{:.0} s", secs) } else { format!("{secs:.1} s") };
        p.text(r.min + vec2(32.0, 32.0), Align2::LEFT_CENTER, dur, Tokens::ui(10.0), Color32::from_white_alpha(190));
        p.rect_stroke(r, 6.0, Stroke::new(if resp.hovered() { 2.0 } else { 0.0 }, t.accent), StrokeKind::Inside);
        crate::dock::paint_widget_focus(p, &resp, &t);
        if resp.drag_started_by(egui::PointerButton::Primary) {
            crate::panels::start_drag_template(ui, &format!("{DRAG_PREFIX}sound:{id}"), name);
        }
        if resp.clicked() {
            chosen = Some(id);
        }
    }
    if let Some(id) = chosen {
        place_ui(app, &format!("sound:{id}"), Spot::Playhead);
    }
    // the audio effects under the sounds
    let rest = Rect::from_min_max(pos2(rect.min.x, rect.min.y + 22.0 + h + 6.0), rect.max);
    if rest.height() > 60.0 {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rest).id_salt("simple-audio-fx"));
        child.set_clip_rect(rest.intersect(ui.clip_rect()));
        crate::panels::effects::show(app, &mut child, rest);
    }
}

/// The shapes category.
fn shape_tiles(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect) {
    let t = app.tokens;
    let size = vec2(TILE_W, PIC_H + LABEL_H);
    let mut chosen: Option<&'static str> = None;
    scrolling(
        ui,
        rect,
        "simple-shape-grid",
        |w| grid(Rect::from_min_size(pos2(0.0, 0.0), vec2(w, 0.0)), size, SHAPES.len()).1,
        |ui, area| {
            let (rects, _) = grid(area, size, SHAPES.len());
            for (s, r) in SHAPES.iter().zip(rects) {
                let resp = ui.interact(r, egui::Id::unique(("simple-shape", s.id)), Sense::click_and_drag());
                let name = crate::i18n::t(s.label);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                app.auto.add_response(&format!("simple.shape.{}", s.id), &resp, name);
                let pic = Rect::from_min_size(r.min, vec2(r.width(), PIC_H));
                let p = ui.painter();
                p.rect_filled(pic, 6.0, Color32::from_gray(0x3a));
                // the shape at its proportions, fitted in the tile
                let k = ((pic.width() - 24.0) / s.size[0] as f32).min((pic.height() - 16.0) / s.size[1] as f32);
                let fit = Rect::from_center_size(pic.center(), vec2(s.size[0] as f32 * k, (s.size[1] as f32 * k).max(2.0)));
                match (s.shape, s.sides) {
                    ("ellipse", _) => {
                        let pts: Vec<egui::Pos2> = (0..48)
                            .map(|i| i as f32 / 48.0 * std::f32::consts::TAU)
                            .map(|a| fit.center() + vec2(a.cos() * fit.width() / 2.0, a.sin() * fit.height() / 2.0))
                            .collect();
                        p.add(egui::Shape::convex_polygon(pts, s.fill, Stroke::NONE));
                    }
                    ("polygon", Some(n)) => {
                        let n = n as usize;
                        let pts: Vec<egui::Pos2> = (0..n)
                            .map(|i| -std::f32::consts::FRAC_PI_2 + i as f32 / n as f32 * std::f32::consts::TAU)
                            .map(|a| fit.center() + vec2(a.cos() * fit.width() / 2.0, a.sin() * fit.height() / 2.0))
                            .collect();
                        p.add(egui::Shape::convex_polygon(pts, s.fill, Stroke::NONE));
                    }
                    _ => {
                        p.rect_filled(fit, s.radius.map_or(0.0, |r| r as f32 * k), s.fill);
                    }
                }
                p.rect_stroke(
                    pic,
                    6.0,
                    Stroke::new(if resp.hovered() { 2.0 } else { 1.0 }, if resp.hovered() { t.accent } else { t.field_border }),
                    StrokeKind::Inside,
                );
                p.text(pos2(r.center().x, pic.max.y + 12.0), Align2::CENTER_CENTER, name, Tokens::ui(11.0), t.text);
                crate::dock::paint_widget_focus(p, &resp, &t);
                if resp.drag_started_by(egui::PointerButton::Primary) {
                    crate::panels::start_drag_template(ui, &format!("{DRAG_PREFIX}shape:{}", s.id), name);
                }
                if resp.clicked() {
                    chosen = Some(s.id);
                }
            }
        },
    );
    if let Some(id) = chosen {
        place_ui(app, &format!("shape:{id}"), Spot::Playhead);
    }
}

/// The library item a drag carries (`text:<style>` or `shape:<id>`), if it is one.
pub fn dragged(ui: &egui::Ui) -> Option<String> {
    crate::panels::dragged_template(ui).and_then(|t| t.strip_prefix(DRAG_PREFIX).map(str::to_string))
}

/// A text or shape dragged over the Program monitor picture `pic` (of a `frame`-sized sequence):
/// its outline while over it, and added where it is dropped.
pub fn monitor_drop(app: &mut FilmcraftApp, ui: &egui::Ui, pic: Rect, frame: (u32, u32)) {
    let Some(what) = dragged(ui) else { return };
    let Some(p) = ui.ctx().pointer_hover_pos().filter(|p| pic.contains(*p) && ui.rect_contains_pointer(pic)) else { return };
    ui.painter().rect_stroke(pic, 0.0, Stroke::new(2.0, app.tokens.accent), StrokeKind::Inside);
    if ui.input(|i| i.pointer.any_released()) {
        let at = [f64::from((p.x - pic.min.x) / pic.width()) * f64::from(frame.0), f64::from((p.y - pic.min.y) / pic.height()) * f64::from(frame.1)];
        place_ui(app, &what, Spot::Picture(at));
        crate::panels::clear_drag(ui);
    }
}

/// A library item dropped on the Timeline at `time` on video track `track`.
pub fn timeline_drop(app: &mut FilmcraftApp, what: &str, time: Tick, track: Option<usize>) {
    place_ui(app, what, Spot::Timeline { time, track });
}

/// The Timeline with the toolbar over it.
pub fn timeline(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect) {
    let bar = Rect::from_min_size(rect.min, vec2(rect.width(), TOOLBAR_H));
    toolbar(app, ui, bar);
    let rest = Rect::from_min_max(pos2(rect.min.x, bar.max.y), rect.max);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rest).id_salt("simple-timeline"));
    child.set_clip_rect(rest.intersect(ui.clip_rect()));
    crate::panels::timeline::simple::show(app, &mut child, rest);
}

/// (id, label, icon) of the toolbar's buttons, left to right; `None` is a divider. An id is an
/// engine or UI command, or a `simple.*` action of this toolbar (see [`run_tool`]).
const TOOLS: [Option<(&str, &str, Icon)>; 14] = [
    Some(("file.import", "Import", Icon::Plus)),
    None,
    Some(("edit.undo", "Undo", Icon::Undo)),
    Some(("edit.redo", "Redo", Icon::Redo)),
    None,
    Some(("sequence.addEdit", "Split", Icon::Razor)),
    Some(("simple.deleteLeft", "Delete left of the playhead", Icon::Razor)),
    Some(("simple.deleteRight", "Delete right of the playhead", Icon::Razor)),
    Some(("edit.rippleDelete", "Delete", Icon::Trash)),
    None,
    Some(("markers.add", "Add Marker", Icon::Marker)),
    Some(("edit.duplicate", "Duplicate", Icon::NewItem)),
    Some(("simple.freeze", "Freeze frame", Icon::Stopwatch)),
    None,
];
/// The switches right of the tools: (id, label, icon); lit while on.
const SWITCHES: [(&str, &str, Icon); 3] = [
    ("voiceover.recordToggle", "Record voice-over", Icon::Mic),
    ("sequence.snap", "Snap", Icon::Magnet),
    ("sequence.linkedSelection", "Link picture and sound", Icon::Link),
];
const ZOOM: [(&str, &str, Icon); 2] = [("view.zoomOut", "Zoom Out", Icon::Zoom), ("view.zoomIn", "Zoom In", Icon::Plus)];

/// The clip the playhead-trim buttons work on: the first selected clip under the playhead, else
/// the main track's clip there; with whether it is on the main track.
fn trim_target(app: &FilmcraftApp) -> Option<(filmcraft_project::ClipId, Tick, Tick, bool)> {
    let q = app.session.active_sequence()?;
    let ph = app.session.playhead();
    let inside = |it: &filmcraft_project::TrackItem| it.start < ph && ph < it.end();
    let main = q.video_tracks.first().map(|t| t.id);
    app.session
        .state
        .selection
        .iter()
        .find_map(|c| q.find_item(*c).filter(|(_, it)| inside(it)).map(|(tr, it)| (it.id, it.start, it.end(), Some(tr) == main)))
        .or_else(|| q.video_tracks.first().and_then(|v1| v1.item_at(ph)).filter(|it| inside(it)).map(|it| (it.id, it.start, it.end(), true)))
}

/// Whether the toolbar's `simple.*` action `id` can run now.
fn tool_enabled(app: &FilmcraftApp, id: &str) -> bool {
    match id {
        "simple.deleteLeft" | "simple.deleteRight" => trim_target(app).is_some(),
        "simple.freeze" => app.session.active_sequence().is_some_and(|q| q.video_tracks.iter().any(|t| t.item_at(app.session.playhead()).is_some())),
        _ => id.starts_with("view.") || id == "voiceover.recordToggle" || app.session.is_enabled(id),
    }
}

/// Whether the switch `id` is on.
fn switch_on(app: &FilmcraftApp, id: &str) -> bool {
    match id {
        "voiceover.recordToggle" => app.session.voiceover.recording(),
        "sequence.snap" => app.session.state.snapping,
        "sequence.linkedSelection" => app.session.state.linked_selection,
        _ => false,
    }
}

/// Run the toolbar's button `id`.
fn run_tool(app: &mut FilmcraftApp, ctx: &egui::Context, id: &str) {
    let r: Result<(), String> = match id {
        // the main track closes the gap a delete or a duplicate leaves
        "edit.rippleDelete" => {
            crate::panels::timeline::simple::delete_selection(app);
            Ok(())
        }
        "edit.duplicate" => app.session.execute("timeline.magnetic", json!({"command": "edit.duplicate", "params": {}})).map(drop).map_err(|e| e.to_string()),
        // the part of the clip before (after) the playhead goes, and on the main track the rest closes up
        "simple.deleteLeft" | "simple.deleteRight" => match trim_target(app) {
            Some((clip, start, end, main)) => {
                let ph = app.session.playhead();
                let head = id == "simple.deleteLeft";
                let delta = if head { ph - start } else { ph - end };
                let p = json!({"clip": clip.0, "edge": if head { "in" } else { "out" }, "mode": "regular", "delta": delta.0, "linked": true});
                let r = if main {
                    app.session.execute("timeline.magnetic", json!({"command": "timeline.trim", "params": p}))
                } else {
                    app.session.execute("timeline.trim", p)
                };
                r.map(drop).map_err(|e| e.to_string())
            }
            None => Err(tl!("Place the playhead over a clip").to_string()),
        },
        // a still of the frame under the playhead, three seconds long, pushes the rest along
        "simple.freeze" => app.session.execute("clip.insertFrameHoldSegment", json!({"seconds": 3.0, "ownTrack": true})).map(drop).map_err(|e| e.to_string()),
        "voiceover.recordToggle" => crate::panels::voiceover::toggle(app, None).map(drop),
        // Split cuts the selected clips at the playhead, or every track's clip there when none is selected
        "sequence.addEdit" if app.session.state.selection.is_empty() => crate::menus::invoke(app, ctx, "sequence.addEditAllTracks", json!({})).map(drop),
        _ => crate::menus::invoke(app, ctx, id, json!({})).map(drop),
    };
    if let Err(e) = r {
        app.ui.status = e;
    }
}

/// The toolbar's own drawings for buttons the icon set has none for; false for the others.
fn paint_tool_icon(p: &egui::Painter, r: Rect, id: &str, color: Color32) -> bool {
    let s = Stroke::new(1.5, color);
    let c = r.center();
    match id {
        // a cut line and a bracket on the side that goes, with that side crossed out
        "simple.deleteLeft" | "simple.deleteRight" => {
            let left = id == "simple.deleteLeft";
            let side = if left { -1.0 } else { 1.0 };
            p.line_segment([c - vec2(0.0, 8.0), c + vec2(0.0, 8.0)], s);
            let x = c.x + side * 6.0;
            p.line_segment([pos2(x, c.y - 6.0), pos2(x, c.y + 6.0)], s);
            p.line_segment([pos2(x, c.y - 6.0), pos2(x - side * 3.0, c.y - 6.0)], s);
            p.line_segment([pos2(x, c.y + 6.0), pos2(x - side * 3.0, c.y + 6.0)], s);
            let gone = c.x + side * 3.5;
            p.line_segment([pos2(gone - 2.0, c.y - 2.0), pos2(gone + 2.0, c.y + 2.0)], Stroke::new(1.2, color));
            p.line_segment([pos2(gone - 2.0, c.y + 2.0), pos2(gone + 2.0, c.y - 2.0)], Stroke::new(1.2, color));
            true
        }
        // a snowflake: three crossing strokes
        "simple.freeze" => {
            for k in 0..3 {
                let a = std::f32::consts::PI / 3.0 * k as f32 + std::f32::consts::FRAC_PI_2;
                let d = vec2(a.cos(), a.sin()) * 7.0;
                p.line_segment([c - d, c + d], s);
            }
            true
        }
        // a minus beside Zoom In's plus
        "view.zoomOut" => {
            p.line_segment([c - vec2(6.0, 0.0), c + vec2(6.0, 0.0)], Stroke::new(1.6, color));
            true
        }
        _ => false,
    }
}

fn toolbar(app: &mut FilmcraftApp, ui: &mut egui::Ui, bar: Rect) {
    let t = app.tokens;
    ui.painter().rect_filled(bar, 0.0, t.header_bg);
    ui.painter().line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, t.field_border));
    let mut clicked: Option<&str> = None;
    let mut x = bar.min.x + 8.0;
    let mut button = |app: &mut FilmcraftApp, ui: &egui::Ui, x: f32, cmd: &'static str, label: &str, icon: Icon, switch: bool| {
        let r = Rect::from_center_size(pos2(x + 14.0, bar.center().y), vec2(28.0, 28.0));
        let enabled = tool_enabled(app, cmd);
        let on = switch && switch_on(app, cmd);
        let resp = ui.interact(r, egui::Id::unique(("simple-tool", cmd)), if enabled { Sense::click() } else { Sense::hover() });
        let name = crate::i18n::t(label);
        resp.widget_info(|| {
            if switch {
                egui::WidgetInfo::selected(egui::Role::Switch, enabled, on, name)
            } else {
                egui::WidgetInfo::labeled(egui::Role::Button, enabled, name)
            }
        });
        app.auto.add_response(&format!("simple.toolbar.{cmd}"), &resp, name);
        if on {
            ui.painter().rect_filled(r, 4.0, t.accent.gamma_multiply(0.25));
        } else if enabled && resp.hovered() {
            ui.painter().rect_filled(r, 4.0, t.hover);
        }
        let color = if on {
            t.accent
        } else if enabled {
            t.text
        } else {
            t.text_dim.gamma_multiply(0.6)
        };
        if !paint_tool_icon(ui.painter(), r, cmd, color) {
            icons::paint(ui.painter(), r.shrink(5.0), icon, color);
        }
        crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
        let resp = resp.on_hover_text(name);
        if resp.clicked() {
            clicked = Some(cmd);
        }
    };
    for tool in TOOLS {
        match tool {
            Some((cmd, label, icon)) => {
                button(app, ui, x, cmd, label, icon, false);
                x += 32.0;
            }
            None => {
                ui.painter().line_segment([pos2(x + 4.0, bar.min.y + 8.0), pos2(x + 4.0, bar.max.y - 8.0)], Stroke::new(1.0, t.field_border));
                x += 10.0;
            }
        }
    }
    // [mic] | [snap] [link] | − [slider] +
    let zx = bar.max.x - 8.0 - 32.0 * 2.0 - ZOOM_SLIDER_W;
    let mut sx = zx - 12.0 - 32.0 * SWITCHES.len() as f32 - 10.0;
    for (i, (cmd, label, icon)) in SWITCHES.into_iter().enumerate() {
        if sx > x {
            button(app, ui, sx, cmd, label, icon, true);
        }
        sx += 32.0;
        if i == 0 {
            ui.painter().line_segment([pos2(sx + 4.0, bar.min.y + 8.0), pos2(sx + 4.0, bar.max.y - 8.0)], Stroke::new(1.0, t.field_border));
            sx += 10.0;
        }
    }
    ui.painter().line_segment([pos2(zx - 8.0, bar.min.y + 8.0), pos2(zx - 8.0, bar.max.y - 8.0)], Stroke::new(1.0, t.field_border));
    let [(out_cmd, out_label, out_icon), (in_cmd, in_label, in_icon)] = ZOOM;
    button(app, ui, zx, out_cmd, out_label, out_icon, false);
    button(app, ui, zx + 32.0 + ZOOM_SLIDER_W, in_cmd, in_label, in_icon, false);
    zoom_slider(app, ui, Rect::from_min_size(pos2(zx + 32.0, bar.min.y), vec2(ZOOM_SLIDER_W, bar.height())));
    if let Some(cmd) = clicked {
        let ctx = ui.ctx().clone();
        run_tool(app, &ctx, cmd);
    }
}

const ZOOM_SLIDER_W: f32 = 120.0;

/// The zoom slider: from the whole sequence in view (left) to frame by frame (right), on a
/// logarithmic scale.
fn zoom_slider(app: &mut FilmcraftApp, ui: &egui::Ui, r: Rect) {
    let t = app.tokens;
    let dur = app.session.active_sequence().map_or(60.0, |q| q.duration().seconds());
    let lo = crate::panels::timeline::simple::zoom_floor(dur, app.last_timeline_width).max(1e-3);
    let hi = 24_000f64.max(lo * 2.0);
    let v = &mut app.ui.timeline;
    let frac = ((v.target_pps.max(lo).ln() - lo.ln()) / (hi.ln() - lo.ln())).clamp(0.0, 1.0) as f32;
    let track = Rect::from_center_size(r.center(), vec2(r.width() - 8.0, 4.0));
    let resp = ui.interact(r, egui::Id::unique("simple-zoom-slider"), Sense::click_and_drag());
    let name = tl!("Zoom");
    resp.widget_info(|| egui::WidgetInfo::slider(true, f64::from(frac), name));
    app.auto.add_response("timeline.simple.zoom", &resp, name);
    if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
        let f = f64::from(((p.x - track.min.x) / track.width()).clamp(0.0, 1.0));
        let pps = (lo.ln() + f * (hi.ln() - lo.ln())).exp();
        let v = &mut app.ui.timeline;
        // zoom around the playhead, as the keys do
        let ph = app.session.playhead().seconds();
        let x = (ph - v.scroll) * v.pps;
        v.target_pps = pps;
        v.target_scroll = (ph - x / pps).max(0.0);
    }
    let p = ui.painter();
    p.rect_filled(track, 2.0, t.field_border);
    p.rect_filled(Rect::from_min_max(track.min, pos2(track.min.x + track.width() * frac, track.max.y)), 2.0, t.text_dim);
    p.circle_filled(pos2(track.min.x + track.width() * frac, track.center().y), 6.0, Color32::WHITE);
    crate::dock::paint_widget_focus(p, &resp, &t);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> filmcraft_engine::Session {
        let mut s = filmcraft_engine::Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        s
    }

    /// Every text style and shape is added as a selected graphic layer, with its look applied.
    #[test]
    fn every_tile_places_a_selected_graphic() {
        let mut s = session();
        let tiles: Vec<String> = TEXT_STYLES.iter().map(|t| format!("text:{}", t.id)).chain(SHAPES.iter().map(|sh| format!("shape:{}", sh.id))).collect();
        for what in tiles {
            let before = s.history.undo.len();
            let (clip, layer) = place(&mut s, &what, Spot::Picture([300.0, 200.0])).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert!(s.history.undo.len() > before, "{what} is an edit");
            assert_eq!(s.state.selection, vec![filmcraft_project::ClipId(clip)], "{what} is selected");
            assert_eq!(s.state.graphic_layers, vec![layer as usize], "{what}'s layer is selected");
        }
        assert!(place(&mut s, "shape:nope", Spot::Playhead).is_err());
    }

    /// A shape keeps the colour and the number of sides of its tile.
    #[test]
    fn a_shape_takes_its_tiles_look() {
        let mut s = session();
        let (clip, _) = place(&mut s, "shape:triangle", Spot::Playhead).unwrap();
        let q = s.active_sequence().unwrap();
        let it = q.find_item(filmcraft_project::ClipId(clip)).unwrap().1;
        let shape = it.effects.iter().find(|e| e.effect == "graphic_shape").unwrap();
        assert_eq!(shape.params["sides"].value, filmcraft_project::ParamValue::Float(3.0));
        assert_ne!(shape.params["fill_color"].value, filmcraft_project::find_effect("graphic_shape").unwrap().param("fill_color").unwrap().default);
    }
}
