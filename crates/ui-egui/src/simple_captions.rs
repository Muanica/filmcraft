//! Automatic captions in the Simple workspace: one button that listens to the sequence's sound,
//! writes what is said and lays it out as captions, without freezing the editor.
//!
//! The audio is read on the session (`filmcraft_engine::transcript::prepare`, quick); the speech
//! recognition, the slow part, runs on a worker thread with a progress bar and a Stop button; the
//! results are stored with `transcript.set` and turned into a caption track with
//! `transcript.createCaptions`. Below the button, the Text panel edits the captions.
//! Automation ids: `simple.captions.create`, `simple.captions.stop`, `simple.captions.lang.<code>`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use egui::{Align2, Color32, Rect, Sense, pos2, vec2};
use filmcraft_project::{ItemId, Transcript};
use serde_json::json;

use crate::FilmcraftApp;
use crate::theme::Tokens;

/// The spoken languages offered, as (code, label); the first is the default.
const LANGUAGES: [(&str, &str); 3] = [("pt", "Portuguese"), ("en", "English"), ("auto", "Detect")];

/// A transcription running on a worker thread.
#[derive(Default)]
struct Job {
    progress: f32,
    result: Option<Result<Vec<(ItemId, Transcript)>, String>>,
}

#[derive(Clone)]
struct Running {
    job: Arc<Mutex<Job>>,
    stop: Arc<AtomicBool>,
}

fn job_id() -> egui::Id {
    egui::Id::unique("simple-captions-job")
}

fn lang_id() -> egui::Id {
    egui::Id::unique("simple-captions-language")
}

/// The media items behind the sequence's enabled sound: what the captions are made from.
fn sound_items(app: &FilmcraftApp) -> Vec<u64> {
    let Some(q) = app.session.active_sequence() else { return Vec::new() };
    let mut items: Vec<u64> = q.audio_tracks.iter().filter(|t| !t.muted).flat_map(|t| t.items.iter()).filter(|i| i.enabled).map(|i| i.item.0).collect();
    items.sort_unstable();
    items.dedup();
    items
}

/// Start transcribing in `language`.
fn start(app: &mut FilmcraftApp, ctx: &egui::Context, language: &str) {
    let items = sound_items(app);
    if items.is_empty() {
        app.ui.status = tl!("There is no sound in the timeline to make captions from").to_string();
        return;
    }
    let prepared = match filmcraft_engine::transcript::prepare(&app.session, &json!({"items": items, "language": language, "diarize": false})) {
        Ok(p) => p,
        Err(e) => {
            app.ui.status = e.to_string();
            return;
        }
    };
    let running = Running { job: Arc::new(Mutex::new(Job::default())), stop: Arc::new(AtomicBool::new(false)) };
    let (job, stop, repaint) = (running.job.clone(), running.stop.clone(), ctx.clone());
    let work = move || {
        let mut report = |f: f32, _: &str| {
            if let Ok(mut j) = job.lock() {
                j.progress = f;
            }
            repaint.request_repaint();
            !stop.load(Ordering::Relaxed)
        };
        let result = prepared.run(&mut report);
        if let Ok(mut j) = job.lock() {
            j.result = Some(result);
        }
        repaint.request_repaint();
    };
    // the recognition takes a while on a slow computer: off the editor's thread where there is one
    #[cfg(not(target_arch = "wasm32"))]
    {
        if std::thread::Builder::new().name("captions".into()).spawn(work).is_err() {
            app.ui.status = tl!("Could not start the captions").to_string();
            return;
        }
    }
    #[cfg(target_arch = "wasm32")]
    work();
    ctx.data_mut(|d| d.insert_temp(job_id(), Some(running)));
}

/// Store a finished job's transcripts and lay out the captions. Called every frame the library
/// shows, whichever category is open, so a finished job is picked up.
pub fn poll(app: &mut FilmcraftApp, ctx: &egui::Context) {
    let Some(running) = ctx.data(|d| d.get_temp::<Option<Running>>(job_id())).flatten() else { return };
    let result = running.job.lock().ok().and_then(|mut j| j.result.take());
    let Some(result) = result else { return };
    ctx.data_mut(|d| d.insert_temp::<Option<Running>>(job_id(), None));
    let done = match result {
        Ok(done) => done,
        // a stop is the user's choice, not an error
        Err(_) if running.stop.load(Ordering::Relaxed) => {
            app.ui.status = tl!("Captions stopped").to_string();
            return;
        }
        Err(e) => {
            app.ui.status = e;
            return;
        }
    };
    for (item, tr) in done {
        let Ok(t) = serde_json::to_value(&tr) else { continue };
        if let Err(e) = app.session.execute("transcript.set", json!({"item": item.0, "transcript": t})) {
            app.ui.status = e.to_string();
            return;
        }
    }
    match app.session.execute("transcript.createCaptions", json!({"maxChars": 32, "lines": 2})) {
        Ok(_) => app.ui.status = tl!("Captions created: check the words in the list below").to_string(),
        Err(e) => app.ui.status = e.to_string(),
    }
}

