//! How Windows uses its monitors: what Win+P and the display settings change.

use anyhow::{bail, Context};
use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, DisplayConfigSetDeviceInfo, GetDisplayConfigBufferSizes,
    QueryDisplayConfig, SetDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
    DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    DISPLAYCONFIG_TOPOLOGY_CLONE, DISPLAYCONFIG_TOPOLOGY_EXTEND, DISPLAYCONFIG_TOPOLOGY_EXTERNAL,
    DISPLAYCONFIG_TOPOLOGY_ID, DISPLAYCONFIG_TOPOLOGY_INTERNAL, QDC_ALL_PATHS,
    QDC_DATABASE_CURRENT, QDC_ONLY_ACTIVE_PATHS, QUERY_DISPLAY_CONFIG_FLAGS, SDC_ALLOW_CHANGES,
    SDC_APPLY, SDC_SAVE_TO_DATABASE, SDC_TOPOLOGY_CLONE, SDC_TOPOLOGY_EXTEND,
    SDC_TOPOLOGY_EXTERNAL, SDC_TOPOLOGY_INTERNAL, SDC_USE_SUPPLIED_DISPLAY_CONFIG,
};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::Graphics::Gdi::{
    ChangeDisplaySettingsExW, EnumDisplaySettingsW, CDS_UPDATEREGISTRY, DEVMODEW,
    DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH,
    ENUM_DISPLAY_SETTINGS_MODE,
};

use crate::monitor::Bounds;

/// Hardware name of the monitors made by the virtual display driver.
const VIRTUAL_MONITOR: &str = "PSCCDD0";

/// The choices of Win+P.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    PcOnly,
    Duplicate,
    Extend,
    SecondOnly,
}

/// Where a monitor stands compared to the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
}

/// One picture of the desktop, shown on several monitors when duplicated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Such as `\\.\DISPLAY1`.
    pub name: String,
    pub bounds: Bounds,
    /// Whether the PC shows it on a real monitor.
    pub on_pc: bool,
    pub on_ipad: bool,
}

impl Screen {
    /// Windows puts the origin of the desktop on its main monitor.
    pub fn primary(&self) -> bool {
        (self.bounds.left, self.bounds.top) == (0, 0)
    }
}

struct Config {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
    topology: DISPLAYCONFIG_TOPOLOGY_ID,
}

fn check(status: u32) -> windows::core::Result<()> {
    WIN32_ERROR(status).ok()
}

fn query(flags: QUERY_DISPLAY_CONFIG_FLAGS) -> windows::core::Result<Config> {
    loop {
        let (mut path_count, mut mode_count) = (0, 0);
        let mut topology = DISPLAYCONFIG_TOPOLOGY_ID::default();
        unsafe {
            GetDisplayConfigBufferSizes(flags, &mut path_count, &mut mode_count).ok()?;
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
            let status = QueryDisplayConfig(
                flags,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                (flags == QDC_DATABASE_CURRENT).then_some(&mut topology),
            );
            // A monitor was plugged in between the two calls.
            if status == ERROR_INSUFFICIENT_BUFFER {
                continue;
            }
            status.ok()?;
            paths.truncate(path_count as usize);
            modes.truncate(mode_count as usize);
            return Ok(Config {
                paths,
                modes,
                topology,
            });
        }
    }
}

/// `None` for an arrangement Win+P does not offer.
pub fn mode() -> windows::core::Result<Option<Mode>> {
    Ok(match query(QDC_DATABASE_CURRENT)?.topology {
        DISPLAYCONFIG_TOPOLOGY_INTERNAL => Some(Mode::PcOnly),
        DISPLAYCONFIG_TOPOLOGY_CLONE => Some(Mode::Duplicate),
        DISPLAYCONFIG_TOPOLOGY_EXTEND => Some(Mode::Extend),
        DISPLAYCONFIG_TOPOLOGY_EXTERNAL => Some(Mode::SecondOnly),
        _ => None,
    })
}

