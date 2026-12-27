//! Integration with the operating system.

mod commands;
mod instance;

pub use commands::{command_exists, is_elevated, open_target, run_command, run_elevated_ps};
pub use instance::acquire_instance_lock;

pub fn resize_window(window: &mut gpui::Window, size: gpui::Size<gpui::Pixels>, cx: &gpui::App) {
    let Some(display) = window.display(cx) else {
        return window.resize(size);
    };
    let area = display.visible_bounds();
    let size = size.min(&area.size);
    window.resize(size);

    // GPUI on Windows keeps the top-left corner fixed, which can put the
    // settings button below the work area when increasing the UI scale.
    #[cfg(windows)]
    {
        use gpui::IsZero;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowRect, IsIconic, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
        };

        let origin = window.bounds().origin;
        let limit = gpui::point(area.right() - size.width, area.bottom() - size.height);
        let offset = origin.clamp(&area.origin, &limit) - origin;
        if offset.is_zero() {
            return;
        }
        let Ok(RawWindowHandle::Win32(handle)) =
            HasWindowHandle::window_handle(window).map(|h| h.as_raw())
        else {
            return;
        };
        let scale = window.scale_factor();
        let dx = (f32::from(offset.x) * scale).round() as i32;
        let dy = (f32::from(offset.y) * scale).round() as i32;
        // SetWindowPos synchronously delivers WM_MOVE, so release GPUI's borrow first.
        cx.foreground_executor()
            .spawn(async move {
                let hwnd = handle.hwnd.get() as _;
                let mut rect = RECT::default();
                unsafe {
                    if IsIconic(hwnd) == 0 && GetWindowRect(hwnd, &mut rect) != 0 {
                        SetWindowPos(
                            hwnd,
                            std::ptr::null_mut(),
                            rect.left + dx,
                            rect.top + dy,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
            })
            .detach();
    }
}
