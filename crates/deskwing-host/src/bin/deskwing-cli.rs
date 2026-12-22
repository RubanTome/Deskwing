//! Command line version, for development and troubleshooting.

use std::net::SocketAddr;

use clap::{Args, Parser, Subcommand};
use deskwing_host::service::{Selection, Service, Settings, Status};
use deskwing_host::{monitor, usbmux};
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
        Command::Start(args) => start(args),
        Command::Monitors => list_monitors(),
        Command::Devices => list_devices(),
    }
}

fn start(args: StartArgs) -> ! {
    let service = Service::new(
        Settings {
            fps: args.fps,
            bitrate: args.bitrate * 1_000_000,
            stats: args.stats,
            connect: args.connect,
        },
        args.monitor.map_or(Selection::Auto, Selection::Number),
    );
    service.run(|status| match status {
        Status::Streaming(stream) => println!("Diffusion de {stream}"),
        Status::Waiting { reason, .. } => println!("En attente : {reason}"),
    })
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
