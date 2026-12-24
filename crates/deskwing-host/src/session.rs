//! One streaming session with a connected iPad.

use std::convert::Infallible;
use std::io;
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Context};
use deskwing_protocol::{Message, TouchPoint, PROTOCOL_VERSION, STREAM_VERSION};

use crate::capture::Capture;
use crate::convert::Converter;
use crate::encoder::{Encoder, EncoderSettings};
use crate::gpu::Gpu;
use crate::monitor::Monitor;
use crate::touch;

/// Frames sent but not yet acknowledged. Higher values add latency.
const MAX_IN_FLIGHT: u32 = 3;
/// Extra frames sent once the screen stops changing, to sharpen the picture.
const REFINE_FRAMES: u32 = 20;
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// iPadOS suspends the app in the background: it then stops acknowledging.
const STALL_TIMEOUT: Duration = Duration::from_secs(5);
const IDLE_WAIT: Duration = Duration::from_millis(250);
const STATS_PERIOD: Duration = Duration::from_secs(2);
/// Largest size every H.264 hardware encoder accepts.
const MAX_ENCODED_SIDE: u32 = 4096;

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub fps: u32,
    pub bitrate: u32,
}

/// What the session tells the application.
#[derive(Debug, Clone, PartialEq)]
pub enum Report {
    Started {
        monitor: String,
        width: u32,
        height: u32,
        fps: u32,
    },
    /// Averages over the last seconds.
    Stats {
        fps: f64,
        megabits: f64,
        /// From the start of encoding to the acknowledgement of the iPad.
        latency_ms: f64,
    },
    /// Version of the iPad app. Those before 0.3.0 do not tell.
    AppVersion(String),
    /// The person asked on the iPad to update its app.
    UpdateRequested,
}

enum Event {
    ScreenChanged,
    FrameAcked(u32),
    KeyframeRequested,
    Told(Report),
    Disconnected(io::Error),
}

/// What the iPad says about itself when the connection opens.
#[derive(Debug, Clone, Copy)]
pub struct Client {
    pub width: u32,
    pub height: u32,
    pub max_fps: u32,
}

/// Waits for the iPad to introduce itself.
pub fn greet(stream: &mut TcpStream) -> anyhow::Result<Client> {
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(HELLO_TIMEOUT))?;
    stream.set_write_timeout(Some(STALL_TIMEOUT))?;
    let hello = Message::read_from(stream).context("l'app iPad ne répond pas")?;
    stream.set_read_timeout(None)?;
    let Message::Hello {
        version,
        width,
        height,
        max_fps,
    } = hello
    else {
        bail!("premier message inattendu de l'iPad");
    };
    if version != PROTOCOL_VERSION {
        bail!("l'app iPad et le programme PC n'ont pas la même version : mets les deux à jour");
    }
    Ok(Client {
        width: width.into(),
        height: height.into(),
        max_fps: max_fps.into(),
    })
}

/// Whether the iPad closed a connection that carries nothing yet.
pub fn is_closed(stream: &TcpStream) -> bool {
    let _ = stream.set_nonblocking(true);
    let closed = match stream.peek(&mut [0]) {
        Ok(read) => read == 0,
        Err(error) => error.kind() != io::ErrorKind::WouldBlock,
    };
    let _ = stream.set_nonblocking(false);
    closed
}

/// Streams the monitor until the iPad disconnects, `cancel` is set or an error
/// occurs. The iPad must have been greeted first.
pub fn run(
    mut stream: TcpStream,
    client: Client,
    monitor: &Monitor,
    options: Options,
    cancel: &AtomicBool,
    report: impl Fn(Report),
) -> anyhow::Result<Infallible> {
    let (events, inbox) = mpsc::channel();
    let gpu = Gpu::new()?;
    let on_change = events.clone();
    let capture = Capture::start(&gpu, monitor, move || {
        let _ = on_change.send(Event::ScreenChanged);
    })?;
    let size = fit(capture.size(), (client.width, client.height));
    let fps = options.fps.min(client.max_fps).max(1);
    let mut converter = Converter::new(&gpu, capture.texture(), capture.size(), size, fps)?;
    let mut encoder = Encoder::new(
        &gpu,
        EncoderSettings {
            width: size.0,
            height: size.1,
            fps,
            bitrate: options.bitrate,
        },
    )?;
    Message::StreamConfig {
        version: STREAM_VERSION,
        width: size.0 as u16,
        height: size.1 as u16,
        fps: fps as u8,
    }
    .write_to(&mut stream)?;
    report(Report::Started {
        monitor: monitor.name.clone(),
        width: size.0,
        height: size.1,
        fps,
    });

    let reader = stream.try_clone()?;
    let _closer = CloseOnDrop(stream.try_clone()?);
    let (touches, touch_inbox) = mpsc::channel();
    let bounds = monitor.bounds;
    thread::spawn(move || {
        if let Err(error) = touch::run(touch_inbox, bounds) {
            eprintln!("Tactile indisponible : {}", error.message());
        }
    });
    thread::spawn(move || read_messages(reader, events, touches));

    let interval = Duration::from_secs(1) / fps;
    let mut next_due = Instant::now();
    let mut keyframe = true;
    let mut captured = false;
    let mut remaining = 0;
    let (mut sent, mut acked) = (0u32, 0u32);
    let mut last_ack = Instant::now();
    let mut stats = Stats::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            bail!("réglages modifiés");
        }
        let wanted = remaining > 0;
        let ready = sent.wrapping_sub(acked) < MAX_IN_FLIGHT;
        let wait = if wanted && ready {
            next_due.saturating_duration_since(Instant::now())
        } else {
            IDLE_WAIT
        };
        let first = match inbox.recv_timeout(wait) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => bail!("capture interrompue"),
        };
        let mut changed = false;
        for event in first.into_iter().chain(inbox.try_iter()) {
            match event {
                Event::ScreenChanged => changed = true,
                Event::FrameAcked(id) => {
                    // Ignore acknowledgements of frames that were never sent.
                    if sent.wrapping_sub(id) < sent.wrapping_sub(acked) {
                        acked = id;
                        last_ack = Instant::now();
                        stats.acked(id);
                    }
                }
                Event::KeyframeRequested => {
                    keyframe = true;
                    if captured {
                        remaining = remaining.max(1);
                    }
                }
                Event::Told(news) => report(news),
                Event::Disconnected(error) => {
                    return Err(error).context("l'iPad s'est déconnecté");
                }
            }
        }
        if changed && capture.update()? {
            captured = true;
            remaining = 1 + REFINE_FRAMES;
        }

        if sent.wrapping_sub(acked) >= MAX_IN_FLIGHT {
            if last_ack.elapsed() > STALL_TIMEOUT {
                bail!("l'iPad ne répond plus");
            }
            continue;
        }
        let now = Instant::now();
        if remaining == 0 || now < next_due {
            continue;
        }

        let packet = encoder.encode(converter.convert()?, keyframe)?;
        if sent == acked {
            // Nothing was in flight, so the stall clock starts now.
            last_ack = now;
        }
        sent = sent.wrapping_add(1);
        stats.sent(sent, packet.data.len(), now);
        Message::VideoFrame {
            id: sent,
            keyframe: packet.keyframe,
            data: packet.data,
        }
        .write_to(&mut stream)
        .context("l'iPad s'est déconnecté")?;
        keyframe = false;
        remaining -= 1;
        // Stay on a regular grid, unless we are already late by a full frame.
        next_due = (next_due + interval).max(now);
        if let Some(stats) = stats.take() {
            report(stats);
        }
    }
}

