use clap::{Parser, Subcommand};
use deskwing_host::usbmux;

/// Utilise un iPad comme deuxième écran tactile, par USB.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Liste les iPad et iPhone branchés en USB
    Devices,
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Devices => {
            let devices = usbmux::list_devices()?;
            if devices.is_empty() {
                println!("Aucun appareil branché.");
            }
            for device in devices {
                println!("{}", device.serial);
            }
        }
    }
    Ok(())
}
