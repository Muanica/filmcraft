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
const CATEGORIES: [(&str, &str, Icon); 8] = [
    ("media", "Media", Icon::Film),
    ("audio", "Audio", Icon::Audio),
    ("text", "Text", Icon::Type),
    ("shapes", "Shapes", Icon::Square),
    ("effects", "Effects", Icon::Fx),
    ("transitions", "Transitions", Icon::Slide),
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
    let (command, props) = if let Some(id) = what.strip_prefix("text:") {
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
    session.execute("graphics.selectLayer", json!({"clip": clip, "layers": [layer]})).map_err(|e| e.to_string())?;
    Ok((clip, layer))
}

fn place_ui(app: &mut FilmcraftApp, what: &str, spot: Spot) {
    match place(&mut app.session, what, spot) {
        // a new graphic goes on a track above the others: scroll the Timeline's video tracks to
        // the top, where it is (the layout clamps the scroll to its largest value)
        Ok(_) => app.ui.timeline.v_scroll = f32::MAX,
        Err(e) => app.ui.status = e,
    }
}

/// The library: the category tabs over the chosen category.
pub fn show(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect) {
    let t = app.tokens;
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
        ui.painter().text(pos2(r.center().x, r.max.y - 10.0), Align2::CENTER_CENTER, shown, Tokens::ui(11.5), color);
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
        "audio" => crate::panels::effects::show(app, &mut child, body),
        "text" => text_tiles(app, &mut child, body),
        "shapes" => shape_tiles(app, &mut child, body),
        "effects" => effect_grid(app, &mut child, body, EffectKind::Video),
        "transitions" => effect_grid(app, &mut child, body, EffectKind::VideoTransition),
        "captions" => crate::panels::text::show(app, &mut child, body),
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
    let defs: Vec<&'static EffectDef> = filmcraft_project::effect_defs()
        .iter()
        .filter(|d| d.kind == kind && crate::simple_fx::listed(d))
        .filter(|d| q.trim().is_empty() || crate::i18n::matches_query(crate::i18n::t(d.name), q.trim()) || crate::i18n::matches_query(d.name, q.trim()))
        .collect();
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
    let clips = if is_transition || !app.session.state.selection.is_empty() { None } else { clip_at_playhead(app).map(|c| json!([c])) };
    let params = crate::simple_fx::apply_params(app, id, clips);
    match app.session.execute("effects.apply", params) {
        Ok(_) => {}
        Err(_) if is_transition => app.ui.status = tl!("Put the playhead on a cut between two clips, or drag the transition onto the cut").to_string(),
        Err(_) => app.ui.status = tl!("Click a clip on the timeline first, or drag the effect onto it").to_string(),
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

/// (command, label, icon) of the toolbar's buttons, left to right; `None` is a divider.
const TOOLS: [Option<(&str, &str, Icon)>; 7] = [
    Some(("edit.undo", "Undo", Icon::Undo)),
    Some(("edit.redo", "Redo", Icon::Redo)),
    None,
    Some(("sequence.addEdit", "Split", Icon::Razor)),
    Some(("edit.rippleDelete", "Delete", Icon::Trash)),
    Some(("edit.duplicate", "Duplicate", Icon::NewItem)),
    None,
];
const ZOOM: [(&str, &str, Icon); 2] = [("view.zoomOut", "Zoom Out", Icon::Zoom), ("view.zoomIn", "Zoom In", Icon::Plus)];

fn toolbar(app: &mut FilmcraftApp, ui: &mut egui::Ui, bar: Rect) {
    let t = app.tokens;
    ui.painter().rect_filled(bar, 0.0, t.header_bg);
    ui.painter().line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, t.field_border));
    let mut clicked: Option<&str> = None;
    let mut x = bar.min.x + 8.0;
    let mut button = |app: &mut FilmcraftApp, ui: &egui::Ui, x: f32, cmd: &'static str, label: &str, icon: Icon| {
        let r = Rect::from_center_size(pos2(x + 14.0, bar.center().y), vec2(28.0, 28.0));
        let enabled = cmd.starts_with("view.") || app.session.is_enabled(cmd);
        let resp = ui.interact(r, egui::Id::unique(("simple-tool", cmd)), if enabled { Sense::click() } else { Sense::hover() });
        let name = crate::i18n::t(label);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
        app.auto.add_response(&format!("simple.toolbar.{cmd}"), &resp, name);
        if enabled && resp.hovered() {
            ui.painter().rect_filled(r, 4.0, t.hover);
        }
        let color = if enabled { t.text } else { t.text_dim.gamma_multiply(0.6) };
        if cmd == "view.zoomOut" {
            // a minus beside Zoom In's plus (the icon set has no minus)
            ui.painter().line_segment([r.center() - vec2(6.0, 0.0), r.center() + vec2(6.0, 0.0)], Stroke::new(1.6, color));
        } else {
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
                button(app, ui, x, cmd, label, icon);
                x += 32.0;
            }
            None => {
                ui.painter().line_segment([pos2(x + 4.0, bar.min.y + 8.0), pos2(x + 4.0, bar.max.y - 8.0)], Stroke::new(1.0, t.field_border));
                x += 10.0;
            }
        }
    }
    // − [slider] +
    let x = bar.max.x - 8.0 - 32.0 * 2.0 - ZOOM_SLIDER_W;
    let [(out_cmd, out_label, out_icon), (in_cmd, in_label, in_icon)] = ZOOM;
    button(app, ui, x, out_cmd, out_label, out_icon);
    button(app, ui, x + 32.0 + ZOOM_SLIDER_W, in_cmd, in_label, in_icon);
    zoom_slider(app, ui, Rect::from_min_size(pos2(x + 32.0, bar.min.y), vec2(ZOOM_SLIDER_W, bar.height())));
    if let Some(cmd) = clicked {
        let ctx = ui.ctx().clone();
        match cmd {
            // the main track closes the gap a delete or a duplicate leaves
            "edit.rippleDelete" => crate::panels::timeline::simple::delete_selection(app),
            "edit.duplicate" => {
                if let Err(e) = app.session.execute("timeline.magnetic", json!({"command": "edit.duplicate", "params": {}})) {
                    app.ui.status = e.to_string();
                }
            }
            _ => {
                // Split cuts the selected clips at the playhead, or every track's clip there when none is selected
                let cmd = if cmd == "sequence.addEdit" && app.session.state.selection.is_empty() { "sequence.addEditAllTracks" } else { cmd };
                if let Err(e) = crate::menus::invoke(app, &ctx, cmd, json!({})) {
                    app.ui.status = e;
                }
            }
        }
    }
}

const ZOOM_SLIDER_W: f32 = 120.0;

/// The zoom slider: from the whole sequence in view (left) to frame by frame (right), on a
/// logarithmic scale.
fn zoom_slider(app: &mut FilmcraftApp, ui: &egui::Ui, r: Rect) {
    let t = app.tokens;
    let dur = app.session.active_sequence().map_or(60.0, |q| q.duration().seconds());
    let lo = crate::panels::timeline::min_pps(dur, app.last_timeline_width).max(1e-3);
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
