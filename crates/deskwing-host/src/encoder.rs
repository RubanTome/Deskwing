//! Low-latency H.264 encoding on the graphics card, through Media Foundation.

use std::mem::ManuallyDrop;
use std::time::{Duration, Instant};

use anyhow::{bail, Context};
use windows::core::{Interface, GUID};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::VARIANT;

use crate::gpu::Gpu;

const TIMEOUT: Duration = Duration::from_millis(500);
/// Keyframes are only sent on demand: the USB link does not lose data.
const GOP_SIZE: u32 = 1 << 20;
const NAL_SPS: u8 = 7;

#[derive(Debug, Clone, Copy)]
pub struct EncoderSettings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
}

/// One access unit in Annex B format.
pub struct Packet {
    pub data: Vec<u8>,
    pub keyframe: bool,
}

pub struct Encoder {
    transform: IMFTransform,
    events: IMFMediaEventGenerator,
    codec: ICodecAPI,
    _manager: IMFDXGIDeviceManager,
    frame_duration: i64,
    frame_count: i64,
    input_credits: u32,
}

impl Encoder {
    pub fn new(gpu: &Gpu, settings: EncoderSettings) -> anyhow::Result<Self> {
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)?;
            let transform = find_hardware_encoder()?;
            let attributes = transform.GetAttributes()?;
            attributes.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;

            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.context("no device manager")?;
            manager.ResetDevice(&gpu.device, token)?;
            transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)?;

            let codec: ICodecAPI = transform.cast()?;
            let set = |key: &GUID, value: VARIANT| codec.SetValue(key, &value);
            set(&CODECAPI_AVLowLatencyMode, true.into())
                .context("l'encodeur ne gère pas la faible latence")?;
            // Not every driver exposes all of these, and all have sane defaults.
            let _ = set(
                &CODECAPI_AVEncCommonRateControlMode,
                (eAVEncCommonRateControlMode_CBR.0 as u32).into(),
            );
            let _ = set(&CODECAPI_AVEncCommonMeanBitRate, settings.bitrate.into());
            let _ = set(&CODECAPI_AVEncMPVGOPSize, GOP_SIZE.into());

            let output = video_type(&MFVideoFormat_H264, &settings)?;
            output.SetUINT32(&MF_MT_AVG_BITRATE, settings.bitrate)?;
            output.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            transform
                .SetOutputType(0, &output, 0)
                .context("format vidéo refusé par l'encodeur")?;
            transform.SetInputType(0, &video_type(&MFVideoFormat_NV12, &settings)?, 0)?;

            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(Self {
                events: transform.cast()?,
                transform,
                codec,
                _manager: manager,
                frame_duration: 10_000_000 / i64::from(settings.fps),
                frame_count: 0,
                input_credits: 0,
            })
        }
    }

    /// Encodes one NV12 texture and waits for the result.
    pub fn encode(&mut self, texture: &ID3D11Texture2D, keyframe: bool) -> anyhow::Result<Packet> {
        while self.input_credits == 0 {
            if self.wait_event()? == METransformHaveOutput {
                bail!("l'encodeur a produit une image inattendue");
            }
        }
        unsafe {
            if keyframe {
                self.codec
                    .SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &1u32.into())?;
            }
            let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, texture, 0, false)?;
            buffer.SetCurrentLength(buffer.cast::<IMF2DBuffer>()?.GetContiguousLength()?)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(self.frame_count * self.frame_duration)?;
            sample.SetSampleDuration(self.frame_duration)?;
            self.transform.ProcessInput(0, &sample, 0)?;
        }
        self.frame_count += 1;
        self.input_credits -= 1;
        loop {
            if self.wait_event()? == METransformHaveOutput {
                if let Some(packet) = self.take_output()? {
                    return Ok(packet);
                }
            }
        }
    }

    /// Waits for the next encoder event, counting input requests on the way.
    fn wait_event(&mut self) -> anyhow::Result<MF_EVENT_TYPE> {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            match unsafe { self.events.GetEvent(MF_EVENT_FLAG_NO_WAIT) } {
                Ok(event) => {
                    unsafe { event.GetStatus()?.ok()? };
                    let kind = MF_EVENT_TYPE(unsafe { event.GetType()? } as i32);
                    if kind == METransformNeedInput {
                        self.input_credits += 1;
                    }
                    return Ok(kind);
                }
                Err(error) if error.code() == MF_E_NO_EVENTS_AVAILABLE => {
                    if Instant::now() > deadline {
                        bail!("l'encodeur vidéo ne répond plus");
                    }
                    std::thread::sleep(Duration::from_micros(500));
                }
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// Returns `None` when the encoder only announced a format change.
    fn take_output(&mut self) -> anyhow::Result<Option<Packet>> {
        let mut output = [MFT_OUTPUT_DATA_BUFFER::default()];
        let mut status = 0;
        let result = unsafe { self.transform.ProcessOutput(0, &mut output, &mut status) };
        let [output] = output;
        let sample = ManuallyDrop::into_inner(output.pSample);
        drop(ManuallyDrop::into_inner(output.pEvents));
        match result {
            Err(error) if error.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                unsafe {
                    let format = self.transform.GetOutputAvailableType(0, 0)?;
                    self.transform.SetOutputType(0, &format, 0)?;
                }
                return Ok(None);
            }
            other => other?,
        }
        let sample = sample.context("encoder returned no sample")?;
        let keyframe = unsafe { sample.GetUINT32(&MFSampleExtension_CleanPoint) }.unwrap_or(0) != 0;
        let mut data = read_sample(&sample)?;
        if keyframe && first_nal_types(&data).all(|nal| nal != NAL_SPS) {
            let mut with_header = self.sequence_header()?;
            with_header.append(&mut data);
            data = with_header;
        }
        Ok(Some(Packet { data, keyframe }))
    }

    /// Decoder parameters, for encoders that do not repeat them in the stream.
    fn sequence_header(&self) -> anyhow::Result<Vec<u8>> {
        unsafe {
            let format = self.transform.GetOutputCurrentType(0)?;
            let mut header = vec![0; format.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER)? as usize];
            format.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut header, None)?;
            Ok(header)
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe {
            let _ = self
                .transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            if let Ok(shutdown) = self.transform.cast::<IMFShutdown>() {
                let _ = shutdown.Shutdown();
            }
        }
    }
}

