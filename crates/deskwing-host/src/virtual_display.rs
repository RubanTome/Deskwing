//! A monitor that only exists while an iPad is connected.
//!
//! Windows treats it like any other one. It is created by the Parsec Virtual
//! Display Driver, which removes it by itself when Deskwing stops pinging, so a
//! crash never leaves a monitor nobody can see.

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::os::windows::io::AsRawHandle;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::Context;
use windows::core::GUID;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW,
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CR_SUCCESS,
};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::IO::DeviceIoControl;

const ADAPTER: GUID = GUID::from_u128(0x00b41627_04c4_429e_a26e_0265cf50c8fa);
const ADD: u32 = 0x0022_e004;
const REMOVE: u32 = 0x0022_a008;
const PING: u32 = 0x0022_a00c;
/// The driver gives up after about a second.
const PING_PERIOD: Duration = Duration::from_millis(100);

pub struct VirtualDisplay {
    driver: File,
    index: u32,
    pings: Option<(Sender<()>, JoinHandle<()>)>,
}

impl VirtualDisplay {
    /// Plugs a new monitor in. Returns `None` when the driver is not installed.
    pub fn plug() -> anyhow::Result<Option<Self>> {
        let Some(path) = driver_path() else {
            return Ok(None);
        };
        // Adding can take seconds, and pings must go on meanwhile.
        let driver = open(&path)?;
        let pinged = open(&path)?;
        // Without a recent ping when it is added, the monitor is condemned: it
        // disappears three seconds later, whatever is sent in the meantime.
        send(&pinged, PING, 0).context("pilote d'écran virtuel muet")?;
        let (stop, stopped) = mpsc::channel();
        let pings = thread::spawn(move || {
            while stopped.recv_timeout(PING_PERIOD) == Err(RecvTimeoutError::Timeout) {
                let _ = send(&pinged, PING, 0);
            }
        });
        let mut display = Self {
            driver,
            index: 0,
            pings: Some((stop, pings)),
        };
        match send(&display.driver, ADD, 0) {
            Ok(index) => display.index = index,
            Err(error) => {
                display.stop_pings();
                // Nothing was added, so there is nothing to remove.
                std::mem::forget(display);
                return Err(error).context("écran virtuel impossible à créer");
            }
        }
        Ok(Some(display))
    }

    fn stop_pings(&mut self) {
        if let Some((stop, thread)) = self.pings.take() {
            drop(stop);
            let _ = thread.join();
        }
    }
}

impl Drop for VirtualDisplay {
    fn drop(&mut self) {
        // If this fails, the driver does it once pings stop.
        let _ = send(&self.driver, REMOVE, self.index);
        self.stop_pings();
    }
}

pub fn driver_installed() -> bool {
    driver_path().is_some()
}

fn driver_path() -> Option<String> {
    unsafe {
        let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        let mut len = 0;
        if CM_Get_Device_Interface_List_SizeW(&mut len, &ADAPTER, None, flags) != CR_SUCCESS {
            return None;
        }
        let mut list = vec![0; len as usize];
        if CM_Get_Device_Interface_ListW(&ADAPTER, None, &mut list, flags) != CR_SUCCESS {
            return None;
        }
        let first = list.split(|&unit| unit == 0).next()?;
        (!first.is_empty()).then(|| String::from_utf16_lossy(first))
    }
}

fn open(path: &str) -> anyhow::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .context("pilote d'écran virtuel inaccessible")
}

fn send(driver: &File, code: u32, index: u32) -> windows::core::Result<u32> {
    let mut input = [0u8; 32];
    input[1..5].copy_from_slice(&index.to_le_bytes());
    let mut output = 0u32;
    let mut returned = 0;
    unsafe {
        DeviceIoControl(
            HANDLE(driver.as_raw_handle()),
            code,
            Some(input.as_ptr().cast()),
            input.len() as u32,
            Some((&mut output as *mut u32).cast::<c_void>()),
            size_of::<u32>() as u32,
            Some(&mut returned),
            None,
        )?
    };
    Ok(output)
}
