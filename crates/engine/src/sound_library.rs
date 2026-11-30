//! A small library of music and sound effects that works with no internet: each sound is
//! synthesised by the code below (our own work, no recordings), written once as a WAV file in
//! `<data dir>/sounds/`, imported, and placed on the timeline.
//!
//! Command: `library.addSound` `{"sound": id, "time": ticks?, "track": "new"|id?}` → the sound on
//! an audio track that holds no picture's sound and is free there (else a new one), at `time` (the
//! playhead by default), as one undo step. `library.sounds` lists them.

use std::f32::consts::TAU;
use std::path::PathBuf;

use serde_json::{Value, json};

use filmcraft_project::{ItemKind, MediaRef};
use filmcraft_time::{Tick, TimeRange};

use crate::commands::{CommandSpec, always, bad, has_seq, str_p};
use crate::{EngineError, Result, Session};

const RATE: u32 = 48_000;

/// (id, name, kind, seconds): `kind` is "music" or "effect".
pub const SOUNDS: [(&str, &str, &str, f32); 9] = [
    ("calm", "Calm", "music", 24.0),
    ("happy", "Happy", "music", 24.0),
    ("adventure", "Adventure", "music", 24.0),
    ("pop", "Pop", "effect", 0.25),
    ("click", "Click", "effect", 0.08),
    ("ding", "Ding", "effect", 1.6),
    ("whoosh", "Whoosh", "effect", 0.9),
    ("boing", "Boing", "effect", 0.7),
    ("tada", "Ta-da", "effect", 1.6),
];

/// Stereo samples (interleaved, -1..1) of sound `id`.
pub fn synthesize(id: &str) -> Option<Vec<f32>> {
    let (_, _, _, secs) = SOUNDS.iter().find(|s| s.0 == id)?;
    let n = (secs * RATE as f32) as usize;
    let mono: Vec<f32> = match id {
        "calm" => music(n, 76.0, &CALM, Style::Pads),
        "happy" => music(n, 112.0, &HAPPY, Style::Pluck),
        "adventure" => music(n, 124.0, &ADVENTURE, Style::Drive),
        "pop" => (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let f = 180.0 + 700.0 * (-t * 40.0).exp();
                (TAU * f * t).sin() * (-t * 22.0).exp()
            })
            .collect(),
        "click" => {
            let mut r = Rng(7);
            (0..n).map(|i| r.next() * (-(i as f32) / RATE as f32 * 120.0).exp()).collect()
        }
        "ding" => (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let partials = [(1320.0, 1.0, 3.0), (2640.0, 0.4, 5.0), (3960.0, 0.2, 8.0)];
                partials.iter().map(|(f, a, d)| a * (TAU * f * t).sin() * (-t * d).exp()).sum::<f32>() * 0.5
            })
            .collect(),
        "whoosh" => {
            let mut r = Rng(11);
            let mut lp = 0.0f32;
            (0..n)
                .map(|i| {
                    let x = i as f32 / n as f32;
                    // a low-pass that opens then closes, under a swell
                    let cut = 0.02 + 0.25 * (std::f32::consts::PI * x).sin();
                    lp += cut * (r.next() - lp);
                    lp * (std::f32::consts::PI * x).sin().powi(2) * 2.5
                })
                .collect()
        }
        "boing" => (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let f = 220.0 + 90.0 * (TAU * 9.0 * t).sin() * (-t * 3.0).exp();
                (TAU * f * t + (TAU * f * 0.5 * t).sin()).sin() * (-t * 4.5).exp() * 0.7
            })
            .collect(),
        "tada" => {
            let mut out = vec![0.0f32; n];
            // a short pick-up note, then the chord
            for (start, len, freqs) in [(0.0f32, 0.18f32, &[523.25f32][..]), (0.2, 1.4, &[523.25, 659.25, 783.99, 1046.5][..])] {
                let s0 = (start * RATE as f32) as usize;
                for (k, o) in out.iter_mut().enumerate().skip(s0).take((len * RATE as f32) as usize) {
                    let t = (k - s0) as f32 / RATE as f32;
                    let v: f32 = freqs.iter().map(|f| saw(f * t) * 0.6 + (TAU * f * t).sin()).sum::<f32>() / freqs.len() as f32;
                    *o += v * (1.0 - (-t * 60.0).exp()) * (-t * 2.2).exp() * 0.6;
                }
            }
            out
        }
        _ => return None,
    };
    let peak = mono.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-6);
    let gain = 0.8 / peak;
    Some(mono.iter().flat_map(|v| [v * gain, v * gain]).collect())
}

