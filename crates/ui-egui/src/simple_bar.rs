//! The category bar of the Simple workspace: one large button for each thing a beginner looks for.

use egui::{Rect, Sense, pos2, vec2};

use crate::FilmcraftApp;
use crate::dock::PanelKind;
use crate::icons::{self, Icon};
use crate::state::Tool;
use crate::theme::Tokens;

/// Name of the workspace that shows the bar.
pub const WORKSPACE: &str = "Simple";
/// Height of the bar.
pub const HEIGHT: f32 = 54.0;

/// (id, label, icon, panel, top folders of the Effects panel to keep). The label is the English
/// source text; the interface language's catalog translates it (`i18n::t`).
type Category = (&'static str, &'static str, Icon, PanelKind, &'static [&'static str]);

const CATEGORIES: [Category; 7] = [
    ("media", "Media", Icon::Film, PanelKind::Project, &[]),
    ("audio", "Audio", Icon::Audio, PanelKind::Effects, &["Audio Effects", "Audio Transitions"]),
    ("text", "Text", Icon::Type, PanelKind::EssentialGraphics, &[]),
    ("captions", "Captions", Icon::Captions, PanelKind::Text, &[]),
    ("effects", "Effects", Icon::Fx, PanelKind::Effects, &["Video Effects"]),
    ("transitions", "Transitions", Icon::Slide, PanelKind::Effects, &["Video Transitions"]),
    ("color", "Color", Icon::Adjust, PanelKind::LumetriColor, &[]),
];

pub fn show(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect) {
    let t = app.tokens;
    ui.painter().rect_filled(rect, 0.0, t.header_bg);
    let mut x = rect.min.x + 6.0;
    for (id, label, icon, panel, folders) in CATEGORIES {
        let r = Rect::from_min_size(pos2(x, rect.min.y + 3.0), vec2(78.0, HEIGHT - 6.0));
        let resp = ui.interact(r, egui::Id::unique(("simple-bar", id)), Sense::click());
        app.auto.add(&format!("simplebar.{id}"), r, label);
        let shown = crate::i18n::t(label);
        let active = app.ui.simple_category == id;
        if active || resp.hovered() {
            ui.painter().rect_filled(r, 6.0, t.hover);
        }
        let color = if active { t.accent } else { t.text };
        icons::paint(ui.painter(), Rect::from_center_size(pos2(r.center().x, r.min.y + 15.0), vec2(20.0, 20.0)), icon, color);
        ui.painter().text(pos2(r.center().x, r.max.y - 10.0), egui::Align2::CENTER_CENTER, shown, Tokens::ui(12.0), color);
        if resp.clicked() {
            app.ui.simple_category = id.to_string();
            app.ui.effects_only = folders.iter().map(|f| f.to_string()).collect();
            app.ui.effects_search.clear();
            for f in folders {
                if !app.ui.expanded_fx.iter().any(|k| k == f) {
                    app.ui.expanded_fx.push(f.to_string());
                }
            }
            app.show_panel(panel);
        }
        x += 82.0;
    }
}

/// Whether the Simple workspace is the one on screen.
pub fn active(app: &FilmcraftApp) -> bool {
    app.ui.mode == crate::state::Mode::Edit && app.ui.workspace == WORKSPACE
}

/// The tool the Program monitor's picture works with. In the Simple workspace a click on the
/// picture always selects, as in phone editors, whatever timeline tool (Track Select, Ripple,
/// Razor…) is armed; the drawing tools and the Hand and Zoom tools keep their own behaviour.
pub fn monitor_tool(app: &FilmcraftApp) -> Tool {
    let tool = app.ui.tool;
    if active(app) && !matches!(tool, Tool::Selection | Tool::Type | Tool::VerticalType | Tool::Rectangle | Tool::Ellipse | Tool::Pen | Tool::Hand | Tool::Zoom)
    {
        Tool::Selection
    } else {
        tool
    }
}

/// How close (in points) the pointer must be to a handle on the Program monitor to take hold of
/// it: `normal`, or larger in the Simple workspace, whose handles are drawn larger too.
pub fn grab_radius(app: &FilmcraftApp, normal: f32) -> f32 {
    if active(app) { normal.max(HANDLE_GRAB) } else { normal }
}

/// The Simple workspace's handles: round, white and large, easy to see and to take hold of.
pub const HANDLE_RADIUS: f32 = 7.0;
pub const HANDLE_GRAB: f32 = 14.0;

/// Draw one of the Simple workspace's round handles at `at`.
pub fn paint_handle(painter: &egui::Painter, at: egui::Pos2, radius: f32, accent: egui::Color32) {
    painter.circle_filled(at + vec2(0.0, 1.0), radius + 1.0, egui::Color32::from_black_alpha(90));
    painter.circle_filled(at, radius, egui::Color32::WHITE);
    painter.circle_stroke(at, radius, egui::Stroke::new(1.5, accent));
}
