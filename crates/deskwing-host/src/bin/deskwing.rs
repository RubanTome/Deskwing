//! The application: an icon in the notification area, and no window.
//!
//! With `--control`, it shows nothing and is driven by another program instead:
//! see `deskwing_host::control`.

#![windows_subsystem = "windows"]

use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::Context;
use deskwing_host::control;
use deskwing_host::monitor::{self, Monitor};
use deskwing_host::service::{Cause, Selection, Service, Settings, Status};
use deskwing_host::session::Report;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MessageBoxW, SetTimer, TranslateMessage, MB_ICONERROR,
    MB_ICONINFORMATION, MB_SETFOREGROUND, MESSAGEBOX_STYLE, MSG, SW_SHOWNORMAL,
};

/// Passed when Windows starts the application, which then stays silent.
const BACKGROUND_FLAG: &str = "--background";
const CONTROL_FLAG: &str = "--control";
const REFRESH_PERIOD_MS: u32 = 500;
const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("Deskwing");
/// Longest tooltip Windows accepts, in UTF-16 units.
const MAX_TOOLTIP: usize = 127;

const WELCOME: &str = "Deskwing est lancé.\n\n\
    Son icône se trouve près de l'horloge, parfois derrière la petite flèche. \
    Clique dessus pour voir l'état de l'iPad, choisir l'écran ou quitter.";

fn main() {
    let flag = |name: &str| std::env::args().any(|arg| arg == name);
    let background = flag(BACKGROUND_FLAG);
    if flag(CONTROL_FLAG) {
        std::process::exit(run_controlled());
    }
    if let Err(error) = run(background) {
        show_message(
            &format!("Deskwing a rencontré un problème.\n\n{error:#}"),
            MB_ICONERROR,
        );
    }
}

/// Returns whether this is the only running copy. The mutex behind it is held
/// until the process exits.
fn claim_instance() -> windows::core::Result<bool> {
    unsafe {
        CreateMutexW(None, false, w!("Local\\Deskwing"))?;
        Ok(GetLastError() != ERROR_ALREADY_EXISTS)
    }
}

fn run_controlled() -> i32 {
    let ready = claim_instance().and_then(|alone| unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        RoInitialize(RO_INIT_MULTITHREADED)?;
        Ok(alone)
    });
    match ready {
        Ok(true) => {
            control::run();
            0
        }
        Ok(false) => {
            control::report_already_running();
            1
        }
        Err(error) => {
            control::report_fatal(&error.message());
            1
        }
    }
}

fn run(background: bool) -> anyhow::Result<()> {
    if !claim_instance()? {
        if !background {
            show_message(WELCOME, MB_ICONINFORMATION);
        }
        return Ok(());
    }
    // Without this, Windows reports scaled coordinates instead of pixels.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };

    let service = Arc::new(Service::new(Settings::default()));
    let status = Arc::new(Mutex::new(Status::Waiting {
        reason: "démarrage".into(),
        cause: Cause::Other,
    }));
    thread::spawn({
        let (service, status) = (service.clone(), status.clone());
        move || {
            // Failure would surface as a capture error in the status.
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            service.run(|new| {
                if !matches!(new, Status::Session(Report::Stats { .. })) {
                    *status.lock().unwrap() = new;
                }
            })
        }
    });

    let mut tray = Tray::new(service, status)?;
    if !background {
        // On its own thread, so that the icon works while the message is open.
        thread::spawn(|| show_message(WELCOME, MB_ICONINFORMATION));
    }

    unsafe {
        SetTimer(None, 0, REFRESH_PERIOD_MS, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
            while let Ok(event) = MenuEvent::receiver().try_recv() {
                if tray.handle(&event) {
                    return Ok(());
                }
            }
            tray.refresh()?;
        }
    }
    Ok(())
}

struct Tray {
    service: Arc<Service>,
    status: Arc<Mutex<Status>>,
    shown: Option<Status>,
    monitors: Vec<Monitor>,

    icon: TrayIcon,
    status_item: MenuItem,
    install_item: MenuItem,
    monitor_menu: Submenu,
    /// Entries of `monitor_menu` and what each one selects.
    choices: Vec<(CheckMenuItem, Selection)>,
    display_item: MenuItem,
    startup_item: CheckMenuItem,
    quit_item: MenuItem,
}

impl Tray {
    fn new(service: Arc<Service>, status: Arc<Mutex<Status>>) -> anyhow::Result<Self> {
        let status_item = MenuItem::new("Démarrage…", false, None);
        let install_item = MenuItem::new("Installer iTunes (service USB d'Apple)…", false, None);
        let monitor_menu = Submenu::new("Écran à afficher sur l'iPad", true);
        let display_item = MenuItem::new("Paramètres d'affichage de Windows…", true, None);
        let startup_item =
            CheckMenuItem::new("Démarrer avec Windows", true, startup::enabled(), None);
        let quit_item = MenuItem::new("Quitter", true, None);
        let menu = Menu::with_items(&[
            &status_item,
            &install_item,
            &PredefinedMenuItem::separator(),
            &monitor_menu,
            &display_item,
            &startup_item,
            &PredefinedMenuItem::separator(),
            &quit_item,
        ])?;
        let icon = TrayIconBuilder::new()
            .with_icon(Icon::from_resource(1, None)?)
            .with_tooltip("Deskwing")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(true)
            .build()
            .context("icône de notification impossible à créer")?;
        let mut tray = Self {
            service,
            status,
            shown: None,
            monitors: Vec::new(),
            icon,
            status_item,
            install_item,
            monitor_menu,
            choices: Vec::new(),
            display_item,
            startup_item,
            quit_item,
        };
        tray.refresh()?;
        Ok(tray)
    }

