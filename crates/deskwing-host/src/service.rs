//! Keeps the iPad connected: waits for it, streams, and starts over.

use std::convert::Infallible;
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Context};
use deskwing_protocol::DEVICE_PORT;

use crate::display::Mode;
use crate::monitor::{self, Monitor};
use crate::session::{self, Client, Report};
use crate::usbmux;
use crate::virtual_display::VirtualDisplay;
use crate::{config, display};

const RETRY_DELAY: Duration = Duration::from_secs(1);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// How often to look for a change made with Win+P or the display settings.
const DISPLAY_PERIOD: Duration = Duration::from_millis(300);
/// How long Windows may take to notice or use a new monitor.
const DISPLAY_TIMEOUT: Duration = Duration::from_secs(4);
/// The screen stays plugged that long without the iPad, so that windows do not
/// move when the person just switches to another app.
const UNPLUG_DELAY: Duration = Duration::from_secs(10);
/// Makes text about as large as in iPad apps.
const SCREEN_SCALE: i32 = 200;

/// Which monitor to show on the iPad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    /// The virtual screen of the iPad. Without its driver, the first secondary
    /// monitor, or the primary one when it is alone.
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
    Waiting {
        reason: String,
        cause: Cause,
    },
    Paused,
    /// The iPad is connected, but Windows does not use its screen.
    ScreenOff,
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
            // Asking twice is not a repetition.
            let asked = status == Status::Session(Report::UpdateRequested);
            if asked || last.as_ref() != Some(&status) {
                *last = Some(status.clone());
                on_status(status);
            }
        };
        let mut screen: Option<VirtualDisplay> = None;
        let mut last_seen = Instant::now();
        loop {
            // A change made before this point is about to be taken into account.
            self.cancel.store(false, Ordering::Relaxed);
            let settings = self.settings();
            if settings.paused {
                screen = None;
                report(Status::Paused);
            } else {
                let Err(error) = self.run_session(&settings, &mut screen, &mut last_seen, &report);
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
                if last_seen.elapsed() > UNPLUG_DELAY {
                    screen = None;
                }
            }
            thread::sleep(RETRY_DELAY);
        }
    }

    fn run_session(
        &self,
        settings: &Settings,
        screen: &mut Option<VirtualDisplay>,
        last_seen: &mut Instant,
        report: &impl Fn(Status),
    ) -> anyhow::Result<Infallible> {
        let mut stream = match settings.connect {
            Some(addr) => TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
                .with_context(|| format!("connexion à {addr} impossible"))?,
            None => connect_usb()?,
        };
        let client = session::greet(&mut stream)?;
        let result = self.serve(settings, stream, client, screen, report);
        *last_seen = Instant::now();
        result
    }

    fn serve(
        &self,
        settings: &Settings,
        stream: TcpStream,
        client: Client,
        screen: &mut Option<VirtualDisplay>,
        report: &impl Fn(Status),
    ) -> anyhow::Result<Infallible> {
        if settings.selection == Selection::Auto {
            // The driver removes the monitor when the PC sleeps.
            if screen.is_some() && !wait_until(display::is_plugged) {
                *screen = None;
            }
            if screen.is_none() {
                *screen = plug(client)?;
            }
        } else {
            *screen = None;
        }
        let find = || find_monitor(&settings.selection, screen.is_some());

        let monitor = loop {
            if self.cancel.load(Ordering::Relaxed) {
                bail!("réglages modifiés");
            }
            if session::is_closed(&stream) {
                bail!("l'iPad s'est déconnecté");
            }
            if let Some(monitor) = find()? {
                if screen.is_some() {
                    if let Err(error) = prepare(&monitor.name, client) {
                        eprintln!("Écran de l'iPad mal préparé : {error:#}");
                    }
                }
                // Preparing changes the resolution, which must be up to date.
                if let Some(monitor) = find()? {
                    break monitor;
                }
            }
            report(Status::ScreenOff);
            thread::sleep(DISPLAY_PERIOD);
        };

        let options = session::Options {
            fps: settings.fps,
            bitrate: settings.bitrate,
        };
        let done = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    // Errors happen while Windows is switching: look again.
                    if find().is_ok_and(|found| found.as_ref() != Some(&monitor)) {
                        self.cancel.store(true, Ordering::Relaxed);
                        return;
                    }
                    thread::sleep(DISPLAY_PERIOD);
                }
            });
            let result = session::run(stream, client, &monitor, options, &self.cancel, |r| {
                report(Status::Session(r))
            });
            done.store(true, Ordering::Relaxed);
            // Windows changed the monitors under the session: just start over.
            if !matches!(find(), Ok(Some(found)) if found == monitor) {
                self.cancel.store(true, Ordering::Relaxed);
            }
            result
        })
    }
}

/// Creates the screen of the iPad. Returns `None` without the driver.
fn plug(client: Client) -> anyhow::Result<Option<VirtualDisplay>> {
    let Some(screen) = VirtualDisplay::plug()? else {
        return Ok(None);
    };
    if !wait_until(display::is_plugged) {
        bail!("Windows ne voit pas l'écran virtuel");
    }
    let size = (client.width, client.height);
    if config::load().ipad_size != Some(size) {
        // Windows may start by duplicating, or by not using the screen at all.
        if let Err(error) = display::set_mode(Mode::Extend) {
            eprintln!("Bureau impossible à étendre : {}", error.message());
        }
        wait_until(|| display::mode().is_ok_and(|mode| mode == Some(Mode::Extend)));
        config::update(|config| {
            config.ipad_size = Some(size);
            config.prepared.clear();
        });
    }
    Ok(Some(screen))
}

/// Chooses a good resolution the first time the iPad is used in each mode.
/// Duplicating is left to Windows, since the PC must keep a suitable one.
fn prepare(name: &str, client: Client) -> anyhow::Result<()> {
    let Some(mode @ (Mode::Extend | Mode::SecondOnly)) = display::mode()? else {
        return Ok(());
    };
    if config::load().prepared.contains(&mode) {
        return Ok(());
    }
    // Only once, even when it fails: the settings of Windows remain available.
    config::update(|config| config.prepared.push(mode));
    display::fit_resolution(name, (client.width, client.height))?;
    display::set_scale(name, SCREEN_SCALE)
}

fn wait_until(ready: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while !ready() {
        if started.elapsed() > DISPLAY_TIMEOUT {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
    true
}

/// Returns `None` while Windows does not use the virtual screen.
fn find_monitor(selection: &Selection, has_screen: bool) -> anyhow::Result<Option<Monitor>> {
    let monitors = monitor::list()?;
    if !has_screen {
        return select(monitors, selection).map(Some);
    }
    let screens = display::screens()?;
    let screen = screens.into_iter().find(|screen| screen.on_ipad);
    Ok(screen.and_then(|screen| monitors.into_iter().find(|m| m.name == screen.name)))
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
