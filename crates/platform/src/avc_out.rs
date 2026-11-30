//! The parts of the Media Foundation H.264 export encoder (`media_foundation::encode`) that do not
//! call Windows, compiled everywhere so their tests run on every system: which exports it takes
//! and with what configuration, and turning the encoder's Annex B access units into MP4 samples
//! (4-byte NAL lengths) and the parameter sets of the `avcC` record.

use filmcraft_export::{BitrateMode, ExportSettings, FieldOrder, Format, H264Pass, H264Profile, HardwareEncoding};
use filmcraft_time::FrameRate;

/// The H.264 profiles the encoder is asked for (`eAVEncH264VProfile`: `profile_idc`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvcProfile {
    Baseline = 66,
    Main = 77,
    High = 100,
}

/// What the Media Foundation encoder is set up with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvcOutConfig {
    pub width: u32,
    pub height: u32,
    /// Frame rate numerator / denominator: the MP4 timescale and each sample's duration.
    pub fps_num: u32,
    pub fps_den: u32,
    pub kbps: u32,
    pub max_kbps: u32,
    pub cbr: bool,
    /// Frames between key frames.
    pub keyint: u32,
    pub profile: AvcProfile,
}

impl AvcOutConfig {
    /// One frame in Media Foundation's 100-nanosecond units (at least 1).
    pub fn frame_hns(&self) -> i64 {
        (10_000_000i64 * i64::from(self.fps_den) / i64::from(self.fps_num.max(1))).max(1)
    }

    /// The bytes of one NV12 picture: the luma plane, then the interleaved chroma plane.
    pub fn nv12_len(&self) -> usize {
        let (w, h) = (self.width as usize, self.height as usize);
        w * h + w * h.div_ceil(2)
    }
}

/// The encoder's configuration for an export, or why it does not take it (the software encoder
/// then does, as with NVENC).
pub fn config_for(format: Format, w: u32, h: u32, rate: FrameRate, s: &ExportSettings) -> Result<AvcOutConfig, String> {
    if format != Format::H264 || s.format.is_mxf() {
        return Err("only MP4 / MOV H.264 exports".into());
    }
    if s.hardware_encoding != HardwareEncoding::Auto {
        return Err("hardware encoding is off".into());
    }
    if s.bitrate_mode == BitrateMode::Vbr2Pass || !matches!(s.h264_pass, H264Pass::Single) {
        return Err("two-pass encoding".into());
    }
    if s.bitrate_mode == BitrateMode::Crf {
        return Err("CRF (constant quality)".into());
    }
    if s.h264_intra_only {
        return Err("all-intra H.264".into());
    }
    if s.signal.is_hdr() {
        return Err("HDR".into());
    }
    if s.field_order != FieldOrder::Progressive {
        return Err("interlaced output".into());
    }
    if s.pixel_aspect.is_some_and(|(n, d)| n != d) {
        return Err("non-square pixels".into());
    }
    if w == 0 || h == 0 || !w.is_multiple_of(2) || !h.is_multiple_of(2) {
        return Err("the picture size must be even and not zero".into());
    }
    if w > 4096 || h > 4096 {
        return Err(format!("{w}x{h} is larger than the H.264 hardware encoders take"));
    }
    let (Ok(fps_num), Ok(fps_den)) = (u32::try_from(rate.num), u32::try_from(rate.den)) else {
        return Err("frame rate".into());
    };
    if fps_num == 0 || fps_den == 0 {
        return Err("frame rate".into());
    }
    let kbps = s.bitrate_kbps.max(100);
    let fps = f64::from(fps_num) / f64::from(fps_den);
    Ok(AvcOutConfig {
        width: w,
        height: h,
        fps_num,
        fps_den,
        kbps,
        max_kbps: s.max_bitrate_kbps.filter(|m| *m >= kbps).unwrap_or_else(|| kbps.saturating_add(kbps / 2)),
        cbr: s.bitrate_mode == BitrateMode::Cbr,
        keyint: s.keyframe_distance.filter(|k| *k > 0).unwrap_or_else(|| (fps * 2.0).round().max(1.0) as u32),
        profile: match s.h264_profile {
            H264Profile::Baseline => AvcProfile::Baseline,
            H264Profile::Main => AvcProfile::Main,
            H264Profile::High => AvcProfile::High,
            H264Profile::High10 => return Err("High 10".into()),
        },
    })
}

/// NV12 (the luma plane, then one plane of interleaved U, V pairs) from planar 4:2:0 `y`, `u`,
/// `v`, into `out`. The chroma planes are half the luma's width and height, rounded up.
pub fn interleave_nv12(y: &[u8], u: &[u8], v: &[u8], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(y.len() + u.len() + v.len());
    out.extend_from_slice(y);
    for (a, b) in u.iter().zip(v) {
        out.push(*a);
        out.push(*b);
    }
}

