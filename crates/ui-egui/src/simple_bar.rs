//! The category bar of the Simple workspace: one large button for each thing a beginner looks for.

use egui::{Rect, Sense, pos2, vec2};

use crate::FilmcraftApp;
use crate::dock::PanelKind;
use crate::icons::{self, Icon};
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
