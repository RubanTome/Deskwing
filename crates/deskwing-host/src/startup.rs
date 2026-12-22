//! Entry in the list of programs Windows starts for this user.

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};

/// Passed when Windows starts the application, which then stays silent.
pub const BACKGROUND_FLAG: &str = "--background";
const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("Deskwing");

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