fn read_messages(mut stream: TcpStream, events: Sender<Event>, touches: Sender<Vec<TouchPoint>>) {
    loop {
        let event = match Message::read_from(&mut stream) {
            Ok(Message::FrameAck { id }) => Event::FrameAcked(id),
            Ok(Message::KeyframeRequest) => Event::KeyframeRequested,
            Ok(Message::AppInfo { version }) => Event::Told(Report::AppVersion(version)),
            Ok(Message::UpdateRequest) => Event::Told(Report::UpdateRequested),
            Ok(Message::Touch(points)) => {
                // Without touch support, the video must keep running.
                let _ = touches.send(points);
                continue;
            }
            Ok(_) => continue,
            Err(error) => {
                let _ = events.send(Event::Disconnected(error));
                return;
            }
        };
        if events.send(event).is_err() {
            return;
        }
    }
}

/// Unblocks the reader thread when the session ends.
struct CloseOnDrop(TcpStream);

impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

/// Largest even size with the aspect ratio of `source` that fits in `target`.
/// The picture is never enlarged: the iPad does that for free.
fn fit(source: (u32, u32), target: (u32, u32)) -> (u32, u32) {
    let limit = |target: u32| f64::from(target.min(MAX_ENCODED_SIDE));
    let (width, height) = (f64::from(source.0), f64::from(source.1));
    let scale = (limit(target.0) / width)
        .min(limit(target.1) / height)
        .min(1.0);
    let even = |side: f64| ((side * scale).round() as u32 & !1).max(2);
    (even(width), even(height))
}

/// Measures of the current period.
struct Stats {
    since: Instant,
    frames: u32,
    bytes: usize,
    in_flight: Vec<(u32, Instant)>,
    latencies: Vec<Duration>,
}

impl Stats {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            frames: 0,
            bytes: 0,
            in_flight: Vec::new(),
            latencies: Vec::new(),
        }
    }

    fn sent(&mut self, id: u32, bytes: usize, started: Instant) {
        self.frames += 1;
        self.bytes += bytes;
        self.in_flight.push((id, started));
    }

    fn acked(&mut self, id: u32) {
        self.in_flight.retain(|&(sent, started)| {
            let pending = id.wrapping_sub(sent) > u32::MAX / 2;
            if !pending {
                self.latencies.push(started.elapsed());
            }
            pending
        });
    }

    /// Returns the averages and starts over, once per period.
    fn take(&mut self) -> Option<Report> {
        let elapsed = self.since.elapsed();
        if elapsed < STATS_PERIOD {
            return None;
        }
        let seconds = elapsed.as_secs_f64();
        let latency = self.latencies.iter().sum::<Duration>().as_secs_f64();
        let report = Report::Stats {
            fps: f64::from(self.frames) / seconds,
            megabits: self.bytes as f64 * 8.0 / 1e6 / seconds,
            latency_ms: latency * 1000.0 / self.latencies.len().max(1) as f64,
        };
        self.since = Instant::now();
        self.frames = 0;
        self.bytes = 0;
        self.latencies.clear();
        Some(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_keeps_the_aspect_ratio_and_even_sides() {
        assert_eq!(fit((1920, 1080), (2360, 1640)), (1920, 1080));
        assert_eq!(fit((2880, 1800), (2360, 1640)), (2360, 1474));
        assert_eq!(fit((1080, 1920), (2360, 1640)), (922, 1640));
        assert_eq!(fit((7680, 4320), (9000, 9000)), (4096, 2304));
    }
}