/// The NAL units of an Annex B byte stream, without their start codes. Bytes before the first
/// start code are not a NAL unit; the zero bytes before a start code (`trailing_zero_8bits`, the
/// fourth byte of a 4-byte start code) are not part of the unit before it.
pub fn nal_units(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::with_capacity(starts.len());
    for (k, &s) in starts.iter().enumerate() {
        let end = starts.get(k + 1).map_or(data.len(), |&next| next - 3);
        let mut unit = &data[s.min(end)..end];
        while let [rest @ .., 0] = unit {
            unit = rest;
        }
        if !unit.is_empty() {
            out.push(unit);
        }
    }
    out
}

const NAL_IDR: u8 = 5;
const NAL_SPS: u8 = 7;
const NAL_PPS: u8 = 8;
const NAL_AUD: u8 = 9;

/// Turns the encoder's access units into MP4 samples, keeping the stream's parameter sets for the
/// `avcC` record.
#[derive(Default)]
pub struct Packetizer {
    sps: Option<Vec<u8>>,
    pps: Option<Vec<u8>>,
    /// Whether `sps` / `pps` came from this stream (not seeded).
    own_sps: bool,
    own_pps: bool,
}

/// One MP4 sample.
#[derive(Debug, PartialEq, Eq)]
pub struct AvcSample {
    /// NAL units, each after its 4-byte big-endian length.
    pub data: Vec<u8>,
    /// Holds an IDR picture.
    pub key: bool,
}

/// Keep `nal` as the record's parameter set `slot`: the stream's first one replaces a seeded one.
/// `true` when the record has it (so the sample leaves it out): the first one or a repeat of it.
fn record(slot: &mut Option<Vec<u8>>, own: &mut bool, nal: &[u8]) -> bool {
    if !*own {
        *slot = Some(nal.to_vec());
        *own = true;
        return true;
    }
    slot.as_deref() == Some(nal)
}

impl Packetizer {
    /// A packetizer that starts with these parameter sets (from a trial session), so the sample
    /// entry written before the first output already has them; the stream's own replace them.
    pub fn with_parameter_sets(sps: Vec<u8>, pps: Vec<u8>) -> Self {
        Packetizer { sps: Some(sps), pps: Some(pps), own_sps: false, own_pps: false }
    }

    /// The stream's first SPS and PPS (the seeded ones before it had any).
    pub fn parameter_sets(&self) -> Option<(&[u8], &[u8])> {
        Some((self.sps.as_deref()?, self.pps.as_deref()?))
    }

