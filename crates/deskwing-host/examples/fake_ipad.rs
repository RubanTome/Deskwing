//! Stands in for the iPad app during development.
//!
//! ```powershell
//! cargo run --example fake_ipad -- 10 capture.h264
//! cargo run --bin deskwing-cli -- start --stats --connect 127.0.0.1:7891
//! ```
//!
//! `DESKWING_APP_VERSION` is the version it claims. With `DESKWING_ASK_UPDATE`,
//! it also asks for its update.

use std::fs::File;
use std::io::{self, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use deskwing_protocol::{Message, DEVICE_PORT, PROTOCOL_VERSION};

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let seconds = args.next().and_then(|arg| arg.parse().ok()).unwrap_or(10);
    let mut output = args.next().map(File::create).transpose()?;

    let listener = TcpListener::bind(("127.0.0.1", DEVICE_PORT))?;
    listener.set_nonblocking(true)?;
    let end = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < end {
        // The PC comes back each time the monitors change.
        match listener.accept() {
            Ok((stream, _)) => {
                if let Err(error) = watch(stream, end, output.as_mut()) {
                    println!("Session terminée : {error}");
                }
            }
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
    Ok(())
}

fn watch(mut stream: TcpStream, end: Instant, mut output: Option<&mut File>) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(end.saturating_duration_since(Instant::now())))?;
    Message::Hello {
        version: PROTOCOL_VERSION,
        width: 2360,
        height: 1640,
        max_fps: 60,
    }
    .write_to(&mut stream)?;
    println!("{:?}", Message::read_from(&mut stream)?);
    if let Ok(version) = std::env::var("DESKWING_APP_VERSION") {
        Message::AppInfo { version }.write_to(&mut stream)?;
    }
    if std::env::var_os("DESKWING_ASK_UPDATE").is_some() {
        Message::UpdateRequest.write_to(&mut stream)?;
    }

    let (mut frames, mut bytes) = (0, 0);
    while Instant::now() < end {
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
