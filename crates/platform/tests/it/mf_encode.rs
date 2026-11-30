//! H.264 through Media Foundation (Windows). Windows' own software encoder MFT runs the same code
//! as the GPU encoders (all but the event loop of the asynchronous ones), so the stream that code
//! writes is checked on any Windows, GPU or not: one sample per picture, in order, a key frame
//! first, the parameter sets in the sample entry, and pictures our own decoder reads back close to
//! the source. A full export with Hardware encoding Auto then decodes, whichever encoder took it
//! (the GPU's where there is one, the built-in encoder otherwise).
#![cfg(target_os = "windows")]

use std::sync::Arc;

use filmcraft_export::{BitrateMode, EncodedPacket, EncoderFrame, ExportSettings, Format, HardwareEncoding, Progress, VideoEncoder, export, rgba_to_yuv420_8};
use filmcraft_frame::PixelData;
use filmcraft_isobmff::SampleEntry;
use filmcraft_media::generators::GeneratorSource;
use filmcraft_media::{DemoScene, FrameRequest, Generator, MediaSource};
use filmcraft_platform::avc_out::config_for;
use filmcraft_platform::media_foundation::{MfH264, Which};
use filmcraft_project::{ItemKind, Label, MediaClip, MediaRef, Project, SequenceSettings, TrackKind};
use filmcraft_render::SourceMap;
use filmcraft_time::{FrameRate, Tick, TimeRange};

const W: u32 = 640;
const H: u32 = 360;

fn settings(path: String) -> ExportSettings {
    ExportSettings {
        format: Format::H264,
        path,
        include_audio: false,
        bitrate_kbps: 4000,
        bitrate_mode: BitrateMode::Vbr1Pass,
        hardware_encoding: HardwareEncoding::Auto,
        keyframe_distance: Some(30),
        ..Default::default()
    }
}

/// A moving test picture: gradients plus a bar travelling across.
fn picture(i: u64) -> Vec<u8> {
    let (w, h) = (W as usize, H as usize);
    let mut px = vec![255u8; w * h * 4];
    let bar = (i as usize * 7) % (w - 40);
    for y in 0..h {
        for x in 0..w {
            let o = (y * w + x) * 4;
            let on_bar = x >= bar && x < bar + 40 && y > h / 3 && y < 2 * h / 3;
            px[o] = if on_bar { 255 } else { ((x * 255 / w + i as usize * 3) % 256) as u8 };
            px[o + 1] = if on_bar { 255 } else { (y * 255 / h) as u8 };
            px[o + 2] = if on_bar { 255 } else { (((x + y) / 2 + i as usize * 5) % 256) as u8 };
        }
    }
    px
}

fn psnr(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mse = a.iter().zip(b).map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2)).sum::<f64>() / a.len() as f64;
    if mse == 0.0 { 99.0 } else { 10.0 * (255.0f64 * 255.0 / mse).log10() }
}

/// The luma planes our software decoder reads from `packets` (decoding order, no reordering).
fn decode_luma(entry: &SampleEntry, packets: &[EncodedPacket]) -> Vec<Vec<u8>> {
    let mut dec = filmcraft_codecs::software_video_decoder(entry).expect("software decoder");
    let mut out = Vec::new();
    let take = |frames: Vec<filmcraft_codecs::DecodedFrame>, out: &mut Vec<(i64, Vec<u8>)>| {
        for f in frames {
            let PixelData::Yuv8 { planes, .. } = &f.frame.data else { panic!("expected 8-bit planes") };
            out.push((f.pts, planes[0].to_vec()));
        }
    };
    for (i, p) in packets.iter().enumerate() {
        take(dec.decode(&p.data, i as i64).expect("decode"), &mut out);
    }
    take(dec.flush(), &mut out);
    out.sort_by_key(|(pts, _)| *pts);
    out.into_iter().map(|(_, y)| y).collect()
}

