//! Keeps the iPad connected: waits for it, streams, and starts over.

use std::convert::Infallible;
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use anyhow::Context;
use deskwing_protocol::DEVICE_PORT;

use crate::monitor::{self, Monitor};
use crate::session::{self, Report};
use crate::usbmux;

const RETRY_DELAY: Duration = Duration::from_secs(1);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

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
pub struct Settings {
    pub selection: Selection,
    pub fps: u32,
    /// In bits per second.
    pub bitrate: u32,
    pub paused: bool,
    /// Address to use instead of the USB cable, for development.
    pub connect: Option<SocketAddr>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            selection: Selection::Auto,
            fps: 60,
            bitrate: 30_000_000,
            paused: false,
            connect: None,
        }
    }
}

/// Why nothing is being streamed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Apple's USB service has to be installed first.
    ServiceMissing,
    NoDevice,
    /// The iPad is there, but the app is not open on it.
    AppClosed,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Waiting { reason: String, cause: Cause },
    Paused,
    Session(Report),
}

pub struct Service {
    settings: Mutex<Settings>,
    cancel: AtomicBool,
}

impl Service {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings: Mutex::new(settings),
            cancel: AtomicBool::new(false),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    /// Changes the settings, restarting the current session if needed.
    pub fn configure(&self, change: impl FnOnce(&mut Settings)) {
        let mut settings = self.settings.lock().unwrap();
        let before = settings.clone();
        change(&mut settings);
        if *settings != before {
            self.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Runs forever. `on_status` is only called when something changes.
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
            // A change made before this point is about to be taken into account.
            self.cancel.store(false, Ordering::Relaxed);
            let settings = self.settings();
            if settings.paused {
                report(Status::Paused);
            } else {
                let Err(error) = self.run_session(&settings, |r| report(Status::Session(r)));
                if self.cancel.load(Ordering::Relaxed) {
                    continue;
                }
                report(Status::Waiting {
                    reason: format!("{error:#}"),
                    cause: match error.downcast_ref() {
                        Some(usbmux::Error::ServiceUnavailable) => Cause::ServiceMissing,
                        Some(usbmux::Error::NoDevice) => Cause::NoDevice,
                        Some(usbmux::Error::AppNotRunning) => Cause::AppClosed,
                        _ => Cause::Other,
                    },
                });
            }
            thread::sleep(RETRY_DELAY);
        }
    }

    fn run_session(
        &self,
        settings: &Settings,
        report: impl Fn(Report),
    ) -> anyhow::Result<Infallible> {
        let stream = match settings.connect {
            Some(addr) => TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
                .with_context(|| format!("connexion à {addr} impossible"))?,
            None => connect_usb()?,
        };
        let monitor = select(monitor::list()?, &settings.selection)?;
        session::run(
            stream,
            &monitor,
            session::Options {
                fps: settings.fps,
                bitrate: settings.bitrate,
            },
            &self.cancel,
            report,
        )
    }
}

/// Tries every device, since an iPhone may be charging next to the iPad.
fn connect_usb() -> Result<TcpStream, usbmux::Error> {
    let mut last_error = usbmux::Error::NoDevice;
    for device in usbmux::list_devices()? {
        match usbmux::connect(&device, DEVICE_PORT) {
            Ok(stream) => return Ok(stream),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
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
