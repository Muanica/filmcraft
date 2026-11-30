//! H.264 export encoding with the GPU's encoder through Media Foundation (Windows): Intel Quick
//! Sync, AMD and NVIDIA alike, so computers without an NVIDIA card (the ones NVENC serves) also
//! encode in hardware. Registered behind NVENC, which goes first where it exists.
//!
//! Like NVENC it takes an export only when Export ▸ Hardware encoding is Auto and the settings are
//! ones it can write (`crate::avc_out::config_for`); otherwise, and whenever the trial below fails,
//! the factory declines and FilmCraft's own encoder runs, as before.
//!
//! Drivers differ, so before an export uses the encoder a short trial session (on a thread of its
//! own, with a time limit) encodes a few grey pictures and must give back one access unit per picture, in order (no reordering: the MP4
//! samples are written without composition offsets), starting with an IDR picture and its
//! parameter sets. The real session starts after that, with the trial's parameter sets as the
//! sample entry's until its own arrive ([`filmcraft_export::VideoEncoder::final_sample_entry`]
//! writes the stream's own at the end).

use filmcraft_export::{EncodedPacket, EncoderFrame, ExportError, ExportSettings, Format, Result, VideoEncoder};
use filmcraft_isobmff::{AvcConfig, SampleEntry};
use filmcraft_time::FrameRate;

use super::encoder_mft::{Coded, Device, EncoderMft, Which};
use super::mft::{self, MfApi};
use crate::avc_out::{AvcOutConfig, Packetizer, config_for};

/// Pictures the trial session encodes.
const TRIAL_FRAMES: i64 = 6;
/// How long the trial may take: a driver that hangs is declined instead of holding the export.
const TRIAL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The Export encoder factory (see the module documentation).
pub fn encoder_factory(format: Format, w: u32, h: u32, rate: FrameRate, s: &ExportSettings) -> Option<Result<Box<dyn VideoEncoder>>> {
    // only logged: NVENC, asked first on every Windows export, already counts and reports the
    // export's decline, and one export going to the software encoder is one decline
    let declined = |why: &str| {
        log::info!("Media Foundation hardware encoding declined: {why}");
        None
    };
    let cfg = match config_for(format, w, h, rate, s) {
        Ok(c) => c,
        Err(why) => return declined(&why),
    };
    match MfH264::open(&cfg, Which::Hardware) {
        Ok(enc) => {
            log::info!("hardware H.264 encoding with {}", enc.mft.name());
            filmcraft_export::note_hw_encode_session();
            Some(Ok(Box::new(enc)))
        }
        Err(why) => declined(&why),
    }
}

/// The Media Foundation encoder as a `VideoEncoder`: RGBA pictures in, MP4 samples out.
pub struct MfH264 {
    api: &'static MfApi,
    mft: EncoderMft,
    cfg: AvcOutConfig,
    which: Which,
    pack: Packetizer,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
    nv12: Vec<u8>,
}

impl MfH264 {
    /// The encoder for `cfg` from the MFTs of `which`, after a trial session showed it works here
    /// (with no Direct3D device first, then with one: some drivers need it).
    pub fn open(cfg: &AvcOutConfig, which: Which) -> std::result::Result<Self, String> {
        let api = mft::api()?;
        let mut reasons = Vec::new();
        for device in [Device::None, Device::D3d11] {
            match trial_in_time(api, cfg, which, device) {
                Ok(pack) => {
                    let mft = EncoderMft::open(api, cfg, which, device)?;
                    return Ok(MfH264 { api, mft, cfg: cfg.clone(), which, pack, y: Vec::new(), u: Vec::new(), v: Vec::new(), nv12: Vec::new() });
                }
                Err(why) => reasons.push(format!("{device:?}: {why}")),
            }
        }
        Err(reasons.join("; "))
    }

    /// The name of the encoder MFT doing the work.
    pub fn name(&self) -> &str {
        self.mft.name()
    }

    fn packets(&mut self, coded: Vec<Coded>) -> Vec<EncodedPacket> {
        let duration = self.cfg.fps_den;
        coded
            .into_iter()
            .filter_map(|c| self.pack.sample(&c.data))
            .map(|s| EncodedPacket { data: s.data, key: s.key, duration, composition_offset: 0 })
            .collect()
    }

    fn entry(&self) -> SampleEntry {
        let (sps, pps) = self.pack.parameter_sets().map(|(s, p)| (vec![s.to_vec()], vec![p.to_vec()])).unwrap_or_default();
        // `config_for` declines sizes above 4096
        SampleEntry::avc(AvcConfig::new(sps, pps, 4), self.cfg.width as u16, self.cfg.height as u16)
    }
}