    /// The MP4 sample of one Annex B access unit, or `None` when it holds no picture. The first
    /// SPS / PPS go to the `avcC` record and repeats of them are left out of the samples (a
    /// different one stays in band, where readers find it); access unit delimiters are dropped.
    pub fn sample(&mut self, access_unit: &[u8]) -> Option<AvcSample> {
        let mut data = Vec::with_capacity(access_unit.len() + 16);
        let (mut key, mut picture) = (false, false);
        for nal in nal_units(access_unit) {
            let kind = nal[0] & 0x1f;
            match kind {
                NAL_AUD => continue,
                NAL_SPS if record(&mut self.sps, &mut self.own_sps, nal) => continue,
                NAL_PPS if record(&mut self.pps, &mut self.own_pps, nal) => continue,
                1..=5 => {
                    picture = true;
                    key |= kind == NAL_IDR;
                }
                _ => {}
            }
            let Ok(len) = u32::try_from(nal.len()) else { continue };
            data.extend_from_slice(&len.to_be_bytes());
            data.extend_from_slice(nal);
        }
        picture.then_some(AvcSample { data, key })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn au(nals: &[&[u8]]) -> Vec<u8> {
        let mut v = Vec::new();
        for (i, n) in nals.iter().enumerate() {
            // both start code lengths, as encoders write them
            v.extend_from_slice(if i % 2 == 0 { &[0, 0, 0, 1] } else { &[0, 0, 1] });
            v.extend_from_slice(n);
        }
        v
    }

    const SPS: &[u8] = &[0x67, 0x64, 0x00, 0x1f, 0xac];
    const PPS: &[u8] = &[0x68, 0xee, 0x3c, 0x80];
    const IDR: &[u8] = &[0x65, 0x88, 0x84, 0x00, 0x33];
    const P: &[u8] = &[0x41, 0x9a, 0x02];

    fn units(sample: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let mut i = 0;
        while i + 4 <= sample.len() {
            let n = u32::from_be_bytes([sample[i], sample[i + 1], sample[i + 2], sample[i + 3]]) as usize;
            out.push(sample[i + 4..i + 4 + n].to_vec());
            i += 4 + n;
        }
        out
    }

    #[test]
    fn parameter_sets_leave_the_samples_for_the_record() {
        let mut p = Packetizer::default();
        let first = p.sample(&au(&[&[0x09, 0xf0], SPS, PPS, &[0x06, 0x05, 0x01, 0x80], IDR])).unwrap();
        assert!(first.key);
        assert_eq!(units(&first.data), vec![vec![0x06, 0x05, 0x01, 0x80], IDR.to_vec()], "SEI and the picture stay, AUD, SPS and PPS go");
        assert_eq!(p.parameter_sets(), Some((SPS, PPS)));
        let next = p.sample(&au(&[P])).unwrap();
        assert!(!next.key);
        assert_eq!(units(&next.data), vec![P.to_vec()]);
        // a repeat of the same parameter sets at the next key frame is left out too
        let again = p.sample(&au(&[SPS, PPS, IDR])).unwrap();
        assert_eq!(units(&again.data), vec![IDR.to_vec()]);
    }

    #[test]
    fn the_streams_own_parameter_sets_replace_the_trial_sessions() {
        let other_sps = [0x67, 0x4d, 0x00, 0x1f];
        let mut p = Packetizer::with_parameter_sets(other_sps.to_vec(), PPS.to_vec());
        assert_eq!(p.parameter_sets(), Some((&other_sps[..], PPS)), "seeded before any output");
        let s = p.sample(&au(&[SPS, PPS, IDR])).unwrap();
        assert_eq!(p.parameter_sets(), Some((SPS, PPS)));
        assert_eq!(units(&s.data), vec![IDR.to_vec()]);
        // a different SPS later in the stream stays in band, where a reader finds it
        let s = p.sample(&au(&[&other_sps, PPS, IDR])).unwrap();
        assert_eq!(units(&s.data), vec![other_sps.to_vec(), IDR.to_vec()]);
    }

    #[test]
    fn hostile_access_units_give_no_sample_and_do_not_panic() {
        let mut p = Packetizer::default();
        for data in [&[][..], &[0, 0, 1], &[0, 0, 0, 1, 0, 0, 0], &[1, 2, 3, 0, 0], &[0, 0, 1, 0x09, 0xf0], &[0, 0, 1, 0, 0, 1, 0, 0, 1]] {
            assert_eq!(p.sample(data), None, "{data:?}");
        }
        // trailing zero bytes before the next start code belong to no unit
        assert_eq!(nal_units(&[0, 0, 1, 0x41, 7, 0, 0, 0, 0, 1, 0x41, 8]), vec![&[0x41, 7][..], &[0x41, 8][..]]);
    }

    #[test]
    fn nv12_is_the_luma_then_the_chroma_pairs() {
        let cfg = AvcOutConfig { width: 4, height: 2, fps_num: 24, fps_den: 1, kbps: 1, max_kbps: 1, cbr: false, keyint: 1, profile: AvcProfile::Main };
        let (y, u, v) = ([1u8, 2, 3, 4, 5, 6, 7, 8], [10u8, 11], [20u8, 21]);
        let mut out = vec![99; 3];
        interleave_nv12(&y, &u, &v, &mut out);
        assert_eq!(out, [1, 2, 3, 4, 5, 6, 7, 8, 10, 20, 11, 21]);
        assert_eq!(out.len(), cfg.nv12_len(), "the size the encoder is told");
        assert!(cfg.frame_hns() > 0);
    }

    fn settings() -> ExportSettings {
        ExportSettings { hardware_encoding: HardwareEncoding::Auto, bitrate_mode: BitrateMode::Vbr1Pass, ..Default::default() }
    }

    #[test]
    fn exports_the_hardware_cannot_write_go_to_the_software_encoder() {
        let rate = FrameRate::FPS_24;
        let ok = config_for(Format::H264, 1280, 720, rate, &settings()).unwrap();
        assert!(ok.max_kbps >= ok.kbps && ok.keyint > 0);
        assert!(config_for(Format::H264, 1280, 720, rate, &ExportSettings { hardware_encoding: HardwareEncoding::Off, ..settings() }).is_err());
        assert!(config_for(Format::Hevc, 1280, 720, rate, &settings()).is_err());
        assert!(config_for(Format::H264, 1281, 720, rate, &settings()).is_err());
        assert!(config_for(Format::H264, 1280, 720, rate, &ExportSettings { bitrate_mode: BitrateMode::Crf, ..settings() }).is_err());
        assert!(config_for(Format::H264, 1280, 720, rate, &ExportSettings { h264_profile: H264Profile::High10, ..settings() }).is_err());
        assert!(config_for(Format::H264, 1280, 720, FrameRate { num: 0, den: 1 }, &settings()).is_err());
    }
}
