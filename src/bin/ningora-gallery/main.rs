#![windows_subsystem = "windows"]

mod gallery;

use windows::core::PCWSTR;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

fn main() {
    if let Err(error) = gallery::run() {
        show_error(&error);
    }
}

fn show_error(message: &str) {
    let text: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
    let title: Vec<u16> = "Ningora 组件展示"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: both strings are NUL-terminated locals. There is no owner window yet.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}
