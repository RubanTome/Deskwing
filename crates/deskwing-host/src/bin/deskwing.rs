//! The application: a window, and an icon in the notification area that keeps
//! it running once the window is closed.

#![windows_subsystem = "windows"]

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::Context;
use deskwing_host::service::{Service, Settings, Status};
use deskwing_host::session::Report;
use deskwing_host::ui::{
    self, Check, Display, IpadUpdateView, Request, State, Stats, StatusView, Step, UpdateView,
};
use deskwing_host::update::{self, Latest, Update};
use deskwing_host::{config, display, startup};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{
    ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget,
};
use tao::platform::windows::IconExtWindows;
use tao::window::{Icon as WindowIcon, Window, WindowBuilder};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE,
    INFINITE,
};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, MessageBoxW, ASFW_ANY, MB_ICONERROR, MB_ICONINFORMATION,
    MB_SETFOREGROUND, MESSAGEBOX_STYLE, SW_SHOWNORMAL,
};
use wry::{WebContext, WebView, WebViewBuilder};

/// Development builds run next to the installed application.
const INSTANCE: PCWSTR = if cfg!(debug_assertions) {
    w!("Local\\Deskwing.Dev")
} else {
    w!("Local\\Deskwing")
};
/// Signalled when the application is started again, to bring the window back.
const SHOW_EVENT: PCWSTR = if cfg!(debug_assertions) {
    w!("Local\\Deskwing.Dev.Show")
} else {
    w!("Local\\Deskwing.Show")
};
/// In development builds, address of a simulated iPad.
const CONNECT_VARIABLE: &str = "DESKWING_CONNECT";
const DISPLAY_PERIOD: Duration = Duration::from_millis(500);
const UPDATE_PERIOD: Duration = Duration::from_secs(6 * 60 * 60);
/// After a failure, usually because the computer is offline.
const UPDATE_RETRY: Duration = Duration::from_secs(10 * 60);

enum Action {
    Show,
    Status(Status),
    Display(Display),
    Request(Request),
    Checked(Result<Latest, String>),
    UpdateFailed(String),
    IpadUpdateOpened(Result<(), String>),
    Failed(String),
    Menu(MenuEvent),
}

fn main() {
    let background = std::env::args().any(|arg| arg == startup::BACKGROUND_FLAG);
    if let Err(error) = run(background) {
        show_message(
            &format!("Deskwing a rencontré un problème.\n\n{error:#}"),
            MB_ICONERROR,
        );
    }
}

fn run(background: bool) -> anyhow::Result<()> {
    if !claim_instance()? {
        if !background && !wake_other_instance() {
            show_message(
                "Une ancienne version de Deskwing est encore ouverte. \
                 Quitte-la, puis relance Deskwing.",
                MB_ICONINFORMATION,
            );
        }
        return Ok(());
    }

    let event_loop: EventLoop<Action> = EventLoopBuilder::with_user_event().build();
    let proxy = event_loop.create_proxy();
    listen_for_other_instances(proxy.clone())?;
    let service = start_service(proxy.clone());
    watch_displays(proxy.clone());
    watch_updates(proxy.clone());
    forward_tray_events(&proxy);

    let mut app = App::new(service, proxy)?;
    event_loop.run(move |event, target, flow| {
        *flow = ControlFlow::Wait;
        let result = match event {
            Event::NewEvents(StartCause::Init) if !background => app.show_window(target),
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                // The page would use memory for nothing in the background.
                app.window = None;
                Ok(())
            }
            Event::UserEvent(Action::Show) => app.show_window(target),
            Event::UserEvent(Action::Menu(event)) if event.id == app.tray.quit.id() => {
                *flow = ControlFlow::Exit;
                Ok(())
            }
            Event::UserEvent(action) => app.handle(action, target),
            _ => Ok(()),
        };
        if let Err(error) = result {
            show_message(&format!("{error:#}"), MB_ICONERROR);
        }
    });
}

/// Returns whether this is the only running copy. The mutex behind it is held
/// until the process exits.
fn claim_instance() -> windows::core::Result<bool> {
    unsafe {
        CreateMutexW(None, false, INSTANCE)?;
        Ok(GetLastError() != ERROR_ALREADY_EXISTS)
    }
}

fn wake_other_instance() -> bool {
    unsafe {
        // Otherwise Windows only makes the other window blink in the taskbar.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        OpenEventW(EVENT_MODIFY_STATE, false, SHOW_EVENT)
            .and_then(|event| SetEvent(event))
            .is_ok()
    }
}

