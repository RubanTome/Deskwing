//! Screen capture through Windows.Graphics.Capture, mouse cursor included.

use anyhow::{bail, Context};
use windows::core::{factory, IInspectable, Interface};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Texture2D, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

use crate::gpu::Gpu;
use crate::monitor::Monitor;

const POOL_SIZE: i32 = 2;

pub struct Capture {
    gpu: Gpu,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    latest: ID3D11Texture2D,
    width: u32,
    height: u32,
}

impl Capture {
    /// Starts capturing. `on_frame` runs on a system thread each time the
    /// screen changes; call [`Capture::update`] afterwards.
    pub fn start(
        gpu: &Gpu,
        monitor: &Monitor,
        on_frame: impl Fn() + Send + 'static,
    ) -> anyhow::Result<Self> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor.handle()) }
            .context("capture de l'écran impossible")?;
        let dxgi: IDXGIDevice = gpu.device.cast()?;
        let device: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }?.cast()?;

        let size = item.Size()?;
        let (width, height) = (size.Width as u32, size.Height as u32);
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            POOL_SIZE,
            size,
        )?;
        pool.FrameArrived(
            &TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |_, _| {
                on_frame();
                Ok(())
            }),
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        // Older Windows versions cannot hide the yellow capture border.
        let _ = session.SetIsBorderRequired(false);
        let latest = gpu.create_texture(
            width,
            height,
            DXGI_FORMAT_B8G8R8A8_UNORM,
            D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE,
        )?;
        session.StartCapture()?;
        Ok(Self {
            gpu: gpu.clone(),
            pool,
            session,
            latest,
            width,
            height,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Last known content of the screen.
    pub fn texture(&self) -> &ID3D11Texture2D {
        &self.latest
    }

    /// Copies the most recent frame, if any. Returns whether there was one.
    pub fn update(&self) -> anyhow::Result<bool> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            newest = Some(frame);
        }
        let Some(frame) = newest else {
            return Ok(false);
        };
        let size = frame.ContentSize()?;
        if (size.Width as u32, size.Height as u32) != (self.width, self.height) {
            bail!("la résolution de l'écran a changé");
        }
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        unsafe {
            let texture: ID3D11Texture2D = access.GetInterface()?;
            self.gpu.context.CopyResource(&self.latest, &texture);
        }
        Ok(true)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
