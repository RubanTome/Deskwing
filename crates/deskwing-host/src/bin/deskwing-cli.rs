//! Command line version, for development and troubleshooting.

use std::net::SocketAddr;

use clap::{Args, Parser, Subcommand, ValueEnum};
use deskwing_host::service::{Selection, Service, Settings, Status};
use deskwing_host::session::Report;
use deskwing_host::{display, monitor, usbmux};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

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
    /// Choisit comment Windows utilise les écrans, comme Win+P
    Mode { mode: ModeArg },
    /// Place l'écran de l'iPad par rapport aux autres
    Place { side: SideArg },
    /// Choisit l'écran principal de Windows
    Main { screen: MainArg },
}

#[derive(Clone, Copy, ValueEnum)]
enum ModeArg {
    Pc,
    Duplicate,
    Extend,
    Second,
}

#[derive(Clone, Copy, ValueEnum)]
enum SideArg {
    Left,
    Right,
    Above,
    Below,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum MainArg {
    Pc,
    Ipad,
}

#[derive(Args)]
struct StartArgs {
    /// Numéro de l'écran (voir `monitors`) ; par défaut l'écran virtuel de l'iPad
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
        Command::Start(args) => start(args),
        Command::Monitors => list_monitors(),
        Command::Devices => list_devices(),
        Command::Mode { mode } => Ok(display::set_mode(match mode {
            ModeArg::Pc => display::Mode::PcOnly,
            ModeArg::Duplicate => display::Mode::Duplicate,
            ModeArg::Extend => display::Mode::Extend,
            ModeArg::Second => display::Mode::SecondOnly,
        })?),
        Command::Place { side } => display::place(match side {
            SideArg::Left => display::Side::Left,
            SideArg::Right => display::Side::Right,
            SideArg::Above => display::Side::Above,
            SideArg::Below => display::Side::Below,
        }),
        Command::Main { screen } => display::set_primary(screen == MainArg::Ipad),
    }
}

fn start(args: StartArgs) -> ! {
    let service = Service::new(Settings {
        selection: args.monitor.map_or(Selection::Auto, Selection::Number),
        fps: args.fps,
        bitrate: args.bitrate * 1_000_000,
        paused: false,
        connect: args.connect,
    });
    service.run(|status| match status {
        Status::Waiting { reason, .. } => println!("En attente : {reason}"),
        Status::Paused => println!("En pause"),
        Status::ScreenOff => println!("L'écran de l'iPad est désactivé dans Windows"),
        Status::Session(Report::Started {
            monitor,
            width,
            height,
            fps,
        }) => println!("Diffusion de {monitor} en {width}×{height} à {fps} fps"),
        Status::Session(Report::Stats {
            fps,
            megabits,
            latency_ms,
        }) => {
            if args.stats {
                println!("{fps:.1} fps, {megabits:.1} Mbit/s, {latency_ms:.1} ms");
            }
        }
        Status::Session(Report::AppVersion(version)) => println!("App iPad {version}"),
        Status::Session(Report::UpdateRequested) => {
            println!("Mise à jour de l'app iPad demandée : ouvre Deskwing sur le PC")
        }
    })
}

fn list_monitors() -> anyhow::Result<()> {
    println!("Mode : {:?}", display::mode()?);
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