fn listen_for_other_instances(proxy: EventLoopProxy<Action>) -> windows::core::Result<()> {
    let event = unsafe { CreateEventW(None, false, false, SHOW_EVENT)? }.0 as isize;
    thread::spawn(move || loop {
        unsafe { WaitForSingleObject(HANDLE(event as *mut _), INFINITE) };
        if proxy.send_event(Action::Show).is_err() {
            return;
        }
    });
    Ok(())
}

fn start_service(proxy: EventLoopProxy<Action>) -> Arc<Service> {
    let (fps, bitrate) = config::load().quality.values();
    let connect = std::env::var(CONNECT_VARIABLE)
        .ok()
        .filter(|_| cfg!(debug_assertions))
        .and_then(|address| address.parse().ok());
    let service = Arc::new(Service::new(Settings {
        fps,
        bitrate,
        connect,
        ..Settings::default()
    }));
    thread::spawn({
        let service = service.clone();
        move || {
            // Failure would surface as a capture error in the status.
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            service.run(|status| {
                let _ = proxy.send_event(Action::Status(status));
            })
        }
    });
    service
}

/// Follows changes made with Win+P or the settings of Windows.
fn watch_displays(proxy: EventLoopProxy<Action>) {
    thread::spawn(move || {
        let mut last = None;
        loop {
            // Errors happen while Windows is switching: look again.
            if let Ok(display) = Display::read() {
                if last.as_ref() != Some(&display) {
                    last = Some(display.clone());
                    if proxy.send_event(Action::Display(display)).is_err() {
                        return;
                    }
                }
            }
            thread::sleep(DISPLAY_PERIOD);
        }
    });
}

fn watch_updates(proxy: EventLoopProxy<Action>) {
    thread::spawn(move || loop {
        match update::check() {
            Ok(latest) => {
                if proxy.send_event(Action::Checked(Ok(latest))).is_err() {
                    return;
                }
                thread::sleep(UPDATE_PERIOD);
            }
            Err(error) => {
                eprintln!("Mises à jour impossibles à chercher : {error:#}");
                thread::sleep(UPDATE_RETRY);
            }
        }
    });
}

fn forward_tray_events(proxy: &EventLoopProxy<Action>) {
    let menu = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = menu.send_event(Action::Menu(event));
    })));
    let icon = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = icon.send_event(Action::Show);
        }
    }));
}

struct App {
    service: Arc<Service>,
    proxy: EventLoopProxy<Action>,
    state: State,
    update: Option<Update>,
    latest_ipad: Option<Update>,
    /// Version of the app on the iPad, once it has been connected.
    ipad_version: Option<String>,
    /// The iPad asked for its update before it was known here.
    ipad_waits: bool,
    tray: Tray,
    window: Option<AppWindow>,
}

impl App {
    fn new(service: Arc<Service>, proxy: EventLoopProxy<Action>) -> anyhow::Result<Self> {
        Ok(Self {
            service,
            proxy,
            state: State {
                version: env!("CARGO_PKG_VERSION"),
                status: StatusView::Starting,
                stats: None,
                display: Display::default(),
                quality: config::load().quality,
                startup: startup::enabled(),
                update: None,
                ipad_update: None,
                check: Check::Idle,
                error: None,
            },
            update: None,
            latest_ipad: None,
            ipad_version: None,
            ipad_waits: false,
            tray: Tray::new()?,
            window: None,
        })
    }

    fn show_window(&mut self, target: &EventLoopWindowTarget<Action>) -> anyhow::Result<()> {
        if self.window.is_none() {
            self.window = Some(AppWindow::open(target, self.proxy.clone())?);
            // Sideloadly may have been installed since.
            self.compare_ipad();
        }
        if let Some(AppWindow { window, .. }) = &self.window {
            window.set_minimized(false);
            window.set_focus();
        }
        Ok(())
    }

