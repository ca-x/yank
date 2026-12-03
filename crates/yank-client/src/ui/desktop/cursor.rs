//! Desktop pointer locations in the same screen points as NSH window frames.
#[cfg(any(target_os = "windows", target_os = "macos"))]
use nsh_core::geometry::{point, px};
use nsh_core::{
    desktop::Display,
    geometry::{Point, Points},
};

#[cfg(target_os = "windows")]
pub(super) fn position(displays: &[Display]) -> Option<Point<Points>> {
    use nsh_core::desktop::DisplayId;
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{
            DISPLAY_DEVICEW, EnumDisplayDevicesW, GetMonitorInfoW, MONITOR_DEFAULTTONULL,
            MONITORINFOEXW, MonitorFromPoint,
        },
        UI::WindowsAndMessaging::{EDD_GET_DEVICE_INTERFACE_NAME, GetCursorPos},
    };

    let mut pointer = POINT::default();
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    let mut device = DISPLAY_DEVICEW {
        cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    // SAFETY: The Win32 queries take initialized output structs with the required sizes.
    let device_name = unsafe {
        if GetCursorPos(&mut pointer) == 0 {
            return None;
        }
        let monitor = MonitorFromPoint(pointer, MONITOR_DEFAULTTONULL);
        if monitor.is_null()
            || GetMonitorInfoW(monitor, (&mut info as *mut MONITORINFOEXW).cast()) == 0
        {
            return None;
        }
        if EnumDisplayDevicesW(
            info.szDevice.as_ptr(),
            0,
            &mut device,
            EDD_GET_DEVICE_INTERFACE_NAME,
        ) != 0
            && device.DeviceID[0] != 0
        {
            device.DeviceID.as_slice()
        } else {
            info.szDevice.as_slice()
        }
    };
    // Match NSH's monitor identity before converting the monitor-local offset at its DPI.
    let end = device_name
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(device_name.len());
    let name = String::from_utf16_lossy(&device_name[..end]);
    let id = DisplayId::from_name(name.as_bytes());
    let display = displays.iter().find(|display| display.id == id)?;
    let rect = info.monitorInfo.rcMonitor;
    let scale = display.scale_factor;
    Some(
        display.bounds.origin
            + point(
                px((pointer.x - rect.left) as f32 / scale),
                px((pointer.y - rect.top) as f32 / scale),
            ),
    )
}

#[cfg(target_os = "macos")]
pub(super) fn position(_: &[Display]) -> Option<Point<Points>> {
    use objc2_core_graphics::CGEvent;

    let event = CGEvent::new(None)?;
    let cursor = CGEvent::location(Some(&event));
    Some(point(px(cursor.x as f32), px(cursor.y as f32)))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(super) fn position(_: &[Display]) -> Option<Point<Points>> {
    // NSH's GTK backend leaves window placement to the window manager.
    None
}
