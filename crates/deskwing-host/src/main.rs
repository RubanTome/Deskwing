use std::convert::Infallible;
use std::net::{SocketAddr, TcpStream};
use std::thread;
use std::time::Duration;

use anyhow::{bail, Context};
use clap::{Args, Parser, Subcommand};
use deskwing_host::monitor::{self, Monitor};
use deskwing_host::{session, usbmux};
use deskwing_protocol::DEVICE_PORT;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

const RETRY_DELAY: Duration = Duration::from_secs(1);

/// Utilise un iPad comme deuxième écran tactile, par USB.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Diffuse un écran vers l'iPad et se reconnecte automatiquement
    Start(StartArgs),
    /// Liste les écrans de Windows
    Monitors,
    /// Liste les iPad et iPhone branchés en USB
    Devices,
}

#[derive(Args)]
struct StartArgs {
    /// Numéro de l'écran (voir `monitors`) ; par défaut le premier écran secondaire
    #[arg(long)]
    monitor: Option<usize>,
    /// Images par seconde
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u32).range(1..=120))]
    fps: u32,
    /// Débit vidéo en Mbit/s
    #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u32).range(1..=200))]
    bitrate: u32,
    /// Affiche régulièrement les fps, le débit et la latence
    #[arg(long)]
    stats: bool,
    /// Se connecte à cette adresse au lieu de passer par l'USB (développement)
    #[arg(long, value_name = "IP:PORT")]
    connect: Option<SocketAddr>,
}

fn main() -> anyhow::Result<()> {
    unsafe {
        // Without this, Windows reports scaled coordinates instead of pixels.
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    match Cli::parse().command {
        Command::Start(args) => start(&args),
        Command::Monitors => list_monitors(),
        Command::Devices => list_devices(),
    }
}

fn start(args: &StartArgs) -> ! {
    let mut last_status = String::new();
    loop {
        let Err(error) = run_session(args);
        // The same problem usually repeats until the user acts on it.
        let status = format!("{error:#}");
        if status != last_status {
            println!("En attente : {status}");
            last_status = status;
        }
        thread::sleep(RETRY_DELAY);
    }
}

fn run_session(args: &StartArgs) -> anyhow::Result<Infallible> {
    let stream = match args.connect {
        Some(addr) => TcpStream::connect_timeout(&addr, Duration::from_secs(3))
            .with_context(|| format!("connexion à {addr} impossible"))?,
        None => connect_usb()?,
    };
    let monitor = select_monitor(monitor::list()?, args.monitor)?;
    session::run(
        stream,
        &monitor,
        session::Options {
            fps: args.fps,
            bitrate: args.bitrate * 1_000_000,
            stats: args.stats,
        },
    )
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

fn select_monitor(monitors: Vec<Monitor>, number: Option<usize>) -> anyhow::Result<Monitor> {
    let index = match number {
        Some(number) => number.checked_sub(1),
        None => Some(monitors.iter().position(|m| !m.primary).unwrap_or(0)),
    };
    index
        .and_then(|index| monitors.into_iter().nth(index))
        .context("écran introuvable, voir `deskwing monitors`")
}

fn list_monitors() -> anyhow::Result<()> {
    for (index, monitor) in monitor::list()?.iter().enumerate() {
        let bounds = monitor.bounds;
        println!(
            "{}. {} : {}×{} en ({}, {}){}",
            index + 1,
            monitor.name,
            bounds.width,
            bounds.height,
            bounds.left,
            bounds.top,
            if monitor.primary { ", principal" } else { "" }
        );
    }
    Ok(())
}

fn list_devices() -> anyhow::Result<()> {
    let devices = usbmux::list_devices()?;
    if devices.is_empty() {
        println!("Aucun appareil branché.");
    }
    for device in devices {
        println!("{}", device.serial);
    }
    Ok(())
}
