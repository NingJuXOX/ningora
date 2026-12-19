#![windows_subsystem = "windows"]

mod gallery;

use gallery::Gallery;
use ningora::frame::run_scene;
use ningora::theme::system_light;
use windows::core::PCWSTR;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

fn main() {
    // The shared host owns the window, DPI, input and frame pacing. The
    // gallery only owns showcase state and implements `ningora::frame::Scene`.
    let gallery = Gallery::new(system_light(), 96);
    if let Err(error) = run_scene(Box::new(gallery)) {
        show_error(&error);
    }
}

fn show_error(message: &str) {
    let text: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
    let title: Vec<u16> = "Ningora 组件库"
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