    /// Updates what changed since the last call.
    fn refresh(&mut self) -> anyhow::Result<()> {
        let status = self.status.lock().unwrap().clone();
        if self.shown.as_ref() != Some(&status) {
            let (text, service_missing) = match &status {
                Status::Session(Report::Started {
                    width, height, fps, ..
                }) => (format!("Connecté en {width}×{height} à {fps} fps"), false),
                Status::Session(Report::Stats { .. }) | Status::Paused => return Ok(()),
                Status::ScreenOff => ("L'écran de l'iPad est désactivé dans Windows".into(), false),
                Status::Waiting {
                    cause: Cause::ServiceMissing,
                    ..
                } => ("En attente : iTunes n'est pas installé".into(), true),
                Status::Waiting { reason, .. } => (format!("En attente : {reason}"), false),
            };
            self.status_item.set_text(&text);
            self.install_item.set_enabled(service_missing);
            self.icon
                .set_tooltip(Some(truncate(&format!("Deskwing\n{text}"), MAX_TOOLTIP)))?;
            self.shown = Some(status);
        }

        let monitors = monitor::list()?;
        let describe = |monitors: &[Monitor]| -> Vec<_> {
            monitors
                .iter()
                .map(|m| (m.name.clone(), m.bounds, m.primary))
                .collect()
        };
        if self.choices.is_empty() || describe(&monitors) != describe(&self.monitors) {
            self.monitors = monitors;
            self.rebuild_choices()?;
        }
        Ok(())
    }

    fn rebuild_choices(&mut self) -> anyhow::Result<()> {
        for (item, _) in self.choices.drain(..) {
            self.monitor_menu.remove(&item)?;
        }
        let mut entries = vec![("Automatique (écran secondaire)".into(), Selection::Auto)];
        for (index, monitor) in self.monitors.iter().enumerate() {
            let label = format!(
                "Écran {} : {}×{}{}",
                index + 1,
                monitor.bounds.width,
                monitor.bounds.height,
                if monitor.primary { ", principal" } else { "" }
            );
            entries.push((label, Selection::Name(monitor.name.clone())));
        }
        let current = self.service.settings().selection;
        for (label, selection) in entries {
            let item = CheckMenuItem::new(label, true, selection == current, None);
            self.monitor_menu.append(&item)?;
            self.choices.push((item, selection));
        }
        Ok(())
    }

    /// Returns whether the application must quit.
    fn handle(&mut self, event: &MenuEvent) -> bool {
        if event.id == self.quit_item.id() {
            return true;
        } else if event.id == self.install_item.id() {
            open(w!("https://www.apple.com/itunes/download/win64"));
        } else if event.id == self.display_item.id() {
            open(w!("ms-settings:display"));
        } else if event.id == self.startup_item.id() {
            if let Err(error) = startup::set(self.startup_item.is_checked()) {
                show_message(
                    &format!("Réglage impossible à enregistrer : {error:#}"),
                    MB_ICONERROR,
                );
            }
            self.startup_item.set_checked(startup::enabled());
        } else if let Some((_, selection)) =
            self.choices.iter().find(|(item, _)| event.id == item.id())
        {
            self.service
                .configure(|settings| settings.selection = selection.clone());
            for (item, other) in &self.choices {
                item.set_checked(other == selection);
            }
        }
        false
    }
}

/// Entry in the list of programs Windows starts for this user.
mod startup {
    use super::*;

    pub fn enabled() -> bool {
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                RUN_VALUE,
                RRF_RT_REG_SZ,
                None,
                None,
                None,
            ) == ERROR_SUCCESS
        }
    }

    pub fn set(enabled: bool) -> anyhow::Result<()> {
        if !enabled {
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE).ok()? };
            return Ok(());
        }
        let program = std::env::current_exe()?;
        let command = HSTRING::from(format!("\"{}\" {BACKGROUND_FLAG}", program.display()));
        // The size includes the final zero, which `HSTRING` provides.
        let size = (command.len() + 1) * size_of::<u16>();
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                RUN_VALUE,
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                size as u32,
            )
            .ok()?
        };
        Ok(())
    }
}

fn open(target: PCWSTR) {
    unsafe { ShellExecuteW(None, w!("open"), target, None, None, SW_SHOWNORMAL) };
}

fn show_message(text: &str, icon: MESSAGEBOX_STYLE) {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            w!("Deskwing"),
            icon | MB_SETFOREGROUND,
        )
    };
}

/// Shortens a text to a number of UTF-16 units.
fn truncate(text: &str, max: usize) -> String {
    let mut units = 0;
    text.chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= max
        })
        .collect()
}