#[test]
fn the_media_foundation_stream_decodes_to_every_picture() {
    let _one = crate::common::NVENC_SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let cfg = config_for(Format::H264, W, H, FrameRate::FPS_30, &settings(String::new())).unwrap();
    let mut enc = match MfH264::open(&cfg, Which::Software) {
        Ok(e) => e,
        Err(e) if e.contains("not installed") => {
            eprintln!("SKIPPED: this Windows has no Media Foundation ({e})");
            return;
        }
        Err(e) => panic!("Windows' H.264 encoder MFT did not pass the trial: {e}"),
    };
    eprintln!("encoder: {}", enc.name());
    let frames = 45u64;
    let mut packets = Vec::new();
    for i in 0..frames {
        let rgba = picture(i);
        packets.extend(enc.encode(&EncoderFrame { width: W, height: H, rgba: &rgba, hdr: None, index: i }).expect("encode"));
    }
    packets.extend(enc.flush().expect("flush"));
    assert_eq!(packets.len() as u64, frames, "one sample per picture");
    assert!(packets[0].key, "the stream starts with a key frame");
    assert!(packets.iter().all(|p| p.composition_offset == 0 && p.duration > 0), "no reordering");
    let entry = enc.final_sample_entry().expect("the stream's own sample entry");
    let decoded = decode_luma(&entry, &packets);
    assert_eq!(decoded.len() as u64, frames, "every picture decodes");
    let (mut y, mut u, mut v) = (Vec::new(), Vec::new(), Vec::new());
    for (i, got) in decoded.iter().enumerate() {
        rgba_to_yuv420_8(&picture(i as u64), W as usize, H as usize, &mut y, &mut u, &mut v);
        let q = psnr(&y, got);
        assert!(q > 30.0, "picture {i} is {q:.1} dB from the source (wrong order, colour or size)");
    }
}

fn project(w: u32, h: u32, frames: i64) -> (Arc<Project>, filmcraft_project::ItemId, SourceMap) {
    let rate = FrameRate::FPS_24;
    let mut p = Project::new("x");
    let g = GeneratorSource::new(Generator::Demo(DemoScene::OceanSunset), w, h, rate, rate.tick_of(frames));
    let info = g.info().clone();
    let clip = p.add_item(
        &info.name.clone(),
        Label::Iris,
        ItemKind::Media(Box::new(MediaClip {
            media: MediaRef::Generator(g.generator.clone()),
            info,
            interpret: Default::default(),
            mark_in: None,
            mark_out: None,
            markers: vec![],
            offline: false,
            proxy: None,
            identity: None,
        })),
        None,
    );
    let seq = p.new_sequence("s", SequenceSettings { width: w, height: h, frame_rate: rate, ..Default::default() }, 1, 1, None);
    let v = p.make_track_item(clip, TrackKind::Video, Tick::ZERO, TimeRange::new(Tick::ZERO, rate.tick_of(frames)), rate).unwrap();
    p.sequence_mut(seq).unwrap().video_tracks[0].items.push(v);
    let mut m = SourceMap::default();
    m.0.insert(clip, Arc::new(g));
    (Arc::new(p), seq, m)
}

fn decode(path: &str) -> Vec<Arc<filmcraft_frame::VideoFrame>> {
    let bytes: Arc<[u8]> = std::fs::read(path).unwrap().into();
    let src = filmcraft_codecs::open_bytes(path, bytes).unwrap();
    let rate = src.info().frame_rate();
    let n = rate.frame_at(src.info().duration);
    (0..n).map(|i| src.video_frame(FrameRequest::full(rate.tick_of(i))).unwrap()).collect()
}

/// An export with Hardware encoding Auto plays back, whichever encoder took it: on a computer
/// whose GPU has an H.264 encoder that is Media Foundation (or NVENC), and the MP4 carries the
/// parameter sets of the stream the GPU wrote.
#[test]
fn an_export_with_hardware_encoding_auto_decodes() {
    let _one = crate::common::NVENC_SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    filmcraft_platform::register();
    let (p, seq, m) = project(1280, 720, 48);
    let dir = tempfile::Builder::new().prefix("fc-mf-").tempdir().unwrap();
    let path = dir.path().join("auto.mp4").to_string_lossy().to_string();
    let report = export(&p, seq, &settings(path.clone()), &m, &Progress::default()).unwrap();
    eprintln!("encoder: {:?}", report.encoder);
    assert_eq!(report.frames, 48);
    assert_eq!(decode(&path).len(), 48, "every picture of the file decodes");
}