pub fn set_mode(mode: Mode) -> windows::core::Result<()> {
    let topology = match mode {
        Mode::PcOnly => SDC_TOPOLOGY_INTERNAL,
        Mode::Duplicate => SDC_TOPOLOGY_CLONE,
        Mode::Extend => SDC_TOPOLOGY_EXTEND,
        Mode::SecondOnly => SDC_TOPOLOGY_EXTERNAL,
    };
    check(unsafe { SetDisplayConfig(None, None, SDC_APPLY | topology) } as u32)
}

pub fn screens() -> windows::core::Result<Vec<Screen>> {
    let config = query(QDC_ONLY_ACTIVE_PATHS)?;
    let mut screens: Vec<Screen> = Vec::new();
    for path in &config.paths {
        let Some(bounds) = source_bounds(&config, path) else {
            continue;
        };
        let name = source_name(path)?;
        let is_virtual = is_virtual(path);
        let screen = Screen {
            name,
            bounds,
            on_pc: !is_virtual,
            on_ipad: is_virtual,
        };
        // Across graphics adapters, duplicating means two pictures at the same
        // place, and only the one of the PC is known to the rest of Windows.
        let same_place = |other: &&mut Screen| {
            (other.bounds.left, other.bounds.top) == (bounds.left, bounds.top)
        };
        match screens.iter_mut().find(same_place) {
            Some(other) if other.on_pc => other.on_ipad |= is_virtual,
            Some(other) => {
                *other = Screen {
                    on_ipad: true,
                    ..screen
                }
            }
            None => screens.push(screen),
        }
    }
    Ok(screens)
}

/// Whether Windows has noticed the virtual monitor, even without using it.
/// Its identifier is no help: it changes when duplicating.
pub fn is_plugged() -> bool {
    query(QDC_ALL_PATHS).is_ok_and(|config| {
        config
            .paths
            .iter()
            .any(|path| path.targetInfo.targetAvailable.as_bool() && is_virtual(path))
    })
}

/// Moves the screen of the iPad next to the others.
pub fn place(side: Side) -> anyhow::Result<()> {
    let screens = screens()?;
    let ipad = ipad_only(&screens)?;
    let main = screens.iter().position(Screen::primary).unwrap_or(0);
    let mut bounds: Vec<_> = screens.iter().map(|screen| screen.bounds).collect();
    bounds[ipad] = beside(&bounds, ipad, side).context("il n'y a pas d'autre écran")?;
    apply_positions(&screens, &bounds, main)
}

/// Chooses the main monitor: the one of the iPad, or the first one of the PC.
pub fn set_primary(on_ipad: bool) -> anyhow::Result<()> {
    let screens = screens()?;
    let ipad = ipad_only(&screens)?;
    let main = if on_ipad {
        ipad
    } else {
        (0..screens.len())
            .find(|&index| index != ipad)
            .context("il n'y a pas d'autre écran")?
    };
    let bounds: Vec<_> = screens.iter().map(|screen| screen.bounds).collect();
    apply_positions(&screens, &bounds, main)
}

/// Which side of the other screens the iPad is on.
pub fn ipad_side(screens: &[Screen]) -> Option<Side> {
    let ipad = ipad_only(screens).ok()?;
    let bounds: Vec<_> = screens.iter().map(|screen| screen.bounds).collect();
    let current = bounds[ipad];
    [Side::Left, Side::Right, Side::Above, Side::Below]
        .into_iter()
        .min_by_key(|&side| {
            let ideal = beside(&bounds, ipad, side).unwrap_or(current);
            ideal.left.abs_diff(current.left) + ideal.top.abs_diff(current.top)
        })
        .filter(|_| screens.len() > 1)
}

fn ipad_only(screens: &[Screen]) -> anyhow::Result<usize> {
    screens
        .iter()
        .position(|screen| screen.on_ipad && !screen.on_pc)
        .context("le bureau n'est pas étendu sur l'iPad")
}

