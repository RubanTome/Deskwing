//! What the window shows, and what it can ask for, as JSON.

use serde::{Deserialize, Serialize};

use crate::config::Quality;
use crate::display::{self, Mode, Screen, Side};
use crate::service::{Cause, Status};
use crate::session::Report;
use crate::virtual_display;

pub const PAGE: &str = include_str!("../ui/index.html");

/// Everything on screen. The page is drawn again from it at each change.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct State {
    pub version: &'static str,
    pub status: StatusView,
    pub stats: Option<Stats>,
    pub display: Display,
    pub quality: Quality,
    pub startup: bool,
    pub update: Option<UpdateView>,
    pub ipad_update: Option<IpadUpdateView>,
    pub check: Check,
    /// Result of the last request, when it failed.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StatusView {
    Starting,
    ServiceMissing,
    NoDevice,
    AppClosed,
    Retrying { reason: String },
    Paused,
    ScreenOff,
    Connected { width: u32, height: u32 },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Stats {
    pub fps: f64,
    pub megabits: f64,
    pub latency_ms: f64,
}

/// A newer version, ready to be installed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpdateView {
    pub version: String,
    pub installing: bool,
}

/// A newer version of the iPad app, which Sideloadly installs from this PC.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IpadUpdateView {
    pub version: String,
    /// Whether Sideloadly is there.
    pub sideloadly: bool,
    pub step: Step,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Available,
    Downloading,
    /// Sideloadly is open, and waits for the person.
    Opened,
}

/// The last search for updates the person asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    Idle,
    Checking,
    UpToDate,
    Failed,
}

/// How Windows arranges the monitors.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Display {
    pub driver: bool,
    /// Whether the screen of the iPad exists, used or not.
    pub plugged: bool,
    pub mode: Option<Mode>,
    pub side: Option<Side>,
    pub screens: Vec<ScreenView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScreenView {
    /// The main screen is number 1.
    number: usize,
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    on_pc: bool,
    on_ipad: bool,
}

impl Display {
    pub fn read() -> windows::core::Result<Self> {
        let screens = display::screens()?;
        Ok(Self {
            driver: virtual_display::driver_installed(),
            plugged: display::is_plugged(),
            mode: display::mode()?,
            side: display::ipad_side(&screens),
            screens: number(screens),
        })
    }
}

fn number(mut screens: Vec<Screen>) -> Vec<ScreenView> {
    screens.sort_by_key(|screen| (!screen.primary(), screen.bounds.left, screen.bounds.top));
    screens
        .iter()
        .enumerate()
        .map(|(index, screen)| ScreenView {
            number: index + 1,
            left: screen.bounds.left,
            top: screen.bounds.top,
            width: screen.bounds.width,
            height: screen.bounds.height,
            on_pc: screen.on_pc,
            on_ipad: screen.on_ipad,
        })
        .collect()
}

impl StatusView {
    /// Returns `None` for reports that do not change the status.
    pub fn new(status: &Status) -> Option<Self> {
        Some(match status {
            Status::Waiting { cause, reason } => match cause {
                Cause::ServiceMissing => Self::ServiceMissing,
                Cause::NoDevice => Self::NoDevice,
                Cause::AppClosed => Self::AppClosed,
                Cause::Other => Self::Retrying {
                    reason: reason.clone(),
                },
            },
            Status::Paused => Self::Paused,
            Status::ScreenOff => Self::ScreenOff,
            Status::Session(Report::Started { width, height, .. }) => Self::Connected {
                width: *width,
                height: *height,
            },
            Status::Session(
                Report::Stats { .. } | Report::AppVersion(_) | Report::UpdateRequested,
            ) => return None,
        })
    }

    /// Short text for the notification area.
    pub fn summary(&self) -> &'static str {
        match self {
            Self::Starting => "Démarrage…",
            Self::ServiceMissing => "iTunes n'est pas installé",
            Self::NoDevice => "En attente de l'iPad",
            Self::AppClosed => "Ouvre Deskwing sur l'iPad",
            Self::Retrying { .. } => "Reconnexion…",
            Self::Paused => "En pause",
            Self::ScreenOff => "Écran de l'iPad désactivé dans Windows",
            Self::Connected { .. } => "iPad connecté",
        }
    }
}

/// What the page asks for.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Request {
    /// The page has loaded and needs the state.
    Ready,
    Mode {
        mode: Mode,
    },
    Place {
        side: Side,
    },
    Primary {
        ipad: bool,
    },
    Quality {
        quality: Quality,
    },
    Pause {
        paused: bool,
    },
    Startup {
        enabled: bool,
    },
    Open {
        page: Page,
    },
    Update,
    UpdateIpad,
    CheckUpdates,
}

/// The only places the page may open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Page {
    DisplaySettings,
    Itunes,
    Guide,
    Sideloadly,
}

impl Page {
    pub fn address(self) -> &'static str {
        match self {
            Self::DisplaySettings => "ms-settings:display",
            Self::Itunes => "https://www.apple.com/itunes/download/win64",
            Self::Guide => "https://github.com/RubanTome/Deskwing/blob/main/docs/installation.md",
            Self::Sideloadly => "https://sideloadly.io",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::Bounds;

    #[test]
    fn the_main_screen_is_number_one() {
        let screen = |left, on_ipad: bool| Screen {
            name: String::new(),
            bounds: Bounds {
                left,
                top: 0,
                width: 1000,
                height: 1000,
            },
            on_pc: !on_ipad,
            on_ipad,
        };
        let screens = number(vec![
            screen(-1000, false),
            screen(1000, false),
            screen(0, true),
        ]);
        let order: Vec<_> = screens.iter().map(|s| (s.number, s.left)).collect();
        assert_eq!(order, [(1, 0), (2, -1000), (3, 1000)]);
        assert!(screens[0].on_ipad);
    }

    #[test]
    fn understands_the_requests_of_the_page() {
        let parse = |text| serde_json::from_str::<Request>(text).ok();
        assert_eq!(
            parse(r#"{"do":"mode","mode":"second_only"}"#),
            Some(Request::Mode {
                mode: Mode::SecondOnly
            })
        );
        assert_eq!(
            parse(r#"{"do":"place","side":"above"}"#),
            Some(Request::Place { side: Side::Above })
        );
        assert_eq!(parse(r#"{"do":"open","page":"file:///C:/"}"#), None);
    }
}
