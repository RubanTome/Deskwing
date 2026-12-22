//! Needs a graphics card with an H.264 encoder, which CI machines lack:
//! `cargo test -p deskwing-host -- --ignored`

use std::time::Instant;

use deskwing_host::convert::Converter;
use deskwing_host::encoder::{Encoder, EncoderSettings};
use deskwing_host::gpu::Gpu;
use windows::Win32::Graphics::Direct3D11::{D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

/// Red, green, blue and white quadrants, in BGRA.
fn quadrants(width: usize, height: usize) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            pixels.extend(match (y < height / 2, x < width / 2) {
                (true, true) => [0, 0, 255, 255],
                (true, false) => [0, 255, 0, 255],
                (false, true) => [255, 0, 0, 255],
                (false, false) => [255, 255, 255, 255],
            });
        }
    }
    pixels
}

/// Set `DESKWING_FIXTURE` to a path to regenerate the sample of the iPad tests.
#[test]
#[ignore = "needs a hardware encoder"]
fn encodes_a_decodable_stream() {
    let (width, height) = (640, 480);
    let gpu = Gpu::new().unwrap();
    let source = gpu
        .create_texture(
            width,
            height,
            DXGI_FORMAT_B8G8R8A8_UNORM,
            D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE,
        )
        .unwrap();
    let size = (width, height);
    let mut converter = Converter::new(&gpu, &source, size, size, 60).unwrap();
    let pixels = quadrants(width as usize, height as usize);
    unsafe {
        gpu.context.UpdateSubresource(
            &source,
            0,
            None,
            pixels.as_ptr().cast(),
            width * 4,
            width * height * 4,
        );
    }
    let mut encoder = Encoder::new(
        &gpu,
        EncoderSettings {
            width,
            height,
            fps: 60,
            bitrate: 4_000_000,
        },
    )
    .unwrap();

    let mut keyframes = Vec::new();
    for index in 0..30 {
        let started = Instant::now();
        let packet = encoder
            .encode(converter.convert().unwrap(), index == 0 || index == 20)
            .unwrap();
        println!(
            "image {index}: {} octets, {:?}",
            packet.data.len(),
            started.elapsed()
        );
        assert!(packet.data.starts_with(&[0, 0, 0, 1]) || packet.data.starts_with(&[0, 0, 1]));
        if packet.keyframe {
            keyframes.push(index);
            let has_sps = packet
                .data
                .windows(4)
                .any(|bytes| bytes[..3] == [0, 0, 1] && bytes[3] & 0x1F == 7);
            assert!(has_sps, "keyframe {index} cannot be decoded on its own");
        }
        if index == 0 {
            if let Ok(path) = std::env::var("DESKWING_FIXTURE") {
                std::fs::write(path, &packet.data).unwrap();
            }
        }
    }
    assert_eq!(keyframes, [0, 20]);
}