/// Position touching the outermost of the other screens, centred on it.
fn beside(bounds: &[Bounds], moved: usize, side: Side) -> Option<Bounds> {
    let right = |b: &Bounds| b.left + b.width as i32;
    let bottom = |b: &Bounds| b.top + b.height as i32;
    let others = bounds
        .iter()
        .enumerate()
        .filter(|&(index, _)| index != moved)
        .map(|(_, bounds)| bounds);
    let anchor = match side {
        Side::Left => others.min_by_key(|b| b.left),
        Side::Right => others.max_by_key(|b| right(b)),
        Side::Above => others.min_by_key(|b| b.top),
        Side::Below => others.max_by_key(|b| bottom(b)),
    }?;
    let own = bounds[moved];
    let centred_left = anchor.left + (anchor.width as i32 - own.width as i32) / 2;
    let centred_top = anchor.top + (anchor.height as i32 - own.height as i32) / 2;
    let (left, top) = match side {
        Side::Left => (anchor.left - own.width as i32, centred_top),
        Side::Right => (right(anchor), centred_top),
        Side::Above => (centred_left, anchor.top - own.height as i32),
        Side::Below => (centred_left, bottom(anchor)),
    };
    Some(Bounds { left, top, ..own })
}

/// Applies all positions at once, `main` becoming the origin of the desktop.
fn apply_positions(screens: &[Screen], bounds: &[Bounds], main: usize) -> anyhow::Result<()> {
    let mut config = query(QDC_ONLY_ACTIVE_PATHS)?;
    let origin = bounds[main];
    for path in &config.paths {
        let name = source_name(path)?;
        let Some(index) = screens.iter().position(|screen| screen.name == name) else {
            bail!("les écrans viennent de changer, réessaie");
        };
        if let Some(mode) = source_mode_index(&config, path) {
            // SAFETY: `source_mode_index` checked which variant this is.
            let position = unsafe { &mut config.modes[mode].Anonymous.sourceMode.position };
            position.x = bounds[index].left - origin.left;
            position.y = bounds[index].top - origin.top;
        }
    }
    let flags =
        SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | SDC_SAVE_TO_DATABASE;
    check(unsafe { SetDisplayConfig(Some(&config.paths), Some(&config.modes), flags) } as u32)
        .context("Windows a refusé cette disposition")
}

/// Picks the resolution closest to the glass of the iPad.
pub fn fit_resolution(name: &str, size: (u32, u32)) -> anyhow::Result<()> {
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let device = PCWSTR(wide.as_ptr());
    let mut best: Option<DEVMODEW> = None;
    let distance = |mode: &DEVMODEW| {
        (
            mode.dmPelsWidth.abs_diff(size.0) + mode.dmPelsHeight.abs_diff(size.1),
            mode.dmDisplayFrequency.abs_diff(60),
        )
    };
    for index in 0.. {
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let index = ENUM_DISPLAY_SETTINGS_MODE(index);
        if !unsafe { EnumDisplaySettingsW(device, index, &mut mode) }.as_bool() {
            break;
        }
        if best.as_ref().is_none_or(|b| distance(&mode) < distance(b)) {
            best = Some(mode);
        }
    }
    let mut mode = best.context("aucune résolution disponible")?;
    mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
    let result =
        unsafe { ChangeDisplaySettingsExW(device, Some(&mode), None, CDS_UPDATEREGISTRY, None) };
    if result != DISP_CHANGE_SUCCESSFUL {
        bail!("résolution refusée par Windows ({})", result.0);
    }
    Ok(())
}

/// Sizes of text and icons Windows offers, in percent.
const SCALES: [i32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];

/// Header, then values relative to the size Windows recommends. Neither is
/// documented, but the settings of Windows rely on them.
#[repr(C)]
struct ScaleRange {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    min: i32,
    current: i32,
    max: i32,
}

#[repr(C)]
struct ScaleChoice {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    relative: i32,
}

