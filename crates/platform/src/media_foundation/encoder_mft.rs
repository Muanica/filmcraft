//! The Media Foundation side of the Windows H.264 export encoder: finding an H.264 encoder MFT
//! (the GPU's: Intel Quick Sync, AMD, NVIDIA), setting it up for one export and driving it with
//! NV12 pictures in system memory.
//!
//! Hardware encoder MFTs are asynchronous: they are unlocked (`MF_TRANSFORM_ASYNC_UNLOCK`) and
//! driven by their events (`METransformNeedInput` before each picture, `METransformHaveOutput` for
//! each access unit, `METransformDrainComplete` at the end). Microsoft's software encoder MFT is
//! synchronous (`ProcessInput`, then `ProcessOutput` until it needs more input); it is only used
//! where asked for ([`Which::Software`]: the tests on machines without a GPU encoder).
//!
//! FFI module (docs/adr/0001-platform-ffi.md): every `unsafe` block has a `// SAFETY:` comment,
//! the public items are safe and return `Result<_, String>`.

use std::mem::ManuallyDrop;

use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncCommonMaxBitRate, CODECAPI_AVEncCommonMeanBitRate, CODECAPI_AVEncCommonRateControlMode, CODECAPI_AVEncMPVDefaultBPictureCount,
    CODECAPI_AVEncMPVGOPSize, CODECAPI_AVLowLatencyMode, ICodecAPI, IMFActivate, IMFMediaEventGenerator, IMFMediaType, IMFSample, IMFShutdown, IMFTransform,
    METransformDrainComplete, METransformHaveOutput, METransformNeedInput, MF_E_NO_EVENTS_AVAILABLE, MF_E_NO_MORE_TYPES, MF_E_NOTACCEPTING,
    MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE, MF_EVENT_FLAG_NO_WAIT, MF_MT_AVG_BITRATE, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
    MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_TRANSFORM_ASYNC,
    MF_TRANSFORM_ASYNC_UNLOCK, MFMediaType_Video, MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG, MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER,
    MFT_ENUM_FLAG_SYNCMFT, MFT_MESSAGE_COMMAND_DRAIN, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_END_OF_STREAM, MFT_MESSAGE_NOTIFY_END_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_MESSAGE_SET_D3D_MANAGER, MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES,
    MFT_OUTPUT_STREAM_PROVIDES_SAMPLES, MFT_REGISTER_TYPE_INFO, MFVideoFormat_H264, MFVideoFormat_NV12, MFVideoInterlace_Progressive,
    eAVEncCommonRateControlMode_CBR, eAVEncCommonRateControlMode_PeakConstrainedVBR,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, Interface};

use super::gpu::{Gpu, ensure_com};
use super::mft::{MfApi, friendly_name};
use crate::avc_out::AvcOutConfig;

/// Which encoder MFTs to consider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// The GPU's (asynchronous) encoders: what exports use.
    Hardware,
    /// Windows' own synchronous software encoder (tests on machines without a GPU encoder).
    Software,
}

/// Whether the encoder is handed the Direct3D 11 device: some drivers only encode with one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    None,
    D3d11,
}

/// Upper bound on the outputs taken in one call: a misbehaving MFT cannot make a call loop.
const MAX_OUTPUTS_PER_CALL: usize = 1024;
/// Upper bound on the events handled while waiting for one: the same for an event loop.
const MAX_EVENTS_PER_WAIT: usize = 100_000;

/// One coded access unit: Annex B bytes and the picture's timestamp (100 ns units).
pub struct Coded {
    pub data: Vec<u8>,
    pub time: i64,
}

/// An H.264 encoder MFT set up for one stream.
pub struct EncoderMft {
    transform: IMFTransform,
    /// The event generator of an asynchronous MFT (`None` for a synchronous one).
    events: Option<IMFMediaEventGenerator>,
    name: String,
    /// The MFT allocates its output samples (else they are made here, `out_len` bytes each).
    provides_samples: bool,
    out_len: u32,
    /// `METransformNeedInput` events not answered yet.
    need_input: u32,
    drained: bool,
    /// Keeps the device the MFT was handed alive as long as the MFT.
    _gpu: Option<std::sync::Arc<Gpu>>,
}

