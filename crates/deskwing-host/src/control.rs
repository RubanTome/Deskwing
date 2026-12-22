//! Lets another program drive Deskwing through its standard streams.
//!
//! Each line is one JSON object. Output describes the state:
//!
//! - `{"type":"hello","version":"0.1.0"}`
//! - `{"type":"monitors","monitors":[{"name","left","top","width","height","primary"}]}`
//! - `{"type":"waiting","cause":"service_missing|no_device|app_closed|other","reason"}`
//! - `{"type":"paused"}`
//! - `{"type":"screen_off"}`
//! - `{"type":"started","monitor","width","height","fps"}`
//! - `{"type":"stats","fps","megabits","latency_ms"}`
//! - `{"type":"fatal","cause":"already_running|other","reason"}`
//!
//! Input changes settings, missing fields being left alone. A null monitor
//! means automatic: `{"monitor":"\\\\.\\DISPLAY2","fps":60,"megabits":30,"paused":false}`
//!
//! The process ends when its input closes, so it never outlives its parent.

use std::io::{self, BufRead, Write};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};

use crate::monitor::{self, Monitor};
use crate::service::{Cause, Selection, Service, Settings, Status};
use crate::session::Report;

const MONITOR_PERIOD: Duration = Duration::from_secs(1);

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Command {
    /// Outer `None` when absent, inner `None` when null.
    #[serde(deserialize_with = "present")]
    monitor: Option<Option<String>>,
    fps: Option<u32>,
    megabits: Option<u32>,
    paused: Option<bool>,
}

fn present<'de, D: Deserializer<'de>>(input: D) -> Result<Option<Option<String>>, D::Error> {
    Option::deserialize(input).map(Some)
}

impl Command {
    fn apply(self, settings: &mut Settings) {
        if let Some(monitor) = self.monitor {
            settings.selection = monitor.map_or(Selection::Auto, Selection::Name);
        }
        if let Some(fps) = self.fps {
            settings.fps = fps.clamp(1, 120);
        }
        if let Some(megabits) = self.megabits {
            settings.bitrate = megabits.clamp(1, 200) * 1_000_000;
        }
        if let Some(paused) = self.paused {
            settings.paused = paused;
        }
    }
}

/// Runs until the standard input closes.
pub fn run() {
    print(json!({"type": "hello", "version": env!("CARGO_PKG_VERSION")}));
    let service = Arc::new(Service::new(Settings::default()));
    thread::spawn({
        let service = service.clone();
        move || service.run(|status| print(describe_status(status)))
    });
    thread::spawn(|| {
        let mut last = Value::Null;
        loop {
            if let Ok(monitors) = monitor::list() {
                let current = describe_monitors(&monitors);
                if current != last {
                    print(current.clone());
                    last = current;
                }
            }
            thread::sleep(MONITOR_PERIOD);
        }
    });
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        match serde_json::from_str::<Command>(&line) {
            Ok(command) => service.configure(|settings| command.apply(settings)),
            Err(error) => eprintln!("commande ignorée : {error}"),
        }
    }
}

pub fn report_already_running() {
    print(json!({
        "type": "fatal",
        "cause": "already_running",
        "reason": "Deskwing est déjà lancé",
    }));
}

pub fn report_fatal(reason: &str) {
    print(json!({"type": "fatal", "cause": "other", "reason": reason}));
}

fn describe_monitors(monitors: &[Monitor]) -> Value {
    let monitors: Vec<_> = monitors
        .iter()
        .map(|monitor| {
            json!({
                "name": monitor.name,
                "left": monitor.bounds.left,
                "top": monitor.bounds.top,
                "width": monitor.bounds.width,
                "height": monitor.bounds.height,
                "primary": monitor.primary,
            })
        })
        .collect();
    json!({"type": "monitors", "monitors": monitors})
}

fn describe_status(status: Status) -> Value {
    match status {
        Status::Waiting { reason, cause } => {
            let cause = match cause {
                Cause::ServiceMissing => "service_missing",
                Cause::NoDevice => "no_device",
                Cause::AppClosed => "app_closed",
                Cause::Other => "other",
            };
            json!({"type": "waiting", "cause": cause, "reason": reason})
        }
        Status::Paused => json!({"type": "paused"}),
        Status::ScreenOff => json!({"type": "screen_off"}),
        Status::Session(Report::Started {
            monitor,
            width,
            height,
            fps,
        }) => json!({
            "type": "started",
            "monitor": monitor,
            "width": width,
            "height": height,
            "fps": fps,
        }),
        Status::Session(Report::Stats {
            fps,
            megabits,
            latency_ms,
        }) => json!({
            "type": "stats",
            "fps": fps,
            "megabits": megabits,
            "latency_ms": latency_ms,
        }),
    }
}

fn print(value: Value) {
    let line = to_ascii(&value.to_string());
    let mut output = io::stdout().lock();
    // A closed output means the parent is gone: the input closes as well.
    let _ = writeln!(output, "{line}").and_then(|()| output.flush());
}

/// Escapes everything but ASCII, so that no reader can get the encoding wrong
/// or cut a character in half.
fn to_ascii(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(line: &str, settings: &mut Settings) {
        serde_json::from_str::<Command>(line)
            .unwrap()
            .apply(settings);
    }

    #[test]
    fn commands_only_change_the_fields_they_name() {
        let mut settings = Settings::default();
        apply(r#"{"monitor":"\\\\.\\DISPLAY2","fps":30}"#, &mut settings);
        assert_eq!(settings.selection, Selection::Name(r"\\.\DISPLAY2".into()));
        apply(r#"{"megabits":5000,"paused":true}"#, &mut settings);
        assert_eq!(
            settings,
            Settings {
                selection: Selection::Name(r"\\.\DISPLAY2".into()),
                fps: 30,
                bitrate: 200_000_000,
                paused: true,
                connect: None,
            }
        );
        apply(r#"{"monitor":null}"#, &mut settings);
        assert_eq!(settings.selection, Selection::Auto);
        assert!(serde_json::from_str::<Command>(r#"{"unknown":1}"#).is_err());
    }

    #[test]
    fn output_is_ascii_and_keeps_its_meaning() {
        let value = json!({"reason": "écran « 🖥 »\n"});
        let line = to_ascii(&value.to_string());
        assert!(line.is_ascii() && !line.contains('\n'));
        assert_eq!(serde_json::from_str::<Value>(&line).unwrap(), value);
    }
}
