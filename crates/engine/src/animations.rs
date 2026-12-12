//! Ready-made animations (`effects.animate`): an entrance at the start of a clip, an exit at its
//! end, or a movement that repeats across it, written as ordinary keyframes on the clip's
//! position, scale, rotation and opacity (a text clip's text layer's own ones). Applying one first
//! removes the keyframes those parameters have in the time it covers, so choosing another one, or
//! none, replaces it; keyframes elsewhere stay. One undo step.

use filmcraft_geom::Vec2;
use filmcraft_project::{EffectInstance, ParamValue, TrackItem};
use filmcraft_time::{TICKS_PER_SECOND, Tick};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, NamedKeys, bad, clip_p, f64_p, has_seq, str_p};
use crate::{EngineError, Result, Session};

/// When an animation plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// From the clip's start, for its length.
    In,
    /// Up to the clip's end, for its length.
    Out,
    /// Over and over, each time for its length, across the whole clip.
    Loop,
}

impl Kind {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "in" => Some(Self::In),
            "out" => Some(Self::Out),
            "loop" => Some(Self::Loop),
            _ => None,
        }
    }
}

/// The ready-made animations: (id, English name, kind). The same id may be an entrance and an
/// exit (an exit plays the entrance backwards).
pub const PRESETS: &[(&str, &str, Kind)] = &[
    ("fade", "Fade", Kind::In),
    ("zoomIn", "Grow", Kind::In),
    ("zoomOut", "Shrink", Kind::In),
    ("slideLeft", "From the left", Kind::In),
    ("slideRight", "From the right", Kind::In),
    ("slideUp", "From below", Kind::In),
    ("slideDown", "From above", Kind::In),
    ("spin", "Spin", Kind::In),
    ("pop", "Pop", Kind::In),
    ("dropIn", "Drop in", Kind::In),
    ("riseUp", "Rise", Kind::In),
    ("zoomPunch", "Punch in", Kind::In),
    ("bounceIn", "Bounce", Kind::In),
    ("swingIn", "Swing in", Kind::In),
    ("bounceLeft", "Bounce from the left", Kind::In),
    ("bounceRight", "Bounce from the right", Kind::In),
    ("rollIn", "Roll in", Kind::In),
    ("tiltIn", "Tilt", Kind::In),
    ("flickerIn", "Flicker on", Kind::In),
    ("fade", "Fade", Kind::Out),
    ("zoomIn", "Grow", Kind::Out),
    ("zoomOut", "Shrink", Kind::Out),
    ("slideLeft", "To the left", Kind::Out),
    ("slideRight", "To the right", Kind::Out),
    ("slideUp", "Down", Kind::Out),
    ("slideDown", "Up", Kind::Out),
    ("spin", "Spin", Kind::Out),
    ("pop", "Pop", Kind::Out),
    ("dropIn", "Fall away", Kind::Out),
    ("riseUp", "Sink", Kind::Out),
    ("zoomPunch", "Punch out", Kind::Out),
    ("bounceIn", "Bounce", Kind::Out),
    ("swingIn", "Swing out", Kind::Out),
    ("bounceLeft", "Bounce to the left", Kind::Out),
    ("bounceRight", "Bounce to the right", Kind::Out),
    ("rollIn", "Roll out", Kind::Out),
    ("tiltIn", "Tilt", Kind::Out),
    ("flickerIn", "Flicker off", Kind::Out),
    ("pulse", "Pulse", Kind::Loop),
    ("swing", "Swing", Kind::Loop),
    ("float", "Drift", Kind::Loop),
    ("blink", "Blink", Kind::Loop),
    ("beatZoom", "Beat zoom", Kind::Loop),
    ("heartbeat", "Heartbeat", Kind::Loop),
    ("shake", "Shake", Kind::Loop),
    ("hop", "Hop", Kind::Loop),
    ("wiggle", "Wiggle", Kind::Loop),
    ("jelly", "Jelly", Kind::Loop),
    ("orbit", "Orbit", Kind::Loop),
    ("turn", "Turn", Kind::Loop),
    ("strobe", "Strobe", Kind::Loop),
];

/// The four animated parameters' base values, where the animation comes to rest.
#[derive(Clone, Copy)]
struct Base {
    position: Vec2,
    scale: f64,
    rotation: f64,
    opacity: f64,
}