    fn handle(
        &mut self,
        action: Action,
        target: &EventLoopWindowTarget<Action>,
    ) -> anyhow::Result<()> {
        match action {
            Action::Status(Status::Session(Report::Stats {
                fps,
                megabits,
                latency_ms,
            })) => {
                self.state.stats = Some(Stats {
                    fps,
                    megabits,
                    latency_ms,
                });
                if self.ipad_version.is_none() {
                    // Before 0.3.0, the app did not tell its version.
                    self.ipad_version = Some("0".into());
                    self.compare_ipad();
                }
            }
            Action::Status(Status::Session(Report::AppVersion(version))) => {
                self.ipad_version = Some(version);
                self.compare_ipad();
            }
            Action::Status(Status::Session(Report::UpdateRequested)) => {
                self.show_window(target)?;
                if self.state.ipad_update.is_some() {
                    self.update_ipad();
                } else {
                    self.ipad_waits = true;
                    self.check_updates();
                }
            }
            Action::Status(status) => {
                if let Some(view) = StatusView::new(&status) {
                    self.state.status = view;
                    self.state.stats = None;
                }
            }
            Action::Display(display) => self.state.display = display,
            Action::Checked(Ok(latest)) => self.compare(latest)?,
            Action::Checked(Err(error)) => {
                eprintln!("Mises à jour impossibles à chercher : {error}");
                self.state.check = Check::Failed;
                self.ipad_waits = false;
            }
            Action::IpadUpdateOpened(result) => {
                if let Some(view) = &mut self.state.ipad_update {
                    view.step = match result {
                        Ok(()) => Step::Opened,
                        Err(_) => Step::Available,
                    };
                }
                if let Err(error) = result {
                    self.state.error = Some(error);
                }
            }
            Action::UpdateFailed(error) => {
                if let Some(view) = &mut self.state.update {
                    view.installing = false;
                }
                self.state.error = Some(error);
            }
            Action::Failed(error) => self.state.error = Some(error),
            Action::Request(request) => {
                self.state.error = None;
                self.answer(request);
            }
            Action::Menu(event) if event.id == self.tray.open.id() => self.show_window(target)?,
            Action::Menu(event) if event.id == self.tray.pause.id() => {
                self.pause(self.tray.pause.is_checked())
            }
            Action::Menu(event) if event.id == self.tray.update.id() => {
                // The window tells how it goes.
                self.show_window(target)?;
                self.install_update();
            }
            Action::Menu(_) | Action::Show => {}
        }
        self.tray.update(&self.state.status)?;
        if let Some(window) = &self.window {
            window.render(&self.state)?;
        }
        Ok(())
    }

    fn answer(&mut self, request: Request) {
        match request {
            Request::Ready => {}
            Request::Mode { mode } => self.arrange(move || Ok(display::set_mode(mode)?)),
            Request::Place { side } => self.arrange(move || display::place(side)),
            Request::Primary { ipad } => self.arrange(move || display::set_primary(ipad)),
            Request::Quality { quality } => {
                self.state.quality = quality;
                config::update(|config| config.quality = quality);
                let (fps, bitrate) = quality.values();
                self.service.configure(|settings| {
                    settings.fps = fps;
                    settings.bitrate = bitrate;
                });
            }
            Request::Pause { paused } => self.pause(paused),
            Request::Startup { enabled } => {
                if let Err(error) = startup::set(enabled) {
                    self.state.error = Some(format!("Réglage impossible : {error:#}"));
                }
                self.state.startup = startup::enabled();
            }
            Request::Open { page } => open(page.address()),
            Request::Update => self.install_update(),
            Request::UpdateIpad => self.update_ipad(),
            Request::CheckUpdates => self.check_updates(),
        }
    }

    fn check_updates(&mut self) {
        if self.state.check == Check::Checking {
            return;
        }
        self.state.check = Check::Checking;
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let result = update::check().map_err(|error| format!("{error:#}"));
            let _ = proxy.send_event(Action::Checked(result));
        });
    }

    fn compare(&mut self, latest: Latest) -> anyhow::Result<()> {
        self.state.check = match latest.pc {
            Some(_) => Check::Idle,
            None => Check::UpToDate,
        };
        // Nothing may change under an installation that has started.
        let installing = self.state.update.as_ref().is_some_and(|u| u.installing);
        if let (Some(update), false) = (latest.pc, installing) {
            self.tray
                .offer_update(&update.version, self.update.is_none())?;
            self.state.update = Some(UpdateView {
                version: update.version.clone(),
                installing: false,
            });
            self.update = Some(update);
        }
        self.latest_ipad = latest.ipad;
        self.compare_ipad();
        if std::mem::take(&mut self.ipad_waits) {
            self.update_ipad();
        }
        Ok(())
    }

    /// Offers the iPad app when the one on the iPad is older.
    fn compare_ipad(&mut self) {
        let step = self.state.ipad_update.take().map(|view| view.step);
        let (Some(current), Some(latest)) = (&self.ipad_version, &self.latest_ipad) else {
            return;
        };
        if update::is_newer(&latest.version, current) {
            self.state.ipad_update = Some(IpadUpdateView {
                version: latest.version.clone(),
                sideloadly: update::sideloadly().is_some(),
                step: step.unwrap_or(Step::Available),
            });
        }
    }

    fn update_ipad(&mut self) {
        let (Some(update), Some(view)) = (self.latest_ipad.clone(), &mut self.state.ipad_update)
        else {
            return;
        };
        view.sideloadly = update::sideloadly().is_some();
        if !view.sideloadly || view.step == Step::Downloading {
            return;
        }
        view.step = Step::Downloading;
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let result = update
                .open_in_sideloadly()
                .map_err(|error| format!("L'app iPad n'a pas pu être préparée : {error:#}"));
            let _ = proxy.send_event(Action::IpadUpdateOpened(result));
        });
    }

    fn install_update(&mut self) {
        let (Some(update), Some(view)) = (self.update.clone(), &mut self.state.update) else {
            return;
        };
        if view.installing {
            return;
        }
        view.installing = true;
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            if let Err(error) = update.install() {
                let error = format!("La mise à jour n'a pas abouti : {error:#}");
                let _ = proxy.send_event(Action::UpdateFailed(error));
            }
        });
    }

    fn pause(&self, paused: bool) {
        self.service.configure(|settings| settings.paused = paused);
    }

    /// Windows can take seconds to switch, during which the window must live.
    fn arrange(&self, change: impl FnOnce() -> anyhow::Result<()> + Send + 'static) {
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            if let Err(error) = change() {
                let _ = proxy.send_event(Action::Failed(format!("{error:#}")));
            }
        });
    }
}