/// Chords as MIDI notes, one per bar.
const CALM: [[u8; 3]; 4] = [[57, 60, 64], [53, 57, 60], [48, 52, 55], [55, 59, 62]];
const HAPPY: [[u8; 3]; 4] = [[60, 64, 67], [55, 59, 62], [57, 60, 64], [53, 57, 60]];
const ADVENTURE: [[u8; 3]; 4] = [[50, 53, 57], [46, 50, 53], [48, 52, 55], [45, 49, 52]];

#[derive(Clone, Copy)]
enum Style {
    /// Slow soft chords.
    Pads,
    /// Plucked arpeggios over a kick and hats.
    Pluck,
    /// A driving bass, chords and a full beat.
    Drive,
}

fn hz(note: u8) -> f32 {
    440.0 * 2f32.powf((f32::from(note) - 69.0) / 12.0)
}

fn saw(phase: f32) -> f32 {
    2.0 * (phase - phase.floor()) - 1.0
}

fn tri(phase: f32) -> f32 {
    4.0 * (phase - (phase + 0.5).floor()).abs() - 1.0
}

/// A tiny deterministic noise source.
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// A loop of `n` samples at `bpm`, four beats a bar, one chord a bar, in `style`. The length is a
/// whole number of bars where it can be, so it loops cleanly.
fn music(n: usize, bpm: f32, chords: &[[u8; 3]; 4], style: Style) -> Vec<f32> {
    let beat = 60.0 / bpm;
    let bar = beat * 4.0;
    let mut out = vec![0.0f32; n];
    let mut noise = Rng(3);
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE as f32;
        let chord = &chords[((t / bar) as usize) % chords.len()];
        let in_bar = t % bar;
        let in_beat = t % beat;
        let mut v = 0.0;
        match style {
            Style::Pads => {
                // soft triangle chords that swell into each bar
                let env = (in_bar / 0.8).min(1.0) * (1.0 - (in_bar / bar).powi(4) * 0.3);
                v += chord.iter().map(|m| tri(hz(*m) * t) + 0.5 * tri(hz(*m) * 1.003 * t)).sum::<f32>() * 0.18 * env;
                // a slow bass note
                v += (TAU * hz(chord[0] - 12) * t).sin() * 0.3 * env;
            }
            Style::Pluck => {
                // eighth-note arpeggio up the chord
                let step = beat / 2.0;
                let k = (in_bar / step) as usize;
                let note = chord[k % 3] + if k % 6 >= 3 { 12 } else { 0 };
                let tn = in_bar % step;
                v += saw(hz(note) * t) * (-tn * 9.0).exp() * 0.35;
                v += (TAU * hz(chord[0] - 12) * t).sin() * 0.35 * (-in_beat * 2.0).exp();
                v += kick(in_beat) * 0.9;
                let hat_t = in_beat % (beat / 2.0);
                v += noise.next() * (-hat_t * 70.0).exp() * 0.12;
            }
            Style::Drive => {
                let eighth = beat / 2.0;
                let te = in_bar % eighth;
                v += saw(hz(chord[0] - 12) * t) * (-te * 6.0).exp() * 0.4;
                v += chord.iter().map(|m| tri(hz(*m) * t)).sum::<f32>() * 0.12;
                v += kick(in_beat) * 0.9;
                // a snare on beats 2 and 4
                let beat_no = (in_bar / beat) as usize;
                if beat_no % 2 == 1 {
                    v += noise.next() * (-in_beat * 25.0).exp() * 0.35;
                }
                v += noise.next() * (-te * 90.0).exp() * 0.1;
            }
        }
        *o = v;
    }
    // fade the last 20 ms so the loop point never clicks
    let fade = (RATE as usize / 50).min(n);
    for k in 0..fade {
        out[n - 1 - k] *= k as f32 / fade as f32;
    }
    out
}

