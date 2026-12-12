//! Effects in the Simple workspace: each one applied with starting values that show at once (a
//! blur that blurs, a shadow that shows), and only the effects a beginner can see working listed.
//!
//! The values are ours, picked for a clear but moderate change; the rest of the parameters keep
//! their defaults. Applying goes through `effects.apply` with `values`, so the change is one undo
//! step and the same command any automation uses.

use filmcraft_project::{EffectDef, EffectInstance, EffectKind};
use serde_json::{Value, json};

use crate::FilmcraftApp;

/// Starting values (parameter id, value) for effects whose defaults change nothing.
fn showcase(id: &str) -> &'static [(&'static str, f64)] {
    match id {
        "brightness_contrast" => &[("brightness", 20.0), ("contrast", 35.0)],
        "gaussian_blur" => &[("blurriness", 30.0)],
        "directional_blur" => &[("direction", 90.0), ("length", 15.0)],
        "sharpen" => &[("amount", 60.0)],
        "unsharp_mask" => &[("amount", 200.0), ("radius", 4.0)],
        "gamma_correction" => &[("gamma", 6.0)],
        "levels" => &[("in_black", 30.0), ("in_white", 215.0)],
        "proc_amp" => &[("contrast", 120.0), ("saturation", 170.0)],
        "noise" => &[("amount", 25.0)],
        "crop" => &[("left", 8.0), ("top", 8.0), ("right", 8.0), ("bottom", 8.0)],
        "transform" => &[("scale_height", 115.0), ("scale_width", 115.0), ("rotation", 8.0)],
        "lens_distortion" => &[("curvature", -45.0)],
        "basic_3d" => &[("swivel", 25.0), ("tilt", 10.0)],
        "channel_blur" => &[("red", 25.0), ("blue", 12.0)],
        "asc_cdl" => &[("r_slope", 1.3), ("b_slope", 0.8)],
        "spherize" => &[("radius", 450.0)],
        "channel_mix" => &[("rr", 60.0), ("rb", 40.0)],
        "color_replace" => &[("similarity", 30.0)],
        "rotate_3d" => &[("rot_y", 30.0)],
        "lumetri" => &[("temperature", 35.0), ("contrast", 20.0)],
        "median" => &[("radius", 6.0)],
        "edge_feather" => &[("amount", 40.0)],
        _ => &[],
    }
}

/// Sub-folders the Simple workspace leaves out: replaced effects and those for 360° video. Keying,
/// Utility and Time stay: green screen, echoes and frame holds are what a music video is made of.
const HIDDEN_FOLDERS: [&str; 2] = ["Obsolete", "Immersive Video"];

/// `def` with its starting values.
pub fn instance(def: &EffectDef) -> EffectInstance {
    let mut e = def.instance();
    for (pid, v) in showcase(def.id) {
        if let Some(p) = e.params.get_mut(*pid) {
            *p = filmcraft_project::Param::new(filmcraft_project::ParamValue::Float(*v));
        }
    }
    e
}

/// The `values` object `effects.apply` takes for `def`, or `None` when it keeps its defaults.
fn values(def: &EffectDef) -> Option<Value> {
    let v = showcase(def.id);
    (!v.is_empty()).then(|| Value::Object(v.iter().map(|(k, x)| ((*k).to_string(), json!(x))).collect()))
}

/// Parameters for `effects.apply` of `effect` on `clips`: in the Simple workspace with the starting
/// values that show at once.
pub fn apply_params(app: &FilmcraftApp, effect: &str, clips: Option<Value>) -> Value {
    let mut p = json!({"effect": effect});
    if let Some(c) = clips {
        p["clips"] = c;
    }
    if crate::simple_bar::active(app)
        && let Some(v) = filmcraft_project::find_effect(effect).and_then(values)
    {
        p["values"] = v;
    }
    p
}

/// Whether the Simple workspace lists `def`: every video effect outside the hidden folders (those
/// whose starting values leave the picture as it was first, sorted last by [`order`]), every video
/// transition, and the audio effects.
pub fn listed(def: &EffectDef) -> bool {
    match def.kind {
        EffectKind::VideoTransition | EffectKind::Audio => true,
        EffectKind::AudioTransition => true,
        EffectKind::Video => def.category.first() == Some(&"Video Effects") && !def.category.get(1).is_some_and(|f| HIDDEN_FOLDERS.contains(f)),
    }
}

/// Where `def` goes in the Simple effects grid: effects that change the preview picture with their
/// starting values first, then those that need their values set.
pub fn order(def: &EffectDef) -> u8 {
    u8::from(def.kind == EffectKind::Video && !visible().contains(&def.id))
}

/// The ids of the video effects that change the preview picture with their starting values,
/// worked out once on a small picture.
fn visible() -> &'static [&'static str] {
    static IDS: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    IDS.get_or_init(|| {
        let src = filmcraft_render::lumetri_presets::preview_image(96, 54);
        filmcraft_project::effect_defs()
            .iter()
            .filter(|d| d.kind == EffectKind::Video && !d.intrinsic)
            .filter(|d| {
                let mut img = src.clone();
                filmcraft_render::effects::apply(&mut img, &instance(d), &preview_ctx(96));
                img.px.len() == src.px.len() && img.px.iter().zip(&src.px).any(|(a, b)| (a - b).abs() > 1e-2)
            })
            .map(|d| d.id)
            .collect()
    })
}

/// The context the previews are drawn in: a picture `w` pixels wide standing for a 1920-wide frame.
pub fn preview_ctx(w: usize) -> filmcraft_render::effects::FxCtx<'static> {
    filmcraft_render::effects::FxCtx {
        t: filmcraft_time::Tick::ZERO,
        px_scale: w as f32 / 1920.0,
        mask_scale: w as f32 / 1920.0,
        seconds: 1.0,
        timecode: "00:00:01:00",
        clip_name: "",
        project: None,
        env: None,
        frame_rate: 24.0,
        working: filmcraft_color::WorkingSpace::Rec709,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every starting value names a parameter of its effect and lies in the parameter's range,
    /// so `effects.apply` never refuses it.
    #[test]
    fn starting_values_fit_their_effects() {
        for d in filmcraft_project::effect_defs() {
            for (pid, v) in showcase(d.id) {
                let p = d.param(pid).unwrap_or_else(|| panic!("{} has no {pid}", d.id));
                if let filmcraft_project::ParamKind::Float { min, max, .. } = p.kind {
                    assert!((min..=max).contains(v), "{}.{pid} = {v} outside {min}..{max}", d.id);
                }
            }
        }
    }

    /// The common effects a beginner reaches for are listed, and the list leaves some out.
    #[test]
    fn the_simple_list_shows_working_effects() {
        let defs = filmcraft_project::effect_defs();
        let listed_ids: Vec<&str> = defs.iter().filter(|d| d.kind == EffectKind::Video && listed(d)).map(|d| d.id).collect();
        for id in ["gaussian_blur", "brightness_contrast", "proc_amp"] {
            assert!(listed_ids.contains(&id), "{id} is listed");
        }
        assert!(listed_ids.len() < defs.iter().filter(|d| d.kind == EffectKind::Video).count());
    }
}
