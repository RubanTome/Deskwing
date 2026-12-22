//! Monitors known to Windows, virtual ones included.

use windows::core::BOOL;
use windows::Win32::Foundation::{LPARAM, RECT, TRUE};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

/// Position and size in physical pixels, in virtual desktop coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    pub(crate) handle: isize,
    pub name: String,
    pub bounds: Bounds,
    pub primary: bool,
}

impl Monitor {
    pub fn handle(&self) -> HMONITOR {
        HMONITOR(self.handle as *mut _)
    }
}

pub fn list() -> windows::core::Result<Vec<Monitor>> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut handles as *mut _ as isize),
        )
        .ok()?;
    }
    handles.into_iter().map(describe).collect()
}

unsafe extern "system" fn collect(handle: HMONITOR, _: HDC, _: *mut RECT, handles: LPARAM) -> BOOL {
    // SAFETY: `list` passes a pointer to its vector, alive during enumeration.
    unsafe { (*(handles.0 as *mut Vec<HMONITOR>)).push(handle) };
    TRUE
}

fn describe(handle: HMONITOR) -> windows::core::Result<Monitor> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    unsafe { GetMonitorInfoW(handle, &mut info as *mut _ as *mut MONITORINFO).ok()? };
    let rect = info.monitorInfo.rcMonitor;
    let name_len = info
        .szDevice
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(info.szDevice.len());
    Ok(Monitor {
        handle: handle.0 as isize,
        name: String::from_utf16_lossy(&info.szDevice[..name_len]),
        bounds: Bounds {
            left: rect.left,
            top: rect.top,
            width: (rect.right - rect.left) as u32,
            height: (rect.bottom - rect.top) as u32,
        },
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    })
}
