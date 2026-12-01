//! Hover previews of the Effects panel's video effects and transitions in the Simple workspace: a
//! small picture of what the effect does, or the transition playing in a loop, beside the row
//! under the pointer. They are drawn from the procedural preview picture
//! (`filmcraft_render::lumetri_presets::preview_image`), with each effect at the starting values
//! the Simple workspace applies it with (`crate::simple_fx`); an effect that still changes nothing
//! says so. The same pictures are the tiles of the Simple workspace's effect and transition grids.
//!
//! Each picture is computed once and kept as a texture; a transition computes one more of its
//! frames per repaint while it is shown, so a slow computer never stalls on a whole loop at once.
//! Automation id: `effects.preview` (the picture).

use egui::{Align2, Rect, Sense, pos2, vec2};
use filmcraft_project::{EffectDef, EffectKind};
use filmcraft_render::Image;

use crate::FilmcraftApp;
use crate::frames::{FrameKey, Rgba, Target};
use crate::theme::Tokens;

/// The preview picture's size.
const W: usize = 224;
const H: usize = 126;
/// A transition's loop: how many frames it is drawn in, and how long each part lasts (seconds):
/// the first picture, the transition, the second picture.
const STEPS: usize = 24;
const HOLD_A: f64 = 0.4;
const RUN: f64 = 1.2;
const HOLD_B: f64 = 0.6;

/// Whether `def` has a preview.
pub fn has_preview(def: &EffectDef) -> bool {
    matches!(def.kind, EffectKind::Video | EffectKind::VideoTransition)
}

/// Show the preview of `def` beside `resp`, the row under the pointer, in the Simple workspace.
pub fn on_hover(app: &mut FilmcraftApp, resp: &egui::Response, def: &EffectDef) {
    if !crate::simple_bar::active(app) || !has_preview(def) || !resp.hovered() || resp.dragged() {
        return;
    }
    let ctx = resp.ctx.clone();
    let t = app.tokens;
    let (tex, note) = match def.kind {
        EffectKind::VideoTransition => (transition_frame(app, &ctx, def), None),
        _ => effect_picture(app, &ctx, def),
    };
    let size = vec2(W as f32, H as f32);
    let text_h = if note.is_some() { 38.0 } else { 22.0 };
    let pad = 6.0;
    let outer = size + vec2(pad * 2.0, pad * 2.0 + text_h);
    // to the right of the row, or to its left when there is no room
    let screen = ctx.content_rect();
    let mut at = pos2(resp.rect.max.x + 8.0, resp.rect.center().y - outer.y / 2.0);
    if at.x + outer.x > screen.max.x {
        at.x = resp.rect.min.x - outer.x - 8.0;
    }
    at.y = at.y.clamp(screen.min.y, (screen.max.y - outer.y).max(screen.min.y));
    egui::Area::new(egui::Id::unique("effects-preview")).order(egui::Order::Tooltip).fixed_pos(at).interactable(false).show(&ctx, |ui| {
        let (frame, _) = ui.allocate_exact_size(outer, Sense::hover());
        ui.painter().rect_filled(frame, 6.0, t.panel_bg);
        ui.painter().rect_stroke(frame, 6.0, egui::Stroke::new(1.0, t.field_border), egui::StrokeKind::Inside);
        let pic = Rect::from_min_size(frame.min + vec2(pad, pad), size);
        ui.painter().image(tex, pic, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
        app.auto.add("effects.preview", pic, def.name);
        let mut y = pic.max.y + 12.0;
        ui.painter().text(pos2(pic.min.x, y), Align2::LEFT_CENTER, crate::i18n::t(def.name), Tokens::ui(12.0), t.text);
        if let Some(note) = note {
            y += 16.0;
            ui.painter().text(pos2(pic.min.x, y), Align2::LEFT_CENTER, note, Tokens::ui(11.0), t.text_dim);
        }
    });
    if def.kind == EffectKind::VideoTransition {
        ctx.request_repaint();
    }
}

/// The two pictures a transition goes between: the preview picture, and the same picture mirrored
/// and tinted, so every kind of transition shows a change.
fn pictures() -> (Image, Image) {
    let a = filmcraft_render::lumetri_presets::preview_image(W, H);
    let mut b = Image::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let (from, to) = ((y * W + (W - 1 - x)) * 4, (y * W + x) * 4);
            let px = |k: usize| a.px.get(from + k).copied().unwrap_or(0.0);
            if let Some(out) = b.px.get_mut(to..to + 4) {
                out.copy_from_slice(&[px(2) * 0.9, px(0) * 0.6, px(1) * 1.1, px(3)]);
            }
        }
    }
    (a, b)
}

