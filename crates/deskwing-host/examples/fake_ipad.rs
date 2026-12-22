//! Stands in for the iPad app during development.
//!
//! ```powershell
//! cargo run --example fake_ipad -- 10 capture.h264
//! cargo run --bin deskwing-cli -- start --stats --connect 127.0.0.1:7891
//! ```

use std::fs::File;
use std::io::Write;
use std::net::TcpListener;
use std::time::{Duration, Instant};

use deskwing_protocol::{Message, DEVICE_PORT, PROTOCOL_VERSION};

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let seconds = args.next().and_then(|arg| arg.parse().ok()).unwrap_or(10);
    let mut output = args.next().map(File::create).transpose()?;

    let listener = TcpListener::bind(("127.0.0.1", DEVICE_PORT))?;
    let (mut stream, _) = listener.accept()?;
    stream.set_nodelay(true)?;
    Message::Hello {
        version: PROTOCOL_VERSION,
        width: 2360,
        height: 1640,
        max_fps: 60,
    }
    .write_to(&mut stream)?;
    println!("{:?}", Message::read_from(&mut stream)?);

    stream.set_read_timeout(Some(Duration::from_secs(seconds)))?;
    let started = Instant::now();
    let (mut frames, mut bytes) = (0, 0);
    while started.elapsed() < Duration::from_secs(seconds) {
        let Ok(Message::VideoFrame { id, data, .. }) = Message::read_from(&mut stream) else {
            break;
        };
        frames += 1;
        bytes += data.len();
        if let Some(output) = &mut output {
            output.write_all(&data)?;
        }
        Message::FrameAck { id }.write_to(&mut stream)?;
    }
    println!("{frames} images, {bytes} octets");
    Ok(())
}