fn find_hardware_encoder() -> anyhow::Result<IMFTransform> {
    let input = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_NV12,
    };
    let output = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_H264,
    };
    let (mut list, mut count) = (std::ptr::null_mut(), 0);
    unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&input),
            Some(&output),
            &mut list,
            &mut count,
        )?;
        if list.is_null() {
            bail!("aucun encodeur H.264 matériel sur ce PC");
        }
        // Take ownership of every entry before freeing the array itself.
        let candidates: Vec<_> = (0..count as usize)
            .filter_map(|i| list.add(i).read())
            .collect();
        CoTaskMemFree(Some(list as *const _));
        candidates
            .iter()
            .find_map(|activate| activate.ActivateObject().ok())
            .context("aucun encodeur H.264 matériel sur ce PC")
    }
}

fn video_type(format: &GUID, settings: &EncoderSettings) -> windows::core::Result<IMFMediaType> {
    let pack = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    unsafe {
        let media = MFCreateMediaType()?;
        media.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        media.SetGUID(&MF_MT_SUBTYPE, format)?;
        media.SetUINT64(&MF_MT_FRAME_SIZE, pack(settings.width, settings.height))?;
        media.SetUINT64(&MF_MT_FRAME_RATE, pack(settings.fps, 1))?;
        media.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
        for (key, value) in [
            (MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0),
            (MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0),
            (MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0),
            (MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0),
            (MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0),
        ] {
            media.SetUINT32(&key, value as u32)?;
        }
        Ok(media)
    }
}

fn read_sample(sample: &IMFSample) -> windows::core::Result<Vec<u8>> {
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut data, mut len) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut data, None, Some(&mut len))?;
        let bytes = std::slice::from_raw_parts(data, len as usize).to_vec();
        buffer.Unlock()?;
        Ok(bytes)
    }
}

/// Types of the NAL units that start near the beginning of an access unit.
fn first_nal_types(data: &[u8]) -> impl Iterator<Item = u8> + '_ {
    data[..data.len().min(256)]
        .windows(4)
        .filter(|bytes| bytes[..3] == [0, 0, 1])
        .map(|bytes| bytes[3] & 0x1F)
}