/// Changes the size of text and icons on one screen.
pub fn set_scale(name: &str, percent: i32) -> anyhow::Result<()> {
    let config = query(QDC_ONLY_ACTIVE_PATHS)?;
    let path = config
        .paths
        .iter()
        .find(|path| source_name(path).is_ok_and(|n| n == name))
        .context("écran introuvable")?;
    let header = |kind, size: usize| DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind),
        size: size as u32,
        adapterId: path.sourceInfo.adapterId,
        id: path.sourceInfo.id,
    };
    let mut range = ScaleRange {
        header: header(-3, size_of::<ScaleRange>()),
        min: 0,
        current: 0,
        max: 0,
    };
    check(unsafe { DisplayConfigGetDeviceInfo(&mut range.header) } as u32)?;
    let wanted = SCALES.iter().position(|&scale| scale == percent);
    // The smallest scale is always 100%, so `min` tells the recommended one.
    let relative = wanted.context("taille inconnue")? as i32 + range.min;
    let choice = ScaleChoice {
        header: header(-4, size_of::<ScaleChoice>()),
        relative: relative.clamp(range.min, range.max),
    };
    check(unsafe { DisplayConfigSetDeviceInfo(&choice.header) } as u32)?;
    Ok(())
}

fn source_mode_index(config: &Config, path: &DISPLAYCONFIG_PATH_INFO) -> Option<usize> {
    let index = unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize;
    let mode = config.modes.get(index)?;
    (mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE).then_some(index)
}

fn source_bounds(config: &Config, path: &DISPLAYCONFIG_PATH_INFO) -> Option<Bounds> {
    let index = source_mode_index(config, path)?;
    // SAFETY: `source_mode_index` checked which variant this is.
    let mode = unsafe { config.modes[index].Anonymous.sourceMode };
    Some(Bounds {
        left: mode.position.x,
        top: mode.position.y,
        width: mode.width,
        height: mode.height,
    })
}

fn source_name(path: &DISPLAYCONFIG_PATH_INFO) -> windows::core::Result<String> {
    let mut info = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
    info.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
        size: size_of_val(&info) as u32,
        adapterId: path.sourceInfo.adapterId,
        id: path.sourceInfo.id,
    };
    check(unsafe { DisplayConfigGetDeviceInfo(&mut info.header) } as u32)?;
    Ok(text(&info.viewGdiDeviceName))
}

fn is_virtual(path: &DISPLAYCONFIG_PATH_INFO) -> bool {
    let mut info = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
    info.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
        size: size_of_val(&info) as u32,
        adapterId: path.targetInfo.adapterId,
        id: path.targetInfo.id,
    };
    let status = unsafe { DisplayConfigGetDeviceInfo(&mut info.header) } as u32;
    status == ERROR_SUCCESS.0 && text(&info.monitorDevicePath).contains(VIRTUAL_MONITOR)
}

fn text(units: &[u16]) -> String {
    let len = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..len])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(left: i32, top: i32, width: u32, height: u32) -> Bounds {
        Bounds {
            left,
            top,
            width,
            height,
        }
    }

    fn screen(bounds: Bounds, on_ipad: bool) -> Screen {
        Screen {
            name: String::new(),
            bounds,
            on_pc: !on_ipad,
            on_ipad,
        }
    }

    #[test]
    fn the_ipad_touches_the_outermost_screen() {
        let all = [
            bounds(0, 0, 2000, 1000),
            bounds(2000, 0, 1000, 1000),
            bounds(0, 5000, 800, 600),
        ];
        let at = |side| beside(&all, 2, side).map(|b| (b.left, b.top)).unwrap();
        assert_eq!(at(Side::Left), (-800, 200));
        assert_eq!(at(Side::Right), (3000, 200));
        assert_eq!(at(Side::Above), (600, -600));
        assert_eq!(beside(&all[..1], 0, Side::Left), None);
    }

    #[test]
    fn recognises_the_side_of_the_ipad() {
        let pc = bounds(0, 0, 2880, 1800);
        let ipad = bounds(0, 0, 2360, 1640);
        for side in [Side::Left, Side::Right, Side::Above, Side::Below] {
            let placed = beside(&[pc, ipad], 1, side).unwrap();
            let screens = [screen(pc, false), screen(placed, true)];
            assert_eq!(ipad_side(&screens), Some(side));
        }
        assert_eq!(ipad_side(&[screen(ipad, true)]), None);
        assert_eq!(ipad_side(&[screen(pc, false)]), None);
    }
}
