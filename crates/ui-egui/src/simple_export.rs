//! The Simple workspace's Export window: a name, a folder, two sizes and one button, then the
//! progress and where the video went. It exports with the quickest preset (hardware encoding and
//! GPU rendering where the computer has them) at a size that follows the sequence's shape, so a
//! vertical video stays vertical. Advanced… opens the full Export mode.
//!
//! Automation ids: `simple.export.name`, `.folder`, `.size.720`, `.size.1080`, `.quality.<0|1|2>`,
//! `.fps.<sequence|24|25|30|60>`, `.start`,
//! `.advanced`, `.cancel`, `.open_folder`, `.close`.

use egui::{Color32, Frame, Margin, ProgressBar, RichText};
use serde_json::{Value, json};

use crate::FilmcraftApp;
use crate::native_dialogs::FileDialog;
use crate::panels::file_dialogs::{button, modal_frame};

/// The window's state (kept on the app between frames).
#[derive(Default)]
pub struct SimpleExport {
    pub open: bool,
    name: String,
    folder: String,
    /// The shorter side of the picture: 720 or 1080.
    short_side: u32,
    /// Bit rate: 0 smaller file, 1 recommended, 2 better picture.
    quality: u8,
    /// Frames per second; none: the sequence's own.
    fps: Option<f64>,
    job: Option<u64>,
    /// The finished export's job as `jobs.list` gave it.
    finished: Option<Value>,
}

/// Open the window (the header's Export button in the Simple workspace).
pub fn open(app: &mut FilmcraftApp) {
    if app.simple_export.job.is_some() && app.simple_export.finished.is_none() {
        app.simple_export.open = true;
        return;
    }
    let folder = if app.simple_export.folder.is_empty() { default_folder(app) } else { app.simple_export.folder.clone() };
    let project = app.session.project.name.trim().to_string();
    let e = &mut app.simple_export;
    e.folder = folder;
    e.name = if project.is_empty() || project == "Untitled" { tl!("My video").to_string() } else { project };
    if e.short_side == 0 {
        e.short_side = 720;
        e.quality = 1;
    }
    e.job = None;
    e.finished = None;
    e.open = true;
}

/// The Videos folder when there is one, else where FilmCraft exports by default.
fn default_folder(app: &FilmcraftApp) -> String {
    if let Some(home) = filmcraft_engine::media_browser::std_home_dir() {
        let videos = std::path::Path::new(&home).join("Videos");
        if videos.is_dir() {
            return videos.to_string_lossy().into_owned();
        }
    }
    filmcraft_engine::export_tools::default_export_dir(&app.session).to_string_lossy().into_owned()
}

/// The export's picture size for a sequence of `w`×`h`: the shorter side `short` (never larger
/// than the sequence's), the other in the sequence's proportions, both even.
pub fn output_size(w: u32, h: u32, short: u32) -> (u32, u32) {
    let (w, h) = (w.max(2), h.max(2));
    let short = short.min(w.min(h));
    let even = |x: f64| ((x / 2.0).round() as u32).max(1) * 2;
    if w >= h {
        (even(f64::from(w) * f64::from(short) / f64::from(h)), even(f64::from(short)))
    } else {
        (even(f64::from(short)), even(f64::from(h) * f64::from(short) / f64::from(w)))
    }
}

/// A bitrate for `w`×`h`: 4 Mbps at 1280×720, in proportion to the picture's area.
pub fn bitrate_kbps(w: u32, h: u32) -> u32 {
    let area = f64::from(w) * f64::from(h) / (1280.0 * 720.0);
    ((4000.0 * area).round() as u32).clamp(1500, 12_000)
}

/// The bit rate for quality `q` (0 smaller file, 1 recommended, 2 better picture).
pub fn scaled_kbps(kbps: u32, q: u8) -> u32 {
    match q {
        0 => kbps * 3 / 5,
        2 => kbps * 8 / 5,
        _ => kbps,
    }
}

/// About how many megabytes a video of `secs` seconds at `kbps` (picture) and 192 kbps (sound) takes.
pub fn estimated_mb(secs: f64, kbps: u32) -> f64 {
    secs.max(0.0) * f64::from(kbps + 192) / 8.0 / 1000.0
}