struct AppWindow {
    // Before the window, which must outlive it.
    page: WebView,
    window: Window,
    _context: WebContext,
}

impl AppWindow {
    fn open(
        target: &EventLoopWindowTarget<Action>,
        proxy: EventLoopProxy<Action>,
    ) -> anyhow::Result<Self> {
        let window = WindowBuilder::new()
            .with_title("Deskwing")
            .with_inner_size(LogicalSize::new(1000, 780))
            .with_min_inner_size(LogicalSize::new(420, 480))
            .with_window_icon(WindowIcon::from_resource(1, None).ok())
            .build(target)?;
        // By default, next to the program, where writing is not allowed.
        let data = std::env::var_os("LOCALAPPDATA")
            .map(|folder| PathBuf::from(folder).join("Deskwing/WebView"));
        let mut context = WebContext::new(data);
        let page = WebViewBuilder::new_with_web_context(&mut context)
            .with_html(ui::PAGE)
            .with_ipc_handler(move |message| match serde_json::from_str(message.body()) {
                Ok(request) => drop(proxy.send_event(Action::Request(request))),
                Err(error) => eprintln!("demande ignorée : {error}"),
            })
            .build(&window)
            .context("fenêtre impossible à afficher : Microsoft Edge WebView2 est nécessaire")?;
        Ok(Self {
            page,
            window,
            _context: context,
        })
    }

    fn render(&self, state: &State) -> anyhow::Result<()> {
        let state = serde_json::to_string(state)?;
        // Before the page has loaded, there is nothing to draw on.
        self.page
            .evaluate_script(&format!("window.render?.({state})"))?;
        Ok(())
    }
}

struct Tray {
    icon: TrayIcon,
    menu: Menu,
    update: MenuItem,
    status: MenuItem,
    open: MenuItem,
    pause: CheckMenuItem,
    quit: MenuItem,
}

impl Tray {
    fn new() -> anyhow::Result<Self> {
        let status = MenuItem::new("Démarrage…", false, None);
        let open = MenuItem::new("Ouvrir Deskwing", true, None);
        let pause = CheckMenuItem::new("En pause", true, false, None);
        let quit = MenuItem::new("Quitter", true, None);
        let update = MenuItem::new("Mettre à jour", true, None);
        let menu = Menu::with_items(&[
            &status,
            &PredefinedMenuItem::separator(),
            &open,
            &pause,
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;
        let icon = TrayIconBuilder::new()
            .with_icon(Icon::from_resource(1, None)?)
            .with_tooltip("Deskwing")
            .with_menu(Box::new(menu.clone()))
            .with_menu_on_left_click(false)
            .build()
            .context("icône de notification impossible à créer")?;
        Ok(Self {
            icon,
            menu,
            update,
            status,
            open,
            pause,
            quit,
        })
    }

    /// Shows the update in the menu, under the status.
    fn offer_update(&self, version: &str, first: bool) -> anyhow::Result<()> {
        self.update
            .set_text(format!("Installer la version {version}"));
        if first {
            self.menu.insert(&self.update, 1)?;
        }
        Ok(())
    }

    fn update(&self, status: &StatusView) -> anyhow::Result<()> {
        let text = status.summary();
        if self.status.text() != text {
            self.status.set_text(text);
            self.icon.set_tooltip(Some(format!("Deskwing\n{text}")))?;
        }
        self.pause.set_checked(*status == StatusView::Paused);
        Ok(())
    }
}

fn open(address: &str) {
    let address = HSTRING::from(address);
    unsafe { ShellExecuteW(None, w!("open"), &address, None, None, SW_SHOWNORMAL) };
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