/// [`trial`] on a thread of its own, given [`TRIAL_TIMEOUT`]: a driver that never answers is
/// declined (its thread is left waiting) rather than holding the export at 0 %.
fn trial_in_time(api: &'static MfApi, cfg: &AvcOutConfig, which: Which, device: Device) -> std::result::Result<Packetizer, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let c = cfg.clone();
    std::thread::Builder::new()
        .name("filmcraft-mf-encoder-trial".into())
        .spawn(move || {
            let _ = tx.send(trial(api, &c, which, device));
        })
        .map_err(|e| format!("cannot start the trial: {e}"))?;
    rx.recv_timeout(TRIAL_TIMEOUT).unwrap_or_else(|_| Err(format!("the trial encode did not finish in {} s", TRIAL_TIMEOUT.as_secs())))
}

/// Encode a few grey pictures in a session of their own and check the stream (see the module
/// documentation). The parameter sets it wrote seed the real session's packetizer.
fn trial(api: &MfApi, cfg: &AvcOutConfig, which: Which, device: Device) -> std::result::Result<Packetizer, String> {
    let mut mft = EncoderMft::open(api, cfg, which, device)?;
    let grey = vec![128u8; cfg.nv12_len()];
    let step = cfg.frame_hns();
    let mut coded = Vec::new();
    for i in 0..TRIAL_FRAMES {
        coded.extend(mft.encode(api, &grey, i * step, step)?);
    }
    coded.extend(mft.finish(api)?);
    check_trial(&coded, step).map_err(|why| format!("{}: {why}", mft.name()))
}

/// What [`trial`] requires of the trial session's output.
fn check_trial(coded: &[Coded], step: i64) -> std::result::Result<Packetizer, String> {
    if coded.len() as i64 != TRIAL_FRAMES {
        return Err(format!("{} access units for {TRIAL_FRAMES} pictures", coded.len()));
    }
    if coded.iter().enumerate().any(|(i, c)| c.time != i as i64 * step) {
        return Err("the pictures came back out of order (B-frames)".into());
    }
    let mut pack = Packetizer::default();
    let first = pack.sample(&coded[0].data).ok_or("the first access unit holds no picture")?;
    if !first.key {
        return Err("the stream does not start with an IDR picture".into());
    }
    if pack.parameter_sets().is_none() {
        return Err("the stream has no SPS / PPS".into());
    }
    Ok(pack)
}

impl VideoEncoder for MfH264 {
    fn sample_entry(&self) -> SampleEntry {
        self.entry()
    }

    fn final_sample_entry(&self) -> Option<SampleEntry> {
        Some(self.entry())
    }

    fn timescale(&self) -> u32 {
        self.cfg.fps_num
    }

    fn encode(&mut self, f: &EncoderFrame) -> Result<Vec<EncodedPacket>> {
        if f.hdr.is_some() {
            return Err(ExportError::Unsupported("Media Foundation H.264 does not take HDR pictures".into()));
        }
        if (f.width, f.height) != (self.cfg.width, self.cfg.height) {
            return Err(ExportError::Encode(format!("a {}x{} picture for a {}x{} encoder", f.width, f.height, self.cfg.width, self.cfg.height)));
        }
        let (w, h) = (self.cfg.width as usize, self.cfg.height as usize);
        filmcraft_export::timed(filmcraft_export::Stage::Convert, || {
            filmcraft_export::rgba_to_yuv420_8(f.rgba, w, h, &mut self.y, &mut self.u, &mut self.v);
            crate::avc_out::interleave_nv12(&self.y, &self.u, &self.v, &mut self.nv12);
        });
        let step = self.cfg.frame_hns();
        let time = i64::try_from(f.index).unwrap_or(i64::MAX / 2).saturating_mul(step);
        let coded = self
            .mft
            .encode(self.api, &self.nv12, time, step)
            .map_err(|e| ExportError::Encode(format!("{e} (turn Export > Hardware encoding off to use the software encoder)")))?;
        if self.which == Which::Hardware {
            filmcraft_export::note_hw_encode_frame();
        }
        Ok(self.packets(coded))
    }

    fn flush(&mut self) -> Result<Vec<EncodedPacket>> {
        let coded = self.mft.finish(self.api).map_err(ExportError::Encode)?;
        Ok(self.packets(coded))
    }

    fn hardware(&self) -> Option<&'static str> {
        Some("Media Foundation")
    }
}