/// `folder/name.mp4`, or `name (2).mp4`… when that file exists.
fn free_path(folder: &str, name: &str) -> String {
    let safe = filmcraft_engine::export_tools::file_safe(if name.trim().is_empty() { tl!("My video") } else { name.trim() });
    let dir = std::path::Path::new(folder);
    let mut path = dir.join(format!("{safe}.mp4"));
    let mut n = 2;
    while path.exists() && n < 1000 {
        path = dir.join(format!("{safe} ({n}).mp4"));
        n += 1;
    }
    path.to_string_lossy().into_owned()
}

fn start(app: &mut FilmcraftApp) {
    let Some((w, h)) = app.session.active_sequence().map(|q| (q.settings.width, q.settings.height)) else {
        app.ui.status = tl!("Open a sequence first").into();
        return;
    };
    let (w, h) = output_size(w, h, app.simple_export.short_side);
    let path = free_path(&app.simple_export.folder, &app.simple_export.name);
    let kbps = scaled_kbps(bitrate_kbps(w, h), app.simple_export.quality);
    let mut params = json!({
        "path": path,
        "preset": filmcraft_engine::export::presets::FAST_PRESET,
        "width": w,
        "height": h,
        "bitrateKbps": kbps,
        "maxBitrateKbps": kbps + kbps / 2,
        // the built-in encoder's fast settings: about a quarter faster without a graphics chip's
        // encoder, and the same picture within 0.1 dB at this bit rate
        "h264Fast": true,
    });
    if let Some(fps) = app.simple_export.fps {
        params["fps"] = json!(fps);
    }
    match app.session.execute("file.exportMedia", params) {
        Ok(r) => app.simple_export.job = r["job"].as_u64(),
        Err(e) => app.ui.status = e.to_string(),
    }
}

/// The job's entry in `jobs.list`.
fn job_state(app: &mut FilmcraftApp, id: u64) -> Option<Value> {
    let list = app.session.execute("jobs.list", json!({})).ok()?;
    list.as_array()?.iter().find(|j| j["id"].as_u64() == Some(id)).cloned()
}