fn upload(app: &mut FilmcraftApp, ctx: &egui::Context, name: &str, img: &Image) -> egui::TextureId {
    let rgba = Rgba { w: img.w, h: img.h, px: img.over_black_rgba8() };
    // (a key no rendered frame uses: these textures are drawn here only)
    let key = FrameKey { target: Target::Item(filmcraft_project::ItemId(u64::MAX - 1)), frame: 0, size: W as u32, revision: 0, draft: false, nearest: false };
    app.texture_for(ctx, name, key, &rgba)
}

/// The effect applied to the preview picture, and a note when its default values leave the picture
/// as it was.
fn effect_picture(app: &mut FilmcraftApp, ctx: &egui::Context, def: &EffectDef) -> (egui::TextureId, Option<String>) {
    let name = format!("effect-preview-{}", def.id);
    let note_id = egui::Id::unique("effect-preview-unchanged").with(def.id);
    let note = || tl!("No visible change until you set its values").to_string();
    if let Some((id, _)) = app.texture_existing(&name) {
        let unchanged = ctx.data(|d| d.get_temp::<bool>(note_id)).unwrap_or(false);
        return (id, unchanged.then(note));
    }
    let (source, _) = pictures();
    let mut img = source.clone();
    filmcraft_render::effects::apply(&mut img, &crate::simple_fx::instance(def), &crate::simple_fx::preview_ctx(W));
    let unchanged = img.px.len() == source.px.len() && img.px.iter().zip(&source.px).all(|(a, b)| (a - b).abs() < 1e-3);
    ctx.data_mut(|d| d.insert_temp(note_id, unchanged));
    (upload(app, ctx, &name, &img), unchanged.then(note))
}

/// The transition's frame for the moment of its loop now; a frame not yet made is computed
/// when it is first shown, so one loop computes each frame once.
fn transition_frame(app: &mut FilmcraftApp, ctx: &egui::Context, def: &EffectDef) -> egui::TextureId {
    let now = ctx.input(|i| i.time).rem_euclid(HOLD_A + RUN + HOLD_B);
    let p = ((now - HOLD_A) / RUN).clamp(0.0, 1.0);
    transition_step(app, ctx, def, (p * (STEPS - 1) as f64).round() as usize)
}

/// A grid tile's picture of effect `def`.
pub fn effect_tile(app: &mut FilmcraftApp, ctx: &egui::Context, def: &EffectDef) -> egui::TextureId {
    effect_picture(app, ctx, def).0
}

/// A grid tile's picture of transition `def`: halfway through, or playing while `playing`.
pub fn transition_tile(app: &mut FilmcraftApp, ctx: &egui::Context, def: &EffectDef, playing: bool) -> egui::TextureId {
    if playing {
        ctx.request_repaint();
        transition_frame(app, ctx, def)
    } else {
        transition_step(app, ctx, def, STEPS / 2)
    }
}

/// Frame `step` of `STEPS` of transition `def`.
fn transition_step(app: &mut FilmcraftApp, ctx: &egui::Context, def: &EffectDef, step: usize) -> egui::TextureId {
    let name = |k: usize| format!("transition-preview-{}-{k}", def.id);
    if let Some((id, _)) = app.texture_existing(&name(step)) {
        return id;
    }
    let (a, b) = pictures();
    let e = def.instance();
    let img = filmcraft_render::transitions::apply(&e, &a, &b, step as f32 / (STEPS - 1) as f32);
    upload(app, ctx, &name(step), &img)
}