/// A kick drum `t` seconds after it was struck.
fn kick(t: f32) -> f32 {
    let f = 50.0 + 90.0 * (-t * 30.0).exp();
    (TAU * f * t).sin() * (-t * 9.0).exp()
}

fn sounds_dir() -> Option<PathBuf> {
    crate::autosave::default_data_dir().map(|d| d.join("sounds"))
}

/// The WAV file of sound `id` in `dir`, written the first time it is asked for.
fn sound_file(dir: &std::path::Path, id: &str, name: &str) -> Result<PathBuf> {
    let path = dir.join(format!("FilmCraft - {name}.wav"));
    if path.is_file() {
        return Ok(path);
    }
    let samples = synthesize(id).ok_or_else(|| EngineError::Other(format!("no sound `{id}`")))?;
    let bytes = filmcraft_export::write_wav(&samples, 2, RATE, filmcraft_export::SampleFormat::Int16).map_err(EngineError::Other)?;
    std::fs::create_dir_all(dir).map_err(|e| EngineError::Other(format!("{}: {e}", dir.display())))?;
    // written beside, then moved into place: a half-written file never looks finished
    let part = path.with_extension("wav.part");
    std::fs::write(&part, bytes).map_err(|e| EngineError::Other(format!("{}: {e}", part.display())))?;
    std::fs::rename(&part, &path).map_err(|e| EngineError::Other(format!("{}: {e}", path.display())))?;
    Ok(path)
}

fn add_sound(s: &mut Session, p: &Value) -> Result<Value> {
    let dir = sounds_dir().ok_or_else(|| EngineError::Other("no data folder for the sound library".into()))?;
    add_sound_in(s, p, &dir)
}