/// Draw the window when it is open.
pub fn show(app: &mut FilmcraftApp, ctx: &egui::Context) {
    if !app.simple_export.open {
        return;
    }
    let t = app.tokens;
    let running = match (app.simple_export.job, &app.simple_export.finished) {
        (Some(id), None) => {
            let state = job_state(app, id);
            if state.as_ref().is_some_and(|s| s["finished"].as_bool() == Some(true)) {
                app.simple_export.finished = state.clone();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            state
        }
        _ => None,
    };
    let r = egui::Modal::new(egui::Id::unique("simple-export-modal")).frame(modal_frame(&t)).show(ctx, |ui| {
        ui.set_width(460.0);
        Frame::new().inner_margin(Margin { left: 28, right: 28, top: 24, bottom: 20 }).show(ui, |ui| {
            ui.label(RichText::new(tl!("Export video")).size(18.0).strong().color(t.text));
            ui.add_space(10.0);
            if let Some(done) = app.simple_export.finished.clone() {
                finished(app, ui, &done);
            } else if let Some(state) = running {
                progress(app, ui, &state);
            } else {
                form(app, ui);
            }
        });
    });
    // Escape or a click outside closes the window, not a running export (it goes on in the background)
    if r.should_close() && (app.simple_export.job.is_none() || app.simple_export.finished.is_some()) {
        app.simple_export.open = false;
    }
}

fn form(app: &mut FilmcraftApp, ui: &mut egui::Ui) {
    let t = app.tokens;
    ui.label(RichText::new(tl!("Name")).size(12.5).color(t.text_dim));
    let name = ui.add(egui::TextEdit::singleline(&mut app.simple_export.name).desired_width(f32::INFINITY).font(egui::TextStyle::Body));
    app.auto.add_response("simple.export.name", &name, tl!("Name"));
    ui.add_space(8.0);
    ui.label(RichText::new(tl!("Folder")).size(12.5).color(t.text_dim));
    ui.horizontal(|ui| {
        ui.add(egui::Label::new(RichText::new(&app.simple_export.folder).size(12.5).color(t.text)).truncate()).on_hover_text(&app.simple_export.folder);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(app, ui, "simple.export.folder", tl!("Change…"), false) {
                let at = Some(app.simple_export.folder.clone());
                app.pick_ui(FileDialog::Folder { at }, |app, paths| {
                    if let Some(p) = paths.into_iter().next() {
                        app.simple_export.folder = p;
                    }
                });
            }
        });
    });
    ui.add_space(10.0);
    ui.label(RichText::new(tl!("Size")).size(12.5).color(t.text_dim));
    ui.horizontal(|ui| {
        for (short, label, hint) in [(720, tl!("720p"), tl!("faster")), (1080, tl!("1080p"), tl!("sharper"))] {
            let text = format!("{label} — {hint}");
            let r = ui.radio(app.simple_export.short_side == short, RichText::new(&text).size(13.0));
            app.auto.add_response(&format!("simple.export.size.{short}"), &r, &text);
            if r.clicked() {
                app.simple_export.short_side = short;
            }
        }
    });
    ui.add_space(10.0);
    ui.label(RichText::new(tl!("Bit rate")).size(12.5).color(t.text_dim));
    ui.horizontal(|ui| {
        for (q, label) in [(0u8, tl!("Smaller file")), (1, tl!("Recommended")), (2, tl!("Better picture"))] {
            let r = ui.radio(app.simple_export.quality == q, RichText::new(label).size(13.0));
            app.auto.add_response(&format!("simple.export.quality.{q}"), &r, label);
            if r.clicked() {
                app.simple_export.quality = q;
            }
        }
    });
    ui.add_space(10.0);
    let seq_fps = app.session.active_sequence().map_or(30.0, |q| q.settings.frame_rate.as_f64());
    ui.label(RichText::new(tl!("Frame rate")).size(12.5).color(t.text_dim));
    ui.horizontal(|ui| {
        let own = tlf!("As the video ({fps})", fps = format!("{:.3}", seq_fps).trim_end_matches('0').trim_end_matches('.').to_string());
        let r = ui.radio(app.simple_export.fps.is_none(), RichText::new(&own).size(13.0));
        app.auto.add_response("simple.export.fps.sequence", &r, &own);
        if r.clicked() {
            app.simple_export.fps = None;
        }
        for fps in [24.0, 25.0, 30.0, 60.0] {
            let text = format!("{fps:.0}");
            let r = ui.radio(app.simple_export.fps == Some(fps), RichText::new(&text).size(13.0));
            app.auto.add_response(&format!("simple.export.fps.{text}"), &r, &text);
            if r.clicked() {
                app.simple_export.fps = Some(fps);
            }
        }
    });
    ui.label(RichText::new(tl!("MP4 video (H.264), the format every phone and computer plays")).size(11.5).color(t.text_faint));
    // what the file will be: its length and about how big it is
    if let Some((w, h, secs)) = app.session.active_sequence().map(|q| (q.settings.width, q.settings.height, q.duration().seconds())) {
        let (w, h) = output_size(w, h, app.simple_export.short_side);
        let mb = estimated_mb(secs, scaled_kbps(bitrate_kbps(w, h), app.simple_export.quality));
        ui.add_space(8.0);
        let line = tlf!("Length: {secs} s · Size: about {mb} MB", secs = format!("{secs:.0}"), mb = format!("{:.0}", mb.max(1.0)));
        ui.label(RichText::new(line).size(12.5).color(t.text_dim));
    }
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        if button(app, ui, "simple.export.advanced", tl!("Advanced…"), false) {
            app.simple_export.open = false;
            advanced(app);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(app, ui, "simple.export.start", tl!("Export"), true) {
                start(app);
            }
            if button(app, ui, "simple.export.close", tl!("Cancel"), false) {
                app.simple_export.open = false;
            }
        });
    });
}