/// The Captions category: the language, the create button (or the progress while it works),
/// then the Text panel to edit the captions.
pub fn show(app: &mut FilmcraftApp, ui: &mut egui::Ui, rect: Rect) {
    let t = app.tokens;
    let ctx = ui.ctx().clone();
    let running = ctx.data(|d| d.get_temp::<Option<Running>>(job_id())).flatten();
    let available = app.session.transcriber.is_some() || filmcraft_engine::transcript::speech_available();
    let lang: String = ctx.data(|d| d.get_temp::<String>(lang_id())).unwrap_or_else(|| LANGUAGES[0].0.to_string());
    let head = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2((rect.width() - 16.0).max(0.0), 92.0));
    let p = ui.painter();
    p.rect_filled(head, 6.0, t.panel_bg);
    p.text(head.min + vec2(10.0, 14.0), Align2::LEFT_CENTER, tl!("Automatic captions"), Tokens::semibold(13.0), t.text);
    // the spoken language
    let mut x = head.min.x + 10.0;
    let y = head.min.y + 38.0;
    p.text(pos2(x, y), Align2::LEFT_CENTER, tl!("Language:"), Tokens::ui(11.5), t.text_dim);
    x += 70.0;
    for (code, label) in LANGUAGES {
        let name = crate::i18n::t(label);
        let w = ui.painter().layout_no_wrap(name.to_string(), Tokens::ui(11.5), t.text).size().x + 16.0;
        let r = Rect::from_min_size(pos2(x, y - 10.0), vec2(w, 20.0));
        let resp = ui.interact(r, egui::Id::unique(("simple-captions-lang", code)), Sense::click());
        let on = lang == code;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
        app.auto.add_response(&format!("simple.captions.lang.{code}"), &resp, name);
        ui.painter().rect_filled(
            r,
            10.0,
            if on {
                t.accent
            } else if resp.hovered() {
                t.hover
            } else {
                t.field_bg
            },
        );
        ui.painter().text(r.center(), Align2::CENTER_CENTER, name, Tokens::ui(11.5), if on { Color32::WHITE } else { t.text });
        crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
        if resp.clicked() {
            ctx.data_mut(|d| d.insert_temp(lang_id(), code.to_string()));
        }
        x += w + 6.0;
    }
    let button = Rect::from_min_size(pos2(head.min.x + 10.0, head.max.y - 36.0), vec2(head.width() - 20.0, 28.0));
    match running {
        Some(r) => {
            // the progress, and a way out
            let f = r.job.lock().map(|j| j.progress).unwrap_or(0.0).clamp(0.0, 1.0);
            let stop = Rect::from_min_size(pos2(button.max.x - 70.0, button.min.y), vec2(70.0, button.height()));
            let bar = Rect::from_min_max(button.min, pos2(stop.min.x - 8.0, button.max.y));
            ui.painter().rect_filled(bar, 4.0, t.field_bg);
            ui.painter().rect_filled(Rect::from_min_max(bar.min, pos2(bar.min.x + bar.width() * f, bar.max.y)), 4.0, t.accent);
            ui.painter().text(bar.center(), Align2::CENTER_CENTER, format!("{} {:.0}%", tl!("Listening…"), f * 100.0), Tokens::ui(11.5), Color32::WHITE);
            let resp = ui.interact(stop, egui::Id::unique("simple-captions-stop"), Sense::click());
            let name = tl!("Stop");
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            app.auto.add_response("simple.captions.stop", &resp, name);
            ui.painter().rect_filled(stop, 4.0, if resp.hovered() { t.hover } else { t.field_bg });
            ui.painter().text(stop.center(), Align2::CENTER_CENTER, name, Tokens::ui(11.5), t.text);
            if resp.clicked() {
                r.stop.store(true, Ordering::Relaxed);
            }
        }
        None => {
            let name = tl!("Create captions from the sound");
            let resp = ui.interact(button, egui::Id::unique("simple-captions-create"), if available { Sense::click() } else { Sense::hover() });
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, available, name));
            app.auto.add_response("simple.captions.create", &resp, name);
            let fill = if !available {
                t.separator
            } else if resp.hovered() {
                t.accent_hover
            } else {
                t.accent
            };
            ui.painter().rect_filled(button, 6.0, fill);
            ui.painter().text(button.center(), Align2::CENTER_CENTER, name, Tokens::semibold(12.0), if available { Color32::WHITE } else { t.text_dim });
            crate::dock::paint_widget_focus(ui.painter(), &resp, &t);
            if !available {
                // said in the panel, not only in a tooltip: the button can't be pressed
                ui.painter().text(
                    pos2(head.min.x + 10.0, head.max.y + 10.0),
                    Align2::LEFT_CENTER,
                    tl!("This copy of FilmCraft has no speech recognition: write the captions by hand below."),
                    Tokens::ui(11.0),
                    t.text_dim,
                );
            } else if resp.clicked() {
                start(app, &ctx, &lang);
            }
        }
    }
    let rest = Rect::from_min_max(pos2(rect.min.x, head.max.y + if available { 8.0 } else { 22.0 }), rect.max);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rest).id_salt("simple-captions-text"));
    child.set_clip_rect(rest.intersect(ui.clip_rect()));
    crate::panels::text::show(app, &mut child, rest);
}