/// One parameter's keyframes: (fraction of one play, 0 to 1, value).
type Track = (&'static str, Vec<(f64, ParamValue)>);

/// The keyframes of preset `id` for one play of an entrance (or of one round of a loop).
/// `frame`: the frame's size, for the slides.
fn keys(id: &str, b: Base, frame: (f64, f64)) -> Option<Vec<Track>> {
    let f = ParamValue::Float;
    let p = |v: Vec2| ParamValue::Vec2(v);
    let fade = ("opacity", vec![(0.0, f(0.0)), (1.0, f(b.opacity))]);
    let slide = |dx: f64, dy: f64| vec![("position", vec![(0.0, p(Vec2::new(b.position.x + dx, b.position.y + dy))), (1.0, p(b.position))])];
    Some(match id {
        "fade" => vec![fade],
        "zoomIn" => vec![("scale", vec![(0.0, f(b.scale * 0.6)), (1.0, f(b.scale))]), fade],
        "zoomOut" => vec![("scale", vec![(0.0, f(b.scale * 1.4)), (1.0, f(b.scale))]), fade],
        "slideLeft" => slide(-frame.0, 0.0),
        "slideRight" => slide(frame.0, 0.0),
        "slideUp" => slide(0.0, frame.1),
        "slideDown" => slide(0.0, -frame.1),
        "spin" => vec![("rotation", vec![(0.0, f(b.rotation - 180.0)), (1.0, f(b.rotation))]), ("scale", vec![(0.0, f(0.0)), (1.0, f(b.scale))])],
        "pop" => vec![("scale", vec![(0.0, f(0.0)), (0.7, f(b.scale * 1.12)), (1.0, f(b.scale))])],
        "pulse" => vec![("scale", vec![(0.0, f(b.scale)), (0.5, f(b.scale * 1.08)), (1.0, f(b.scale))])],
        "swing" => vec![("rotation", vec![(0.0, f(b.rotation)), (0.25, f(b.rotation + 6.0)), (0.75, f(b.rotation - 6.0)), (1.0, f(b.rotation))])],
        "float" => vec![("position", vec![(0.0, p(b.position)), (0.5, p(Vec2::new(b.position.x, b.position.y - frame.1 * 0.02))), (1.0, p(b.position))])],
        "blink" => vec![("opacity", vec![(0.0, f(b.opacity)), (0.5, f(b.opacity * 0.3)), (1.0, f(b.opacity))])],
        // ---- entrances (an exit plays them backwards)
        "dropIn" => vec![(
            "position",
            vec![
                (0.0, p(Vec2::new(b.position.x, b.position.y - frame.1 * 0.6))),
                (0.65, p(Vec2::new(b.position.x, b.position.y + frame.1 * 0.03))),
                (0.85, p(Vec2::new(b.position.x, b.position.y - frame.1 * 0.01))),
                (1.0, p(b.position)),
            ],
        )],
        "riseUp" => vec![("position", vec![(0.0, p(Vec2::new(b.position.x, b.position.y + frame.1 * 0.12))), (1.0, p(b.position))]), fade],
        "zoomPunch" => {
            vec![("scale", vec![(0.0, f(b.scale * 1.7)), (0.6, f(b.scale * 0.94)), (1.0, f(b.scale))]), ("opacity", vec![(0.0, f(0.0)), (0.3, f(b.opacity))])]
        }
        "bounceIn" => vec![("scale", vec![(0.0, f(0.0)), (0.45, f(b.scale * 1.2)), (0.7, f(b.scale * 0.9)), (0.88, f(b.scale * 1.05)), (1.0, f(b.scale))])],
        "swingIn" => vec![
            ("rotation", vec![(0.0, f(b.rotation - 25.0)), (0.55, f(b.rotation + 10.0)), (0.8, f(b.rotation - 4.0)), (1.0, f(b.rotation))]),
            ("opacity", vec![(0.0, f(0.0)), (0.35, f(b.opacity))]),
        ],
        "bounceLeft" | "bounceRight" => {
            let s = if id == "bounceLeft" { -1.0 } else { 1.0 };
            vec![(
                "position",
                vec![
                    (0.0, p(Vec2::new(b.position.x + s * frame.0, b.position.y))),
                    (0.7, p(Vec2::new(b.position.x - s * frame.0 * 0.04, b.position.y))),
                    (0.88, p(Vec2::new(b.position.x + s * frame.0 * 0.012, b.position.y))),
                    (1.0, p(b.position)),
                ],
            )]
        }
        "rollIn" => vec![
            ("position", vec![(0.0, p(Vec2::new(b.position.x - frame.0, b.position.y))), (1.0, p(b.position))]),
            ("rotation", vec![(0.0, f(b.rotation - 360.0)), (1.0, f(b.rotation))]),
        ],
        "tiltIn" => vec![
            ("rotation", vec![(0.0, f(b.rotation + 15.0)), (1.0, f(b.rotation))]),
            ("position", vec![(0.0, p(Vec2::new(b.position.x, b.position.y + frame.1 * 0.05))), (1.0, p(b.position))]),
            fade,
        ],
        "flickerIn" => vec![(
            "opacity",
            vec![(0.0, f(0.0)), (0.2, f(b.opacity)), (0.35, f(b.opacity * 0.15)), (0.55, f(b.opacity)), (0.7, f(b.opacity * 0.4)), (1.0, f(b.opacity))],
        )],
        // ---- loops
        "beatZoom" => vec![("scale", vec![(0.0, f(b.scale)), (0.08, f(b.scale * 1.15)), (0.5, f(b.scale)), (1.0, f(b.scale))])],
        "heartbeat" => vec![(
            "scale",
            vec![(0.0, f(b.scale)), (0.15, f(b.scale * 1.12)), (0.3, f(b.scale)), (0.45, f(b.scale * 1.08)), (0.6, f(b.scale)), (1.0, f(b.scale))],
        )],
        "shake" => {
            let d = frame.0 * 0.012;
            let at = |dx: f64, dy: f64| p(Vec2::new(b.position.x + dx, b.position.y + dy));
            vec![(
                "position",
                vec![
                    (0.0, at(0.0, 0.0)),
                    (0.2, at(d, -d * 0.5)),
                    (0.4, at(-d, d * 0.4)),
                    (0.6, at(d * 0.6, d * 0.6)),
                    (0.8, at(-d * 0.7, -d * 0.3)),
                    (1.0, at(0.0, 0.0)),
                ],
            )]
        }
        "hop" => {
            let at = |dy: f64| p(Vec2::new(b.position.x, b.position.y + dy));
            vec![("position", vec![(0.0, at(0.0)), (0.3, at(-frame.1 * 0.04)), (0.55, at(0.0)), (0.7, at(-frame.1 * 0.015)), (0.85, at(0.0)), (1.0, at(0.0))])]
        }
        "wiggle" => vec![(
            "rotation",
            vec![
                (0.0, f(b.rotation)),
                (0.2, f(b.rotation + 3.0)),
                (0.4, f(b.rotation - 3.0)),
                (0.6, f(b.rotation + 2.0)),
                (0.8, f(b.rotation - 2.0)),
                (1.0, f(b.rotation)),
            ],
        )],
        "jelly" => vec![("scale", vec![(0.0, f(b.scale)), (0.25, f(b.scale * 1.1)), (0.5, f(b.scale * 0.95)), (0.75, f(b.scale * 1.03)), (1.0, f(b.scale))])],
        "orbit" => {
            let r = frame.1 * 0.02;
            let pts = (0..=8)
                .map(|k| {
                    let a = std::f64::consts::TAU * f64::from(k) / 8.0;
                    (f64::from(k) / 8.0, p(Vec2::new(b.position.x + r * a.cos() - r, b.position.y + r * a.sin())))
                })
                .collect();
            vec![("position", pts)]
        }
        "turn" => vec![("rotation", vec![(0.0, f(b.rotation)), (1.0, f(b.rotation + 360.0))])],
        "strobe" => vec![(
            "opacity",
            vec![
                (0.0, f(b.opacity)),
                (0.24, f(b.opacity)),
                (0.25, f(0.0)),
                (0.49, f(0.0)),
                (0.5, f(b.opacity)),
                (0.74, f(b.opacity)),
                (0.75, f(0.0)),
                (0.99, f(0.0)),
                (1.0, f(b.opacity)),
            ],
        )],
        _ => return None,
    })
}

/// Where each animated parameter lives on `it`: a text clip's first text layer holds all four;
/// any other clip has position, scale and rotation on Motion and opacity on Opacity.
fn homes(it: &TrackItem) -> Option<[(usize, &'static str); 4]> {
    if let Some(t) = it.effects.iter().position(|e| e.effect == filmcraft_project::graphic::TEXT_LAYER) {
        return Some([(t, "position"), (t, "scale"), (t, "rotation"), (t, "opacity")]);
    }
    let m = it.effects.iter().position(|e| e.effect == "motion")?;
    let o = it.effects.iter().position(|e| e.effect == "opacity")?;
    Some([(m, "position"), (m, "scale"), (m, "rotation"), (o, "opacity")])
}

fn float_at(e: &EffectInstance, p: &str, t: Tick, default: f64) -> f64 {
    e.param(p).and_then(|x| x.value_at(t).as_f64()).unwrap_or(default)
}

fn animate(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "effects.animate";
    let kind = str_p(p, "kind").and_then(Kind::parse).ok_or_else(|| bad(CMD, "`kind` must be in, out or loop"))?;
    let preset = str_p(p, "preset").ok_or_else(|| bad(CMD, "need `preset` (or \"none\")"))?.to_string();
    if preset != "none" && !PRESETS.iter().any(|x| x.0 == preset && x.2 == kind) {
        return Err(bad(CMD, format!("no {kind:?} animation `{preset}`; see `effects.animations`")));
    }
    let secs = f64_p(p, "seconds").unwrap_or(0.5);
    if !(secs.is_finite() && secs > 0.0) {
        return Err(bad(CMD, "`seconds` must be more than 0"));
    }
    let clip = clip_p(p, "clip").or_else(|| s.state.selection.first().copied()).ok_or_else(|| bad(CMD, "select a clip, or name `clip`"))?;
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let frame = (f64::from(q.settings.width), f64::from(q.settings.height));
    let (_, it) = q.find_item(clip).ok_or(filmcraft_edit::EditError::NoItem(clip))?;
    let homes = homes(it).ok_or_else(|| bad(CMD, "this clip has no picture to animate"))?;
    let len = Tick((secs * TICKS_PER_SECOND as f64).round() as i64).min(it.duration).max(Tick(1));
    // the sequence time each play covers
    let plays: Vec<(Tick, Tick)> = match kind {
        Kind::In => vec![(it.start, it.start + len)],
        Kind::Out => vec![(it.end() - len, it.end())],
        Kind::Loop => {
            let n = (it.duration.0 / len.0.max(1)).clamp(1, 200);
            (0..n).map(|k| (it.start + Tick(len.0 * k), it.start + Tick(len.0 * (k + 1)))).collect()
        }
    };
    let span = (plays.first().map_or(it.start, |x| x.0), plays.last().map_or(it.end(), |x| x.1));
    let media = |t: Tick, it: &TrackItem| it.source_time_at(t.clamp(it.start, (it.end() - Tick(1)).max(it.start)));
    // rest values, read where the animation comes to rest, before anything changes
    let rest_at = media(if kind == Kind::Out { span.0 } else { span.1 }, it);
    let e_pos = &it.effects[homes[0].0];
    let pos = e_pos.param("position").map_or(Vec2::new(f64::NAN, f64::NAN), |x| x.vec2_at(rest_at));
    let base = Base {
        position: Vec2::new(if pos.x.is_nan() { frame.0 / 2.0 } else { pos.x }, if pos.y.is_nan() { frame.1 / 2.0 } else { pos.y }),
        scale: float_at(&it.effects[homes[1].0], "scale", rest_at, 100.0),
        rotation: float_at(&it.effects[homes[2].0], "rotation", rest_at, 0.0),
        opacity: float_at(&it.effects[homes[3].0], "opacity", rest_at, 100.0),
    };
    let tracks = if preset == "none" { Vec::new() } else { keys(&preset, base, frame).ok_or_else(|| bad(CMD, "unknown animation"))? };
    let label = if preset == "none" { "Remove Animation" } else { "Animate" };
    let mut written = 0usize;
    s.edit_sequence(label, |q, _, _| {
        let (_, it) = q.find_item_mut(clip).ok_or(filmcraft_edit::EditError::NoItem(clip))?;
        let probe = it.clone();
        let (m0, m1) = (media(span.0, &probe).min(media(span.1, &probe)), media(span.0, &probe).max(media(span.1, &probe)));
        // the four parameters lose their keyframes in the time the animation covers
        for (idx, name) in homes {
            if let Some(prm) = it.effects.get_mut(idx).and_then(|e| e.params.get_mut(name)) {
                let rest = prm.value_at(rest_at);
                prm.keyframes.retain(|k| k.time < m0 || k.time > m1);
                if prm.keyframes.is_empty() {
                    prm.value = rest;
                }
            }
        }
        for (name, frames) in &tracks {
            let Some(&(idx, _)) = homes.iter().find(|h| h.1 == *name) else { continue };
            let Some(e) = it.effects.get_mut(idx) else { continue };
            if !e.params.contains_key(*name) {
                let d = filmcraft_project::find_effect(&e.effect).and_then(|d| d.param(name)).map(|d| d.default.clone());
                if let Some(d) = d {
                    e.params.insert((*name).to_string(), filmcraft_project::Param::new(d));
                }
            }
            let Some(prm) = e.params.get_mut(*name) else { continue };
            for &(a, b) in &plays {
                for (frac, v) in frames {
                    // an exit plays the entrance backwards
                    let f = if kind == Kind::Out { 1.0 - frac } else { *frac };
                    let t = a + Tick(((b - a).0 as f64 * f).round() as i64);
                    prm.put_keyframe(media(t.min(b - Tick(1)).max(a), &probe), v.clone());
                    written += 1;
                }
            }
        }
        Ok(())
    })?;
    Ok(json!({"clip": clip.0, "keyframes": written}))
}

/// The quietest level a fade starts or ends at, in dB.
const SILENT_DB: f64 = -96.0;

/// How long the fade at the start (`head`) or the end of `it`'s sound is, read from its Volume
/// keyframes: a silent keyframe at that end and the next one inward. Zero when there is none.
pub fn fade_length(it: &TrackItem, head: bool) -> Tick {
    let Some(prm) = it.effect("volume").and_then(|e| e.param("level")) else { return Tick::ZERO };
    let (first, last) = (it.source_time_at(it.start), it.source_time_at((it.end() - Tick(1)).max(it.start)));
    let mut keys: Vec<(Tick, f64)> = prm.keyframes.iter().filter_map(|k| k.value.as_f64().map(|v| (k.time, v))).collect();
    keys.sort_by_key(|k| k.0);
    if !head {
        keys.reverse();
    }
    let edge = if head { first } else { last };
    match (keys.first(), keys.get(1)) {
        (Some(a), Some(b)) if a.1 <= SILENT_DB + 0.5 && (a.0 - edge).0.abs() <= TICKS_PER_SECOND / 50 => {
            Tick(((b.0 - a.0).0.abs() as f64 / it.speed.abs().max(1e-6)).round() as i64)
        }
        _ => Tick::ZERO,
    }
}

fn audio_fade(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "audio.fade";
    let clip = clip_p(p, "clip").or_else(|| s.state.selection.first().copied()).ok_or_else(|| bad(CMD, "select a clip, or name `clip`"))?;
    let want = |k: &str| -> Result<Option<Tick>> {
        match f64_p(p, k) {
            None => Ok(None),
            Some(v) if v.is_finite() && v >= 0.0 => Ok(Some(Tick((v * TICKS_PER_SECOND as f64).round() as i64))),
            Some(_) => Err(bad(CMD, format!("`{k}` must be 0 or more seconds"))),
        }
    };
    let (fin, fout) = (want("in")?, want("out")?);
    if fin.is_none() && fout.is_none() {
        return Err(bad(CMD, "give `in`, `out` or both (seconds; 0 removes that fade)"));
    }
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let (_, it) = q.find_item(clip).ok_or(filmcraft_edit::EditError::NoItem(clip))?;
    if !q.audio_tracks.iter().any(|t| t.item(clip).is_some()) {
        return Err(bad(CMD, "a fade is for a sound clip"));
    }
    let probe = it.clone();
    let olds = (fade_length(&probe, true), fade_length(&probe, false));
    let has_volume = probe.effect("volume").is_some();
    s.edit_group("Fade", |s| {
        if !has_volume {
            s.execute("effects.apply", json!({"clips": [clip.0], "effect": "volume"}))?;
        }
        fade_edit(s, clip, &probe, (fin, fout), olds)
    })?;
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let it = q.find_item(clip).map(|(_, it)| it.clone()).ok_or(filmcraft_edit::EditError::NoItem(clip))?;
    Ok(json!({"clip": clip.0, "in": fade_length(&it, true).seconds(), "out": fade_length(&it, false).seconds()}))
}

/// The keyframe edit of [`audio_fade`]: `want` the new fades (None: leave that side), `olds` the
/// fades there now.
fn fade_edit(
    s: &mut Session,
    clip: filmcraft_project::ClipId,
    probe: &TrackItem,
    (fin, fout): (Option<Tick>, Option<Tick>),
    olds: (Tick, Tick),
) -> Result<Value> {
    let media = |t: Tick| probe.source_time_at(t.clamp(probe.start, (probe.end() - Tick(1)).max(probe.start)));
    s.edit_sequence("Fade", |q, _, _| {
        let (_, it) = q.find_item_mut(clip).ok_or(filmcraft_edit::EditError::NoItem(clip))?;
        let Some(e) = it.effects.iter_mut().find(|e| e.effect == "volume") else { return Ok(()) };
        if !e.params.contains_key("level") {
            e.params.insert("level".into(), filmcraft_project::Param::new(ParamValue::Float(0.0)));
        }
        let Some(prm) = e.params.get_mut("level") else { return Ok(()) };
        for (head, new, old) in [(true, fin, olds.0), (false, fout, olds.1)] {
            let Some(new) = new else { continue };
            let new = new.min(probe.duration);
            let (edge, inner_old, inner_new) = if head {
                (probe.start, probe.start + old, probe.start + new)
            } else {
                (probe.end() - Tick(1), probe.end() - Tick(1) - old, probe.end() - Tick(1) - new)
            };
            // the old fade goes: its silent keyframe and the one it rose to
            let (m_edge, m_old) = (media(edge), media(inner_old));
            let (lo, hi) = (m_edge.min(m_old), m_edge.max(m_old));
            // the level the sound has inside the fades, read at the inner end of the longer one
            let inner = if head { inner_new.max(inner_old) } else { inner_new.min(inner_old) };
            let level = prm.value_at(media(inner));
            if old > Tick::ZERO {
                prm.keyframes.retain(|k| k.time < lo || k.time > hi);
            }
            if new > Tick::ZERO {
                let rest = if old > Tick::ZERO { prm.value_at(media(inner_new)) } else { level };
                prm.put_keyframe(media(edge), ParamValue::Float(SILENT_DB));
                prm.put_keyframe(media(inner_new), rest);
            } else if prm.keyframes.is_empty() {
                prm.value = level;
            }
        }
        Ok(())
    })?;
    Ok(Value::Null)
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "audio.fade",
            label: "Fade",
            menu: &[],
            shortcut: None,
            params: r#"{"clip":id? (default: the first selected),"in":seconds?,"out":seconds? (0 removes that fade)} (Volume keyframes: silent at the clip's start or end, its level after `in` / before `out`; replaces the fade already there)"#,
            enabled: has_seq,
            run: audio_fade,
            journal: true,
            named: NamedKeys::NONE,
        },
        CommandSpec {
            id: "effects.animate",
            label: "Animate",
            menu: &[],
            shortcut: None,
            params: r#"{"clip":id? (default: the first selected),"kind":"in|out|loop","preset":str|"none" (see effects.animations),"seconds":f64=0.5 (one play; a loop repeats across the clip)} (keyframes on position, scale, rotation and opacity; replaces the keyframes those have in that time)"#,
            enabled: has_seq,
            run: animate,
            journal: true,
            named: NamedKeys::NONE,
        },
        CommandSpec {
            id: "effects.animations",
            label: "Ready-made Animations",
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: crate::commands::always,
            run: |_, _| {
                let kind = |k: Kind| match k {
                    Kind::In => "in",
                    Kind::Out => "out",
                    Kind::Loop => "loop",
                };
                Ok(json!({"animations": PRESETS.iter().map(|(id, name, k)| json!({"id": id, "name": name, "kind": kind(*k)})).collect::<Vec<_>>()}))
            },
            journal: false,
            named: NamedKeys::NONE,
        },
    ]
}
