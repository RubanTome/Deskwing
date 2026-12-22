//! Keeps the iPad connected: waits for it, streams, and starts over.

use std::convert::Infallible;
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use anyhow::{bail, Context};
use deskwing_protocol::DEVICE_PORT;

use crate::monitor::{self, Monitor};
use crate::{session, usbmux};

const RETRY_DELAY: Duration = Duration::from_secs(1);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

pub struct Settings {
    pub fps: u32,
    /// In bits per second.
    pub bitrate: u32,
    pub stats: bool,
    /// Address to use instead of the USB cable, for development.
    pub connect: Option<SocketAddr>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            fps: 60,
            bitrate: 30_000_000,
            stats: false,
            connect: None,
        }
    }
}

/// Which monitor to show on the iPad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    /// First secondary monitor, or the primary one when it is alone.
    Auto,
    /// Position in the list, from 1.
    Number(usize),
    Name(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Waiting {
        reason: String,
        /// Apple's USB service has to be installed first.
        service_missing: bool,
    },
    Streaming(String),
}

pub struct Service {
    settings: Settings,
    selection: Mutex<Selection>,
    cancel: AtomicBool,
}

impl Service {
    pub fn new(settings: Settings, selection: Selection) -> Self {
        Self {
            settings,
            selection: Mutex::new(selection),
            cancel: AtomicBool::new(false),
        }
    }

    pub fn selection(&self) -> Selection {
        self.selection.lock().unwrap().clone()
    }

    /// Switches to another monitor, restarting the current session.
    pub fn select(&self, selection: Selection) {
        *self.selection.lock().unwrap() = selection;
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Runs forever. `on_status` is only called when the status changes.
    pub fn run(&self, on_status: impl Fn(Status)) -> ! {
        let last = Mutex::new(None);
        let report = |status: Status| {
            let mut last = last.lock().unwrap();
            if last.as_ref() != Some(&status) {
                *last = Some(status.clone());
                on_status(status);
            }
        };
        loop {
            let Err(error) = self.run_session(|stream| report(Status::Streaming(stream)));
            report(Status::Waiting {
                reason: format!("{error:#}"),
                service_missing: matches!(
                    error.downcast_ref(),
                    Some(usbmux::Error::ServiceUnavailable)
                ),
            });
            thread::sleep(RETRY_DELAY);
        }
    }

    fn run_session(&self, on_start: impl FnOnce(String)) -> anyhow::Result<Infallible> {
        let stream = match self.settings.connect {
            Some(addr) => TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
                .with_context(|| format!("connexion à {addr} impossible"))?,
            None => connect_usb()?,
        };
        // A change made before this point is about to be taken into account.
        self.cancel.store(false, Ordering::Relaxed);
        let monitor = select(monitor::list()?, &self.selection())?;
        session::run(
            stream,
            &monitor,
            session::Options {
                fps: self.settings.fps,
                bitrate: self.settings.bitrate,
                stats: self.settings.stats,
            },
            &self.cancel,
            on_start,
        )
    }
}

/// Tries every device, since an iPhone may be charging next to the iPad.
fn connect_usb() -> anyhow::Result<TcpStream> {
    let mut last_error = None;
    for device in usbmux::list_devices()? {
        match usbmux::connect(&device, DEVICE_PORT) {
            Ok(stream) => return Ok(stream),
            Err(error) => last_error = Some(error),
        }
    }
    match last_error {
        Some(error) => Err(error.into()),
        None => bail!("branche l'iPad en USB et touche « Faire confiance » sur l'iPad"),
    }
}

fn select(monitors: Vec<Monitor>, selection: &Selection) -> anyhow::Result<Monitor> {
    let index = match selection {
        Selection::Auto => Some(monitors.iter().position(|m| !m.primary).unwrap_or(0)),
        Selection::Number(number) => number.checked_sub(1),
        Selection::Name(name) => monitors.iter().position(|m| &m.name == name),
    };
    index
        .and_then(|index| monitors.into_iter().nth(index))
        .context("l'écran choisi n'existe plus")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Bounds;

    fn monitor(name: &str, primary: bool) -> Monitor {
        Monitor {
            handle: Default::default(),
            name: name.into(),
            bounds: Bounds {
                left: 0,
                top: 0,
                width: 1920,
                height: 1080,
            },
            primary,
        }
    }

    #[test]
    fn selects_the_expected_monitor() {
        let both = || vec![monitor("A", true), monitor("B", false)];
        let name = |monitors, selection| select(monitors, &selection).map(|m| m.name).ok();
        assert_eq!(name(both(), Selection::Auto).unwrap(), "B");
        assert_eq!(
            name(vec![monitor("A", true)], Selection::Auto).unwrap(),
            "A"
        );
        assert_eq!(name(both(), Selection::Number(1)).unwrap(), "A");
        assert_eq!(name(both(), Selection::Name("B".into())).unwrap(), "B");
        for missing in [
            Selection::Number(0),
            Selection::Number(3),
            Selection::Name("C".into()),
        ] {
            assert_eq!(name(both(), missing), None);
        }
    }
}
