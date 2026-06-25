use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowLongW, SetWindowLongW, SetWindowPos, ShowWindow,
    GetWindowRect, GetCursorPos,
    GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE,
    SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_CAPTION, WS_THICKFRAME,
    WS_SYSMENU, WS_MINIMIZEBOX, WS_MAXIMIZEBOX,
    SetLayeredWindowAttributes, LWA_ALPHA,
};
use windows::Win32::Foundation::{HWND, COLORREF, RECT, POINT};
use windows::core::PCWSTR;

pub fn find_window(title: &str) -> Option<HWND> {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())).ok()
    }
}

pub fn make_floating(hwnd: HWND, alpha: f32) {
    unsafe {
        let mut style = GetWindowLongW(hwnd, GWL_STYLE);
        style &= !(WS_CAPTION.0 as i32);
        style &= !(WS_THICKFRAME.0 as i32);
        style &= !(WS_SYSMENU.0 as i32);
        style &= !(WS_MINIMIZEBOX.0 as i32);
        style &= !(WS_MAXIMIZEBOX.0 as i32);
        let _ = SetWindowLongW(hwnd, GWL_STYLE, style);

        let ex_style = WS_EX_LAYERED.0 as i32 | WS_EX_TOOLWINDOW.0 as i32;
        let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style);

        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0, 0, 0, 0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );

        set_alpha(hwnd, alpha);
    }
}

pub fn set_alpha(hwnd: HWND, alpha: f32) {
    unsafe {
        let alpha_byte = (alpha * 255.0) as u8;
        let _ = SetLayeredWindowAttributes(
            hwnd,
            COLORREF(0),
            alpha_byte,
            LWA_ALPHA,
        );
    }
}

pub fn get_window_rect(hwnd: HWND) -> Option<(i32, i32)> {
    unsafe {
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_ok() {
            Some((rect.left, rect.top))
        } else {
            None
        }
    }
}

pub fn get_cursor_pos() -> Option<(i32, i32)> {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }
}

pub fn set_window_pos(hwnd: HWND, x: i32, y: i32) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND::default(),
            x, y, 0, 0,
            SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn toggle_visible(hwnd: HWND, visible: bool) {
    unsafe {
        if visible {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        } else {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}