// SAFETY: encoder MFTs are free-threaded COM objects; an `EncoderMft` is only used through `&mut`
// of the export encoder that owns it, one call at a time.
unsafe impl Send for EncoderMft {}

impl EncoderMft {
    /// The encoder for `cfg`: the first MFT of `which` that takes the configuration.
    pub fn open(api: &MfApi, cfg: &AvcOutConfig, which: Which, device: Device) -> Result<Self, String> {
        ensure_com()?;
        let input = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_NV12 };
        let output = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_H264 };
        let flags = match which {
            Which::Hardware => MFT_ENUM_FLAG(MFT_ENUM_FLAG_HARDWARE.0 | MFT_ENUM_FLAG_SORTANDFILTER.0),
            Which::Software => MFT_ENUM_FLAG(MFT_ENUM_FLAG_SYNCMFT.0 | MFT_ENUM_FLAG_SORTANDFILTER.0),
        };
        let candidates = api.transforms(MFT_CATEGORY_VIDEO_ENCODER, Some(&input), Some(&output), flags)?;
        if candidates.is_empty() {
            return Err(match which {
                Which::Hardware => "no hardware H.264 encoder on this computer".into(),
                Which::Software => "no H.264 encoder MFT (Media Foundation without its encoders)".into(),
            });
        }
        let mut reasons = Vec::new();
        for a in &candidates {
            match Self::configure(api, a, cfg, device) {
                Ok(e) => return Ok(e),
                Err(e) => reasons.push(e),
            }
        }
        Err(reasons.join("; "))
    }

    fn configure(api: &MfApi, activate: &IMFActivate, cfg: &AvcOutConfig, device: Device) -> Result<Self, String> {
        let name = friendly_name(activate).unwrap_or_else(|| "an H.264 encoder MFT".into());
        // SAFETY: a plain COM call on a live interface.
        let transform: IMFTransform = unsafe { activate.ActivateObject() }.map_err(|e| format!("{name}: cannot be created: {e}"))?;
        // SAFETY: plain COM calls on live interfaces. A synchronous MFT may have no attribute
        // store (`GetAttributes` fails): it is then not asynchronous.
        let events = unsafe {
            match transform.GetAttributes() {
                Ok(attrs) if attrs.GetUINT32(&MF_TRANSFORM_ASYNC).unwrap_or(0) != 0 => {
                    attrs.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1).map_err(|e| format!("{name}: cannot be unlocked: {e}"))?;
                    Some(transform.cast::<IMFMediaEventGenerator>().map_err(|e| format!("{name}: has no events: {e}"))?)
                }
                _ => None,
            }
        };
        let gpu = match device {
            Device::None => None,
            Device::D3d11 => {
                let gpu = Gpu::shared(api)?;
                // SAFETY: the parameter is a pointer to the device manager, which `gpu` keeps
                // alive; the encoder keeps `gpu` as long as the MFT.
                unsafe { transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, gpu.manager_param()) }
                    .map_err(|e| format!("{name}: refused the Direct3D device manager: {e}"))?;
                Some(gpu)
            }
        };
        let mut enc = EncoderMft { transform, events, name, provides_samples: false, out_len: 0, need_input: 0, drained: false, _gpu: gpu };
        enc.set_codec_options(cfg);
        enc.set_types(api, cfg)?;
        // SAFETY: plain COM calls on a live interface.
        unsafe {
            let info = enc.transform.GetOutputStreamInfo(0).map_err(|e| format!("{}: no output stream info: {e}", enc.name))?;
            let provides = (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32;
            enc.provides_samples = info.dwFlags & provides != 0;
            // the MFT's own figure, or a whole uncompressed picture: no access unit is larger
            enc.out_len = info.cbSize.max(u32::try_from(cfg.nv12_len()).unwrap_or(u32::MAX));
            enc.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0).map_err(|e| format!("{}: cannot start: {e}", enc.name))?;
            enc.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0).map_err(|e| format!("{}: cannot start: {e}", enc.name))?;
        }
        Ok(enc)
    }

    /// Rate control, key frame distance, no B-frames and low latency through `ICodecAPI`. These are
    /// requests: an encoder that ignores one is still used, and what matters (no reordering, an
    /// access unit per picture) is checked by the trial encode before an export uses it.
    fn set_codec_options(&self, cfg: &AvcOutConfig) {
        let Ok(api) = self.transform.cast::<ICodecAPI>() else {
            log::info!("{}: no ICodecAPI, using its default rate control", self.name);
            return;
        };
        let mode = if cfg.cbr { eAVEncCommonRateControlMode_CBR.0 } else { eAVEncCommonRateControlMode_PeakConstrainedVBR.0 };
        let options: [(&GUID, &str, VARIANT); 6] = [
            (&CODECAPI_AVEncCommonRateControlMode, "rate control mode", VARIANT::from(mode as u32)),
            (&CODECAPI_AVEncCommonMeanBitRate, "mean bitrate", VARIANT::from(cfg.kbps.saturating_mul(1000))),
            (&CODECAPI_AVEncCommonMaxBitRate, "maximum bitrate", VARIANT::from(cfg.max_kbps.saturating_mul(1000))),
            (&CODECAPI_AVEncMPVGOPSize, "key frame distance", VARIANT::from(cfg.keyint)),
            (&CODECAPI_AVEncMPVDefaultBPictureCount, "B-frames", VARIANT::from(0u32)),
            (&CODECAPI_AVLowLatencyMode, "low latency", VARIANT::from(true)),
        ];
        for (key, what, value) in &options {
            // SAFETY: both pointers refer to values alive for the call.
            if let Err(e) = unsafe { api.SetValue(*key, value) } {
                log::info!("{}: {what} not set: {e}", self.name);
            }
        }
    }

    /// The output type (H.264), then the input type (NV12), as encoder MFTs want them.
    fn set_types(&self, api: &MfApi, cfg: &AvcOutConfig) -> Result<(), String> {
        let size = (u64::from(cfg.width) << 32) | u64::from(cfg.height);
        let rate = (u64::from(cfg.fps_num) << 32) | u64::from(cfg.fps_den);
        let square = (1u64 << 32) | 1;
        let output = api.media_type()?;
        // SAFETY: plain COM calls on live interfaces.
        unsafe {
            let set = |t: &IMFMediaType| -> windows::core::Result<()> {
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
                t.SetUINT64(&MF_MT_FRAME_RATE, rate)?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, square)?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            };
            set(&output).map_err(|e| e.to_string())?;
            output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264).map_err(|e| e.to_string())?;
            output.SetUINT32(&MF_MT_AVG_BITRATE, cfg.kbps.saturating_mul(1000)).map_err(|e| e.to_string())?;
            output.SetUINT32(&MF_MT_MPEG2_PROFILE, cfg.profile as u32).map_err(|e| e.to_string())?;
            self.transform.SetOutputType(0, &output, 0).map_err(|e| format!("{}: does not take this output ({:?}): {e}", self.name, cfg.profile))?;
            let input = api.media_type()?;
            set(&input).map_err(|e| e.to_string())?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12).map_err(|e| e.to_string())?;
            input.SetUINT32(&MF_MT_DEFAULT_STRIDE, cfg.width).map_err(|e| e.to_string())?;
            if self.transform.SetInputType(0, &input, 0).is_ok() {
                return Ok(());
            }
            // some encoders only take one of the input types they list
            for i in 0..64 {
                match self.transform.GetInputAvailableType(0, i) {
                    Ok(t) if t.GetGUID(&MF_MT_SUBTYPE).ok() == Some(MFVideoFormat_NV12) => {
                        set(&t).map_err(|e| e.to_string())?;
                        return self.transform.SetInputType(0, &t, 0).map_err(|e| format!("{}: does not take NV12 pictures: {e}", self.name));
                    }
                    Ok(_) => {}
                    Err(e) if e.code() == MF_E_NO_MORE_TYPES => break,
                    Err(e) => return Err(format!("{}: no input types: {e}", self.name)),
                }
            }
        }
        Err(format!("{}: does not take NV12 pictures", self.name))
    }

    /// The MFT's name, for logs and reports.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Encode one NV12 picture (luma, then interleaved chroma) of time `time`, lasting `duration`
    /// (100 ns units). Returns the access units that came out meanwhile.
    pub fn encode(&mut self, api: &MfApi, nv12: &[u8], time: i64, duration: i64) -> Result<Vec<Coded>, String> {
        ensure_com()?;
        let sample = api.sample_of(nv12, time)?;
        // SAFETY: a plain COM call on a live interface.
        unsafe { sample.SetSampleDuration(duration) }.map_err(|e| format!("cannot time the picture: {e}"))?;
        let mut out = Vec::new();
        if self.events.is_some() {
            let mut waited = 0;
            while self.need_input == 0 {
                self.next_event(api, true, &mut out)?;
                waited += 1;
                if waited > MAX_EVENTS_PER_WAIT {
                    return Err(format!("{}: never asked for the next picture", self.name));
                }
            }
            self.need_input -= 1;
            // SAFETY: a plain COM call on live interfaces.
            unsafe { self.transform.ProcessInput(0, &sample, 0) }.map_err(|e| format!("{}: did not take the picture: {e}", self.name))?;
            while self.next_event(api, false, &mut out)? {}
        } else {
            for _ in 0..MAX_OUTPUTS_PER_CALL {
                // SAFETY: a plain COM call on live interfaces.
                match unsafe { self.transform.ProcessInput(0, &sample, 0) } {
                    Ok(()) => {
                        self.pull_all(api, &mut out)?;
                        return Ok(out);
                    }
                    Err(e) if e.code() == MF_E_NOTACCEPTING => self.pull_all(api, &mut out)?,
                    Err(e) => return Err(format!("{}: did not take the picture: {e}", self.name)),
                }
            }
            return Err(format!("{}: never took the picture", self.name));
        }
        Ok(out)
    }

    /// End the stream: the access units the encoder still holds.
    pub fn finish(&mut self, api: &MfApi) -> Result<Vec<Coded>, String> {
        ensure_com()?;
        let mut out = Vec::new();
        // SAFETY: plain COM calls on a live interface.
        unsafe {
            self.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0).map_err(|e| format!("{}: cannot end the stream: {e}", self.name))?;
            self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0).map_err(|e| format!("{}: cannot drain: {e}", self.name))?;
        }
        if self.events.is_some() {
            let mut waited = 0;
            while !self.drained {
                self.next_event(api, true, &mut out)?;
                waited += 1;
                if waited > MAX_EVENTS_PER_WAIT {
                    return Err(format!("{}: never finished draining", self.name));
                }
            }
        } else {
            self.pull_all(api, &mut out)?;
        }
        Ok(out)
    }

    /// Handle one event of an asynchronous MFT (waiting for it when `wait`). `false`: there was none.
    fn next_event(&mut self, api: &MfApi, wait: bool, out: &mut Vec<Coded>) -> Result<bool, String> {
        let Some(events) = &self.events else { return Ok(false) };
        let flags = if wait { windows::Win32::Media::MediaFoundation::MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(0) } else { MF_EVENT_FLAG_NO_WAIT };
        // SAFETY: plain COM calls on live interfaces.
        let (kind, status) = unsafe {
            let event = match events.GetEvent(flags) {
                Ok(e) => e,
                Err(e) if e.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(false),
                Err(e) => return Err(format!("{}: no event: {e}", self.name)),
            };
            (event.GetType().map_err(|e| e.to_string())?, event.GetStatus().map_err(|e| e.to_string())?)
        };
        if status.is_err() {
            return Err(format!("{}: failed ({status:?})", self.name));
        }
        match kind {
            k if k == METransformNeedInput.0 as u32 => self.need_input += 1,
            k if k == METransformHaveOutput.0 as u32 => {
                if let Some(c) = self.take_output(api)? {
                    out.push(c);
                }
            }
            k if k == METransformDrainComplete.0 as u32 => self.drained = true,
            _ => {}
        }
        Ok(true)
    }

    /// Everything a synchronous MFT has ready.
    fn pull_all(&mut self, api: &MfApi, out: &mut Vec<Coded>) -> Result<(), String> {
        for _ in 0..MAX_OUTPUTS_PER_CALL {
            match self.take_output(api)? {
                Some(c) => out.push(c),
                None => return Ok(()),
            }
        }
        Err(format!("{}: gave more output than it was given input", self.name))
    }

    /// One access unit, or `None` when the MFT has none ready (or renegotiated its output type).
    fn take_output(&mut self, api: &MfApi) -> Result<Option<Coded>, String> {
        let given = if self.provides_samples { None } else { Some(api.empty_sample(self.out_len)?) };
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER { dwStreamID: 0, pSample: ManuallyDrop::new(given), dwStatus: 0, pEvents: ManuallyDrop::new(None) }];
        let mut status = 0u32;
        // SAFETY: one output buffer descriptor, with a sample of our own when the MFT does not
        // provide one, and a live status out-pointer.
        let r = unsafe { self.transform.ProcessOutput(0, &mut buffers, &mut status) };
        // SAFETY: the descriptor's fields were initialised above and are taken once; dropping them
        // releases the references (ours, or those the MFT handed over even on failure).
        let (sample, _events) = unsafe { (ManuallyDrop::take(&mut buffers[0].pSample), ManuallyDrop::take(&mut buffers[0].pEvents)) };
        match r {
            Ok(()) => {
                let sample = sample.ok_or_else(|| format!("{}: produced no sample", self.name))?;
                Ok(Some(Coded { data: bytes_of(&sample)?, time: sample_time(&sample) }))
            }
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(None),
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                // SAFETY: plain COM calls on live interfaces.
                unsafe {
                    let t = self.transform.GetOutputAvailableType(0, 0).map_err(|e| format!("{}: no output type after a change: {e}", self.name))?;
                    self.transform.SetOutputType(0, &t, 0).map_err(|e| format!("{}: refused its own output type: {e}", self.name))?;
                }
                Ok(None)
            }
            Err(e) => Err(format!("{}: ProcessOutput failed: {e}", self.name)),
        }
    }
}