/// `library.addSound` with the sound files kept in `dir`.
fn add_sound_in(s: &mut Session, p: &Value, dir: &std::path::Path) -> Result<Value> {
    const CMD: &str = "library.addSound";
    let id = str_p(p, "sound").ok_or_else(|| bad(CMD, "need `sound`"))?;
    let (id, name, _, secs) = *SOUNDS.iter().find(|x| x.0 == id).ok_or_else(|| bad(CMD, format!("no sound `{id}`")))?;
    let path = sound_file(dir, id, name)?;
    let path_s = path.to_string_lossy().to_string();
    let time = p.get("time").and_then(Value::as_i64).map_or_else(|| s.playhead(), Tick);
    let range = TimeRange::new(time, Tick::from_seconds_f64(f64::from(secs)));
    // an audio track that carries no picture's sound and is free for the sound's time
    let track = match p.get("track") {
        Some(t) if !t.is_null() => t.clone(),
        _ => s
            .active_sequence()
            .and_then(|q| {
                let picture_links: std::collections::HashSet<u64> = q.video_tracks.iter().flat_map(|t| t.items.iter()).filter_map(|i| i.link).collect();
                q.audio_tracks
                    .iter()
                    .find(|t| !t.locked && !t.items.iter().any(|i| i.link.is_some_and(|l| picture_links.contains(&l)) || i.range().overlaps(&range)))
                    .map(|t| json!(t.id.0))
            })
            .unwrap_or_else(|| json!("new")),
    };
    s.edit_group("Add Sound", |s| {
        // the sound already in the project is used again
        let existing = s
            .project
            .items
            .values()
            .find(|i| matches!(&i.kind, ItemKind::Media(m) if matches!(&m.media, MediaRef::File { path } if *path == path_s)))
            .map(|i| i.id.0);
        let item = match existing {
            Some(i) => json!(i),
            None => s.execute("file.import", json!({"paths": [path_s]}))?["items"][0].clone(),
        };
        if item.is_null() {
            return Err(EngineError::Other(format!("{name}: the sound could not be imported")));
        }
        let placed = s.execute("timeline.place", json!({"item": item, "audioTrack": track, "time": time.0, "video": false}))?;
        Ok(json!({"item": item, "clips": placed["clips"], "path": path_s}))
    })
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "library.addSound",
            label: "Add Sound",
            menu: &[],
            shortcut: None,
            params: r#"{"sound":"calm|happy|adventure|pop|click|ding|whoosh|boing|tada","time":ticks?,"track":"new"|id?} (made by FilmCraft, no internet needed; on a free audio track that carries no picture's sound)"#,
            enabled: has_seq,
            run: add_sound,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "library.sounds",
            label: "Sound Library",
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: always,
            run: |_, _| {
                Ok(
                    json!({"sounds": SOUNDS.iter().map(|(id, name, kind, secs)| json!({"id": id, "name": name, "kind": kind, "seconds": secs})).collect::<Vec<_>>()}),
                )
            },
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sound is made, has the length it says, never clips, and is not silent; music loops end
    /// at silence so they join without a click.
    #[test]
    fn every_sound_is_made_audible_and_in_range() {
        for (id, _, kind, secs) in SOUNDS {
            let s = synthesize(id).unwrap();
            assert_eq!(s.len(), 2 * (secs * RATE as f32) as usize, "{id}");
            assert!(s.iter().all(|v| v.is_finite() && v.abs() <= 1.0), "{id} stays in range");
            assert!(s.iter().any(|v| v.abs() > 0.3), "{id} is audible");
            if kind == "music" {
                assert!(s[s.len() - 2].abs() < 1e-3, "{id} ends at silence");
            }
        }
        assert!(synthesize("nope").is_none());
    }

    /// A sound goes into the project once and onto an audio track at the time asked, never on the
    /// track of a picture's sound, in one undo step.
    #[test]
    fn a_sound_is_placed_once_on_a_free_audio_track() {
        let dir = std::env::temp_dir().join(format!("filmcraft-sounds-{}", std::process::id()));
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        let undo = s.history.undo.len();
        let t = Tick::from_seconds_f64(2.0);
        let out = add_sound_in(&mut s, &json!({"sound": "ding", "time": t.0}), &dir).unwrap();
        assert_eq!(s.history.undo.len(), undo + 1, "one undo step");
        let q = s.active_sequence().unwrap();
        let clip = filmcraft_project::ClipId(out["clips"][0].as_u64().unwrap());
        let (track, it) = q.find_item(clip).unwrap();
        // placing snaps to the frame grid: at the time asked, give or take a frame
        assert!(it.start >= t && it.start.0 - t.0 < Tick::from_seconds_f64(0.05).0, "at the time asked");
        let tr = q.audio_tracks.iter().find(|a| a.id == track).unwrap();
        let picture_links: Vec<u64> = q.video_tracks.iter().flat_map(|v| v.items.iter()).filter_map(|i| i.link).collect();
        assert!(!tr.items.iter().any(|i| i.link.is_some_and(|l| picture_links.contains(&l))), "not on a picture's sound track");
        let items = s.project.items.len();
        add_sound_in(&mut s, &json!({"sound": "ding", "time": Tick::from_seconds_f64(6.0).0}), &dir).unwrap();
        assert_eq!(s.project.items.len(), items, "imported once");
        assert!(add_sound_in(&mut s, &json!({"sound": "nope"}), &dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
