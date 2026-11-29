//! The Simple workspace: a beginner's arrangement of the editor (`crate::simple_lib` draws its
//! library and timeline toolbar), and how the Program monitor behaves in it.

use egui::vec2;

use crate::FilmcraftApp;
use crate::state::Tool;

/// Name of the workspace.
pub const WORKSPACE: &str = "Simple";

/// Whether the Simple workspace was on screen in the last frame, for code with no `FilmcraftApp`
/// at hand (panel titles).
static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Record whether the Simple workspace is on screen; once per frame, before the panels draw.
pub fn set_on(on: bool) {
    ON.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the Simple workspace is on screen (see [`set_on`]).
pub fn is_on() -> bool {
    ON.load(std::sync::atomic::Ordering::Relaxed)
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