fn progress(app: &mut FilmcraftApp, ui: &mut egui::Ui, state: &Value) {
    let t = app.tokens;
    let fraction = state["progress"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
    let left = match state["etaSeconds"].as_f64() {
        Some(s) if s >= 60.0 => tlf!("about {n} min left", n = (s / 60.0).ceil() as u64),
        Some(s) => tlf!("about {n} s left", n = s.ceil() as u64),
        None => String::new(),
    };
    ui.label(RichText::new(tl!("Exporting… you can keep editing.")).size(13.5).color(t.text));
    ui.add_space(8.0);
    // a finite width: the bar does not clamp an infinite one to the space it has, as text fields do
    let bar = ui.add(ProgressBar::new(fraction).show_percentage().desired_width(ui.available_width()));
    app.auto.add_response("simple.export.progress", &bar, tl!("Exporting"));
    ui.label(RichText::new(left).size(12.0).color(t.text_dim));
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        if button(app, ui, "simple.export.cancel", tl!("Stop"), false)
            && let Some(id) = app.simple_export.job
        {
            if let Err(e) = app.session.execute("jobs.cancel", json!({"job": id})) {
                app.ui.status = e.to_string();
            }
            app.simple_export.job = None;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(app, ui, "simple.export.close", tl!("Hide"), false) {
                app.simple_export.open = false;
            }
        });
    });
}

fn finished(app: &mut FilmcraftApp, ui: &mut egui::Ui, done: &Value) {
    let t = app.tokens;
    let result = &done["result"];
    let path = result["path"].as_str().unwrap_or_default().to_string();
    if let Some(e) = result["error"].as_str() {
        ui.label(RichText::new(tl!("The export did not finish.")).size(14.0).strong().color(t.text));
        ui.label(RichText::new(e).size(12.0).color(t.text_dim));
    } else {
        ui.label(RichText::new(format!("✔  {}", tl!("Your video is ready!"))).size(15.0).strong().color(Color32::from_rgb(0x3d, 0xbf, 0x6e)));
        ui.add_space(4.0);
        ui.label(RichText::new(&path).size(12.0).color(t.text_dim));
        // which part of the computer encoded it: the graphics chip or the processor
        let by = match result["encoder"].as_str() {
            Some("software") | None => tl!("the processor").to_string(),
            Some(hw) => tlf!("the graphics chip ({hw})", hw),
        };
        let secs = result["seconds"].as_f64().unwrap_or(0.0);
        ui.label(RichText::new(tlf!("Done in {s} s, encoded by {by}.", s = secs.round() as u64, by)).size(12.0).color(t.text_dim));
    }
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        if !path.is_empty() && button(app, ui, "simple.export.open_folder", tl!("Show in folder"), false) {
            let ctx = ui.ctx().clone();
            if let Err(e) = crate::panels::menu_dialogs::open_path(app, &ctx, &path, true) {
                app.ui.status = e;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if button(app, ui, "simple.export.close", tl!("Close"), true) {
                app.simple_export.open = false;
                app.simple_export.job = None;
                app.simple_export.finished = None;
            }
        });
    });
}

/// The full Export mode, with the quickest preset unless another was chosen.
pub fn advanced(app: &mut FilmcraftApp) {
    app.ui.mode = crate::state::Mode::Export;
    use filmcraft_engine::export::presets::{DEFAULT_PRESET, FAST_PRESET, find_builtin};
    if app.ui.export.preset == DEFAULT_PRESET
        && let Some(fast) = find_builtin(FAST_PRESET)
    {
        app.ui.export.preset = FAST_PRESET.into();
        app.ui.export.settings = fast.settings;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_follows_the_sequences_shape_without_growing_it() {
        let landscape = output_size(1920, 1080, 720);
        assert_eq!(landscape.1, 720);
        assert!(landscape.0 > landscape.1, "landscape stays landscape");
        let portrait = output_size(1080, 1920, 720);
        assert!(portrait.1 > portrait.0, "a vertical video stays vertical");
        assert_eq!(portrait.0, 720);
        let small = output_size(854, 480, 1080);
        assert!(small.0 <= 854 && small.1 <= 480, "never larger than the sequence");
        let odd = output_size(1000, 563, 720);
        assert!(odd.0.is_multiple_of(2) && odd.1.is_multiple_of(2), "even sizes");
        assert!(bitrate_kbps(1920, 1080) > bitrate_kbps(1280, 720));
    }
}
