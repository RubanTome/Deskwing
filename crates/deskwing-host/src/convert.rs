//! Scales the screen to the stream size and converts it to NV12 (BT.709,
//! limited range), the format hardware encoders take.

use std::mem::ManuallyDrop;

use anyhow::Context;
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::gpu::Gpu;

/// The encoder may still read a surface while the next one is being drawn.
const SURFACES: usize = 4;

pub struct Converter {
    context: ID3D11VideoContext1,
    processor: ID3D11VideoProcessor,
    input: ID3D11VideoProcessorInputView,
    outputs: Vec<(ID3D11Texture2D, ID3D11VideoProcessorOutputView)>,
    next: usize,
}

impl Converter {
    /// `source` must be filled after this call: Intel drivers show as black
    /// anything written to it before.
    pub fn new(
        gpu: &Gpu,
        source: &ID3D11Texture2D,
        (src_width, src_height): (u32, u32),
        (width, height): (u32, u32),
        fps: u32,
    ) -> anyhow::Result<Self> {
        let device: ID3D11VideoDevice = gpu.device.cast()?;
        let context: ID3D11VideoContext1 = gpu.context.cast()?;
        let rate = DXGI_RATIONAL {
            Numerator: fps,
            Denominator: 1,
        };
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: src_width,
            InputHeight: src_height,
            OutputFrameRate: rate,
            OutputWidth: width,
            OutputHeight: height,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
        };
        unsafe {
            let enumerator = device.CreateVideoProcessorEnumerator(&content)?;
            let processor = device.CreateVideoProcessor(&enumerator, 0)?;
            context.VideoProcessorSetStreamColorSpace1(
                &processor,
                0,
                DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
            );
            context.VideoProcessorSetOutputColorSpace1(
                &processor,
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
            );
            // Drivers must not "enhance" a desktop as if it were a film.
            context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);

            let mut input = None;
            device.CreateVideoProcessorInputView(
                source,
                &enumerator,
                &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                },
                Some(&mut input),
            )?;

            let outputs = (0..SURFACES)
                .map(|_| {
                    let texture = gpu.create_texture(
                        width,
                        height,
                        DXGI_FORMAT_NV12,
                        D3D11_BIND_RENDER_TARGET,
                    )?;
                    let mut view = None;
                    device.CreateVideoProcessorOutputView(
                        &texture,
                        &enumerator,
                        &D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                            ..Default::default()
                        },
                        Some(&mut view),
                    )?;
                    Ok((texture, view.context("no output view")?))
                })
                .collect::<anyhow::Result<_>>()?;

            Ok(Self {
                context,
                processor,
                input: input.context("no input view")?,
                outputs,
                next: 0,
            })
        }
    }

    /// Converts the current content of the source texture.
    pub fn convert(&mut self) -> anyhow::Result<&ID3D11Texture2D> {
        let (texture, view) = &self.outputs[self.next];
        self.next = (self.next + 1) % SURFACES;
        let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: ManuallyDrop::new(Some(self.input.clone())),
            ..Default::default()
        };
        let result = unsafe {
            self.context
                .VideoProcessorBlt(&self.processor, view, 0, std::slice::from_ref(&stream))
        };
        unsafe { ManuallyDrop::drop(&mut stream.pInputSurface) };
        result?;
        Ok(texture)
    }
}