impl Drop for EncoderMft {
    fn drop(&mut self) {
        // SAFETY: plain COM calls on a live interface; failures leave nothing to undo.
        unsafe {
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            // an asynchronous MFT is shut down, so its worker threads end
            if self.events.is_some()
                && let Ok(s) = self.transform.cast::<IMFShutdown>()
            {
                let _ = s.Shutdown();
            }
        }
    }
}

fn sample_time(sample: &IMFSample) -> i64 {
    // SAFETY: a plain COM call on a live interface.
    unsafe { sample.GetSampleTime() }.unwrap_or(i64::MIN)
}

/// The bytes of `sample`.
fn bytes_of(sample: &IMFSample) -> Result<Vec<u8>, String> {
    // SAFETY: `Lock` gives a readable block of `len` bytes valid until `Unlock`; the copy stays
    // within it and the buffer is unlocked before returning.
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer().map_err(|e| format!("cannot read the coded picture: {e}"))?;
        let (mut ptr, mut len) = (std::ptr::null_mut::<u8>(), 0u32);
        buffer.Lock(&mut ptr, None, Some(&mut len)).map_err(|e| format!("cannot lock the coded picture: {e}"))?;
        let data = if ptr.is_null() { Vec::new() } else { std::slice::from_raw_parts(ptr, len as usize).to_vec() };
        let _ = buffer.Unlock();
        Ok(data)
    }
}
