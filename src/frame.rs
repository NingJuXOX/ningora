//! Shared product and gallery window runner. Supports one or more windows on
//! the UI thread, sharing a single message pump, Direct2D/DirectWrite factories
//! and high-resolution frame timer.

use crate::geom::{physical, to_dip};
use crate::interact::{Modifiers, MouseButton};
use crate::paint::{self, Fonts};
use crate::theme::{system_contrast, system_light, Palette, ThemeTokens};
use std::cell::RefCell;
#[cfg(feature = "file-drop")]
use std::path::PathBuf;
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_PIXEL_FORMAT, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, D2D1_FACTORY_OPTIONS,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_IMMEDIATELY, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND, DWM_WINDOW_CORNER_PREFERENCE,
};
#[cfg(feature = "backdrop")]
use windows::Win32::Graphics::Dwm::{
    DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TABBEDWINDOW, DWMSBT_TRANSIENTWINDOW,
    DWMWA_SYSTEMBACKDROP_TYPE, DWM_SYSTEMBACKDROP_TYPE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetDC, GetDeviceCaps, InvalidateRect, MonitorFromWindow, ReleaseDC,
    LOGFONTW, MONITOR_DEFAULTTOPRIMARY, PAINTSTRUCT, VREFRESH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, SetWaitableTimer, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE,
    TIMER_ALL_ACCESS,
};
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForMonitor, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::Ime::{
    ImmGetCompositionStringW, ImmGetContext, ImmNotifyIME, ImmReleaseContext,
    ImmSetCandidateWindow, ImmSetCompositionFontW, ImmSetCompositionWindow, CANDIDATEFORM,
    CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, CPS_CANCEL, GCS_COMPSTR, GCS_CURSORPOS, GCS_RESULTSTR,
    ISC_SHOWUICOMPOSITIONWINDOW, NI_COMPOSITIONSTR,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
#[cfg(feature = "file-drop")]
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW,
    GetSystemMetrics, IsWindow, KillTimer, LoadCursorW, MsgWaitForMultipleObjectsEx, PeekMessageW,
    PostMessageW, PostQuitMessage, RegisterClassW, SetCursor, SetTimer, SetWindowPos, ShowWindow,
    TranslateMessage, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, HMENU, IDC_ARROW, IDC_HAND, IDC_IBEAM,
    MINMAXINFO, MSG, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, SM_CXSCREEN, SM_CYSCREEN,
    SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOW, WINDOW_EX_STYLE, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_GETMINMAXINFO, WM_GETOBJECT, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION,
    WM_IME_SETCONTEXT, WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_PAINT, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETFOCUS, WM_SETTINGCHANGE,
    WM_SIZE, WM_TIMER, WNDCLASSW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
};

const IDLE_TIMER: usize = 1;
const WM_WAKE: u32 = 0x8001;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_MOUSEHWHEEL: u32 = 0x020E;
#[cfg(feature = "file-drop")]
const WM_DROPFILES: u32 = 0x0233;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_CHAR: u32 = 0x0102;
const WM_IME_CHAR: u32 = 0x0286;
const WM_CTLCOLOREDIT: u32 = 0x0133;

/// Optional Windows 11 system backdrop material (`backdrop` feature).
#[cfg(feature = "backdrop")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backdrop {
    #[default]
    None,
    Mica,
    MicaAlt,
    Acrylic,
}

thread_local! {
    static SHARED: RefCell<Option<SharedDraw>> = const { RefCell::new(None) };
    static WINDOWS: RefCell<Vec<(isize, WindowState)>> = const { RefCell::new(Vec::new()) };
    static PACER: RefCell<Option<FramePacer>> = const { RefCell::new(None) };
    static BEAT: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    static IME_DIRTY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn find_window(list: &[(isize, WindowState)], key: isize) -> Option<&WindowState> {
    list.iter()
        .find_map(|(id, win)| (*id == key).then_some(win))
}

fn find_window_mut(list: &mut [(isize, WindowState)], key: isize) -> Option<&mut WindowState> {
    list.iter_mut()
        .find_map(|(id, win)| (*id == key).then_some(win))
}

struct SharedDraw {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    fonts: Fonts,
}

type FontSig = (String, u32, u32, u32, u32);

fn font_sig(tokens: &ThemeTokens) -> Option<FontSig> {
    let default = ThemeTokens::default();
    if tokens.font_family == default.font_family
        && tokens.title_size == default.title_size
        && tokens.body_size == default.body_size
        && tokens.caption_size == default.caption_size
        && tokens.mono_size == default.mono_size
    {
        return None;
    }
    Some((
        tokens.font_family.clone(),
        tokens.title_size.to_bits(),
        tokens.body_size.to_bits(),
        tokens.caption_size.to_bits(),
        tokens.mono_size.to_bits(),
    ))
}

struct WindowState {
    scene: Option<Box<dyn Scene>>,
    target: Option<ID2D1HwndRenderTarget>,
    custom_fonts: Option<Fonts>,
    tokens_sig: Option<FontSig>,
    render_dpi: u32,
    last_tick: Instant,
    tracking: bool,
    pointer_dirty: bool,
    dark_frame: bool,
    #[cfg(feature = "backdrop")]
    backdrop: Backdrop,
    design: (f32, f32),
    uia: Option<crate::ui::uia::AccessibilityBridge>,
}

/// Requests one frame on a product window from any thread.
pub fn wake(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    let hwnd = HWND(hwnd as *mut core::ffi::c_void);
    // SAFETY: the handle is only queried; an invalid handle simply reports false.
    if !unsafe { IsWindow(hwnd) }.as_bool() {
        return false;
    }
    // SAFETY: the handle was checked as a window and the message carries no
    // pointers. Posting to a window on another thread is the intended use.
    unsafe { PostMessageW(hwnd, WM_WAKE, WPARAM(0), LPARAM(0)).is_ok() }
}

/// A page driven by the shared Ningora window host.
pub trait Scene {
    fn title(&self) -> &str;
    fn class_name(&self) -> &str;
    fn design_size(&self) -> (f32, f32);
    /// Smallest outer size in DIP. The window proc scales this by the current DPI.
    fn min_size(&self) -> (f32, f32) {
        (720.0, 480.0)
    }
    /// Optional preview DPI owned by the scene (used by the gallery's DPI chips).
    fn preferred_dpi(&self) -> Option<u32> {
        None
    }
    fn attach(&mut self, hwnd: isize);
    fn set_dpi(&mut self, dpi: u32);
    fn set_system_light(&mut self, light: bool);
    fn set_system_contrast(&mut self, _contrast: Option<Palette>) {}
    fn theme_tokens(&self) -> Option<&ThemeTokens> {
        None
    }
    #[cfg(feature = "backdrop")]
    fn backdrop(&self) -> Backdrop {
        Backdrop::None
    }
    fn accessibility(&self) -> &[crate::ui::AccessibilityNode] {
        &[]
    }
    fn accessibility_action(
        &mut self,
        _node: u64,
        _action: &crate::ui::AccessibilityAction,
    ) -> bool {
        false
    }
    fn hand_cursor(&self) -> bool;
    fn text_cursor(&self) -> bool {
        false
    }
    fn ime_caret(&self) -> Option<crate::geom::Rect> {
        None
    }
    fn inline_ime(&self) -> bool {
        false
    }
    fn ime_preedit(&mut self, _text: &str, _cursor: usize) -> bool {
        false
    }
    fn ime_commit(&mut self, _text: &str) -> bool {
        false
    }
    fn dark_caption(&self) -> bool;
    fn frame(&mut self, dt: f32) -> bool;
    fn wants_frames(&self) -> bool;
    fn pointer_move(&mut self, x: f32, y: f32) -> bool;
    fn pointer_leave(&mut self);
    fn pointer_down(&mut self, x: f32, y: f32) -> bool;
    fn pointer_up(&mut self, x: f32, y: f32) -> bool;
    fn mouse_down(&mut self, button: MouseButton, x: f32, y: f32) -> bool {
        matches!(button, MouseButton::Left) && self.pointer_down(x, y)
    }
    fn mouse_up(&mut self, button: MouseButton, x: f32, y: f32) -> bool {
        matches!(button, MouseButton::Left) && self.pointer_up(x, y)
    }
    fn double_click(&mut self, _button: MouseButton, _x: f32, _y: f32) -> bool {
        false
    }
    fn wheel(&mut self, delta: i32);
    fn wheel_horizontal(&mut self, _delta: i32) {}
    fn key(&mut self, vk: u16, shift: bool) -> bool;
    fn key_with_modifiers(&mut self, vk: u16, shift: bool, _ctrl: bool) -> bool {
        self.key(vk, shift)
    }
    fn key_input(&mut self, vk: u16, modifiers: Modifiers) -> bool {
        self.key_with_modifiers(vk, modifiers.shift, modifiers.ctrl)
    }
    fn insert_char(&mut self, ch: char) -> bool;
    #[cfg(feature = "file-drop")]
    fn accepts_file_drop(&self) -> bool {
        false
    }
    #[cfg(feature = "file-drop")]
    fn files_dropped(&mut self, _paths: Vec<PathBuf>) -> bool {
        false
    }
    fn paint(&mut self, target: &ID2D1HwndRenderTarget, fonts: &Fonts, w: f32, h: f32);
    fn idle(&mut self) -> bool {
        false
    }
    fn needs_flush(&self) -> bool {
        false
    }
    fn flush(&mut self) {}
    fn child_brush(&self) -> isize {
        0
    }
    fn sync_caption(&mut self, _hwnd: isize) {}
    fn on_presented(&mut self, _at: Instant) -> bool {
        false
    }
}

struct FramePacer {
    timer: HANDLE,
    armed: std::cell::Cell<bool>,
}

impl Drop for FramePacer {
    fn drop(&mut self) {
        // SAFETY: the timer was created by this process and is not waited on elsewhere.
        let _closed = unsafe { windows::Win32::Foundation::CloseHandle(self.timer) };
    }
}

impl FramePacer {
    fn open() -> windows::core::Result<Self> {
        // SAFETY: no name, so the timer is private to this process.
        let timer = unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )?
        };
        Ok(Self {
            timer,
            armed: std::cell::Cell::new(false),
        })
    }

    fn note_fired(&self) {
        self.armed.set(false);
    }

    fn arm(&self, micros: i64) {
        if self.armed.get() {
            return;
        }
        let due = -micros.max(1_000) * 10;
        // SAFETY: the timer handle is ours. A relative due time is a negative 100ns count.
        let armed = unsafe { SetWaitableTimer(self.timer, &due, 0, None, None, false) };
        if armed.is_ok() {
            self.armed.set(true);
        }
    }
}

fn ensure_shared() -> Result<(), String> {
    let exists = SHARED.with(|slot| slot.borrow().is_some());
    if exists {
        return Ok(());
    }
    let (factory, write, fonts) = create_draw()?;
    SHARED.with(|slot| {
        *slot.borrow_mut() = Some(SharedDraw {
            factory,
            write,
            fonts,
        });
    });
    Ok(())
}

fn init_window(mut scene: Box<dyn Scene>) -> Result<HWND, String> {
    ensure_shared()?;
    let dpi = primary_dpi();
    scene.set_dpi(dpi);
    scene.set_system_light(system_light());
    scene.set_system_contrast(system_contrast());
    let design = scene.design_size();
    let title = scene.title().to_owned();
    let class_name = scene.class_name().to_owned();
    #[cfg(feature = "file-drop")]
    let accepts_drop = scene.accepts_file_drop();
    let tokens_sig = scene.theme_tokens().and_then(font_sig);
    let custom_fonts = tokens_sig.as_ref().and_then(|_| {
        let tokens = scene.theme_tokens()?;
        SHARED.with(|slot| {
            let shared = slot.borrow();
            let write = &shared.as_ref()?.write;
            Fonts::open_with(
                write,
                &tokens.font_family,
                tokens.title_size,
                tokens.body_size,
                tokens.caption_size,
                tokens.mono_size,
            )
            .ok()
        })
    });
    #[cfg(feature = "backdrop")]
    let backdrop = scene.backdrop();

    let hwnd = create_window(&class_name, &title, design, dpi)?;
    #[cfg(feature = "file-drop")]
    if accepts_drop {
        // SAFETY: hwnd is a valid live window created on this thread.
        unsafe { DragAcceptFiles(hwnd, true) };
    }
    scene.attach(hwnd.0 as isize);
    let render_dpi = window_dpi(hwnd);
    scene.set_dpi(render_dpi);
    let dark_frame = scene.dark_caption();
    WINDOWS.with(|slot| {
        slot.borrow_mut().push((
            hwnd.0 as isize,
            WindowState {
                scene: Some(scene),
                target: None,
                custom_fonts,
                tokens_sig,
                render_dpi,
                last_tick: Instant::now(),
                tracking: false,
                pointer_dirty: false,
                dark_frame,
                #[cfg(feature = "backdrop")]
                backdrop,
                design,
                uia: Some(crate::ui::uia::AccessibilityBridge::new(hwnd.0 as isize)),
            },
        ));
    });
    #[cfg(feature = "backdrop")]
    apply_frame(hwnd, dark_frame, backdrop);
    #[cfg(not(feature = "backdrop"))]
    apply_frame(hwnd, dark_frame);
    // SAFETY: the window was just created on this thread.
    let shown = unsafe { ShowWindow(hwnd, SW_SHOW) };
    let _visible = shown.as_bool();
    apply_dpi(hwnd, design, render_dpi, None);
    Ok(hwnd)
}

/// Open the primary window and run the message loop until all windows close.
pub fn run_scene(scene: Box<dyn Scene>) -> Result<(), String> {
    enable_dpi();
    let _hwnd = init_window(scene)?;
    let pacer = FramePacer::open().map_err(|error| error.to_string())?;
    BEAT.with(|slot| slot.set(pacer.timer.0 as isize));
    pacer.arm(frame_micros(display_hz()));
    PACER.with(|slot| *slot.borrow_mut() = Some(pacer));
    pump()
}

/// Open an additional window sharing the active UI thread's message loop and
/// frame pacer. Must be called from the UI thread while `run_scene` is running.
pub fn open_scene(scene: Box<dyn Scene>) -> Result<isize, String> {
    let hwnd = init_window(scene)?;
    arm_beat();
    Ok(hwnd.0 as isize)
}

fn enable_dpi() {
    // SAFETY: process-wide, must run before any window. Failure means awareness is already set.
    let _aware =
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

fn primary_dpi() -> u32 {
    // SAFETY: the primary monitor handle is valid for this call. Outputs are locals.
    unsafe {
        let monitor = MonitorFromWindow(HWND::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut x = 0u32;
        let mut y = 0u32;
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_ok() && x >= 96 {
            return x;
        }
    }
    96
}

fn window_dpi(hwnd: HWND) -> u32 {
    // SAFETY: hwnd is a valid window created on this thread.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi >= 96 {
        dpi
    } else {
        96
    }
}

fn create_draw() -> Result<(ID2D1Factory, IDWriteFactory, Fonts), String> {
    let options = D2D1_FACTORY_OPTIONS::default();
    // SAFETY: options is a local. The factory is single-threaded, matching the window proc.
    let factory: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, Some(&options)) }
            .map_err(|error| error.to_string())?;
    // SAFETY: no extra options. The factory outlives every text format.
    let write: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
        .map_err(|error| error.to_string())?;
    let fonts = Fonts::open(&write).map_err(|error| error.to_string())?;
    Ok((factory, write, fonts))
}

fn create_window(
    class_name: &str,
    title: &str,
    design: (f32, f32),
    dpi: u32,
) -> Result<HWND, String> {
    let class = wide(class_name);
    let title = wide(title);
    // SAFETY: the module handle is the current exe. The class name outlives registration.
    let instance = unsafe { GetModuleHandleW(None) }.map_err(|error| error.to_string())?;
    // SAFETY: loads a system-defined cursor; the handle stays owned by the system.
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.map_err(|error| error.to_string())?;
    let window_class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
        lpfnWndProc: Some(wndproc),
        hInstance: instance.into(),
        hCursor: cursor,
        lpszClassName: PCWSTR(class.as_ptr()),
        ..Default::default()
    };
    // SAFETY: a zero atom means the class is already registered, which is fine on a second open.
    let _atom = unsafe { RegisterClassW(&window_class) };
    let (width, height) = outer_size(design.0, design.1, dpi);
    let (x, y) = center(width, height);
    // SAFETY: the class name and title are NUL-terminated and outlive the call.
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            x,
            y,
            width,
            height,
            None,
            HMENU::default(),
            instance,
            None,
        )
    }
    .map_err(|error| error.to_string())?;
    // SAFETY: a null rect invalidates the whole client area. The idle timer belongs to this window.
    let _marked = unsafe { InvalidateRect(hwnd, None, false) };
    // SAFETY: associates a timer with a window handle owned by this frame; the timer dies with the window.
    let _timer = unsafe { SetTimer(hwnd, IDLE_TIMER, 400, None) };
    Ok(hwnd)
}

fn live_hwnds() -> Vec<isize> {
    WINDOWS.with(|slot| slot.borrow().iter().map(|(raw, _)| *raw).collect())
}

fn pump() -> Result<(), String> {
    let mut message = MSG::default();
    loop {
        let beat = BEAT.with(std::cell::Cell::get);
        if beat != 0 {
            let handles = [HANDLE(beat as *mut core::ffi::c_void)];
            // SAFETY: the slice is the live waitable timer owned by PACER.
            let status = unsafe {
                MsgWaitForMultipleObjectsEx(
                    Some(&handles),
                    INFINITE,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                )
            };
            if status == WAIT_OBJECT_0 {
                PACER.with(|slot| {
                    if let Some(pacer) = slot.borrow().as_ref() {
                        pacer.note_fired();
                    }
                });
                for raw in live_hwnds() {
                    tick(HWND(raw as *mut core::ffi::c_void));
                }
            }
            loop {
                // SAFETY: message is a local. PM_REMOVE hands the message to us.
                let found = unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) };
                if !found.as_bool() {
                    break;
                }
                if message.message == WM_QUIT {
                    BEAT.with(|slot| slot.set(0));
                    return Ok(());
                }
                // SAFETY: message was filled by PeekMessageW above.
                unsafe {
                    let _translated = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            flush_scene();
            continue;
        }
        // SAFETY: message is a local. A zero return is WM_QUIT, negative is an error.
        let status = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if status.0 == 0 {
            return Ok(());
        }
        if status.0 < 0 {
            return Err("message loop terminated unexpectedly".to_owned());
        }
        // SAFETY: message was just filled by GetMessageW.
        unsafe {
            let _translated = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        flush_scene();
    }
}

fn flush_scene() {
    let pending: Vec<isize> = WINDOWS.with(|slot| {
        slot.borrow()
            .iter()
            .filter_map(|(raw, win)| {
                win.scene
                    .as_ref()
                    .is_some_and(|scene| scene.needs_flush())
                    .then_some(*raw)
            })
            .collect()
    });
    for raw in pending {
        let mut scene = WINDOWS.with(|slot| {
            find_window_mut(&mut slot.borrow_mut(), raw).and_then(|win| win.scene.take())
        });
        if let Some(scene) = scene.as_mut() {
            scene.flush();
        }
        WINDOWS.with(|slot| {
            if let Some(win) = find_window_mut(&mut slot.borrow_mut(), raw) {
                if win.scene.is_none() {
                    win.scene = scene;
                }
            }
        });
        let hwnd = HWND(raw as *mut core::ffi::c_void);
        let _ = sync_preferred_dpi(hwnd);
        invalidate(hwnd);
    }
}

/// Apply deferred operations only from Scene::flush, outside the host borrow.
pub(crate) fn window_commands(raw: isize, title: Option<&str>, minimize: bool, close: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowTextW, SC_MINIMIZE, WM_CLOSE, WM_SYSCOMMAND,
    };
    if raw == 0 {
        return;
    }
    let hwnd = HWND(raw as *mut core::ffi::c_void);
    if let Some(title) = title {
        let text = wide(title);
        // SAFETY: the title is NUL-terminated and lives through the synchronous call.
        let _updated = unsafe { SetWindowTextW(hwnd, PCWSTR(text.as_ptr())) };
    }
    if close || minimize {
        let (message, command) = if close {
            (WM_CLOSE, 0)
        } else {
            (WM_SYSCOMMAND, SC_MINIMIZE as usize)
        };
        // SAFETY: the host owns this HWND and the message carries no pointers.
        let _posted = unsafe { PostMessageW(hwnd, message, WPARAM(command), LPARAM(0)) };
    }
}

fn outer_size(dip_w: f32, dip_h: f32, dpi: u32) -> (i32, i32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: physical(dip_w, dpi),
        bottom: physical(dip_h, dpi),
    };
    // SAFETY: rect is a local. The style matches the window we create.
    let _adjusted = unsafe {
        AdjustWindowRectExForDpi(
            &mut rect,
            WS_OVERLAPPEDWINDOW,
            false,
            WINDOW_EX_STYLE::default(),
            dpi,
        )
    };
    let mut width = rect.right - rect.left;
    let mut height = rect.bottom - rect.top;
    // SAFETY: system metrics are process-wide screen sizes.
    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    // SAFETY: reads a global screen metric; the call takes no pointers.
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    width = width.min(screen_w - 48).max(1);
    height = height.min(screen_h - 64).max(1);
    (width, height)
}

fn center(width: i32, height: i32) -> (i32, i32) {
    // SAFETY: system metrics are process-wide screen sizes.
    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    // SAFETY: reads a global screen metric; the call takes no pointers.
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    ((screen_w - width) / 2, (screen_h - height) / 2)
}

fn apply_dpi(hwnd: HWND, design: (f32, f32), dpi: u32, origin: Option<RECT>) {
    let (width, height) = outer_size(design.0, design.1, dpi);
    let (x, y) = if let Some(rect) = origin {
        (rect.left, rect.top)
    } else {
        center(width, height)
    };
    // SAFETY: hwnd is a live window owned by this thread. SWP_NOZORDER keeps the z-order.
    let _moved = unsafe {
        SetWindowPos(
            hwnd,
            None,
            x,
            y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn frame_micros(hz: u32) -> i64 {
    1_000_000 / i64::from(hz.clamp(30, 144))
}

fn display_hz() -> u32 {
    // SAFETY: the device context is the screen. 60 is the fallback.
    unsafe {
        let dc = GetDC(None);
        let hz = GetDeviceCaps(dc, VREFRESH);
        let _released = ReleaseDC(None, dc);
        if hz > 0 {
            hz as u32
        } else {
            60
        }
    }
}

fn client_px(hwnd: HWND) -> (u32, u32) {
    let mut rect = RECT::default();
    // SAFETY: rect is a local. A failure leaves zeros, which the caller skips.
    let _read = unsafe { GetClientRect(hwnd, &mut rect) };
    (
        (rect.right - rect.left).max(0) as u32,
        (rect.bottom - rect.top).max(0) as u32,
    )
}

fn pointer(lparam: LPARAM, dpi: u32) -> (f32, f32) {
    let x = (lparam.0 & 0xffff) as u16 as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xffff) as u16 as i16 as i32;
    (to_dip(x, dpi), to_dip(y, dpi))
}

fn current_modifiers() -> Modifiers {
    // SAFETY: GetKeyState reads this UI thread's keyboard state.
    unsafe {
        Modifiers {
            shift: (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0,
            ctrl: (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0,
            alt: (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0,
            win: (GetKeyState(VK_LWIN.0 as i32) as u16 & 0x8000) != 0
                || (GetKeyState(VK_RWIN.0 as i32) as u16 & 0x8000) != 0,
        }
    }
}

#[cfg(feature = "file-drop")]
fn handle_drop_files(hwnd: HWND, wparam: WPARAM) {
    let hdrop = HDROP(wparam.0 as *mut core::ffi::c_void);
    // SAFETY: queries the number of dropped files from the shell HDROP handle.
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
    let mut paths = Vec::with_capacity(count as usize);
    for i in 0..count {
        // SAFETY: queries the UTF-16 length (excluding NUL) of entry `i`.
        let len = unsafe { DragQueryFileW(hdrop, i, None) } as usize;
        let mut buf = vec![0u16; len + 1];
        // SAFETY: buf is sized to hold the full path and NUL terminator.
        let got = unsafe { DragQueryFileW(hdrop, i, Some(&mut buf)) } as usize;
        buf.truncate(got.min(buf.len()));
        paths.push(PathBuf::from(String::from_utf16_lossy(&buf)));
    }
    // SAFETY: releases the shell HDROP allocation once all paths have been copied.
    unsafe { DragFinish(hdrop) };
    if paths.is_empty() {
        return;
    }
    let key = hwnd.0 as isize;
    let dirty = WINDOWS.with(|slot| {
        find_window_mut(&mut slot.borrow_mut(), key)
            .and_then(|win| win.scene.as_mut())
            .is_some_and(|scene| scene.files_dropped(paths))
    });
    if dirty {
        invalidate(hwnd);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let key = hwnd.0 as isize;
    if msg == WM_DESTROY {
        // SAFETY: the idle timer belongs to this window.
        let _stopped = unsafe { KillTimer(hwnd, IDLE_TIMER) };
        let removed = WINDOWS.with(|slot| {
            let mut list = slot.borrow_mut();
            list.iter()
                .position(|(id, _)| *id == key)
                .map(|pos| list.swap_remove(pos).1)
        });
        if let Some(mut win) = removed {
            drop(win.uia.take());
            win.target = None;
        }
        let empty = WINDOWS.with(|slot| slot.borrow().is_empty());
        if empty {
            paint::drop_brushes();
            SHARED.with(|slot| *slot.borrow_mut() = None);
            BEAT.with(|slot| slot.set(0));
            PACER.with(|slot| *slot.borrow_mut() = None);
            // SAFETY: the last window is closing; quit this thread's message loop.
            unsafe { PostQuitMessage(0) };
        }
        return LRESULT(0);
    }
    if msg == WM_SETFOCUS || msg == WM_KILLFOCUS {
        let focused = msg == WM_SETFOCUS;
        let events = WINDOWS.with(|slot| {
            find_window_mut(&mut slot.borrow_mut(), key)
                .and_then(|win| win.uia.as_mut())
                .and_then(|uia| uia.update_window_focus_state(focused))
        });
        if let Some(events) = events {
            events.raise();
        }
    }
    if msg == crate::ui::uia::ACTION_MESSAGE {
        let request = crate::ui::uia::take_action(lparam.0);
        let handled = request.as_ref().is_some_and(|request| {
            WINDOWS.with(|slot| {
                find_window_mut(&mut slot.borrow_mut(), key)
                    .and_then(|win| win.scene.as_mut())
                    .is_some_and(|scene| scene.accessibility_action(request.node, &request.action))
            })
        });
        if handled {
            invalidate(hwnd);
        }
        return LRESULT(0);
    }
    if msg == WM_GETOBJECT {
        let reply = WINDOWS.with(|slot| {
            let mut state = slot.borrow_mut();
            let win = find_window_mut(&mut state, key)?;
            win.uia.as_mut()?.get_object(wparam.0, lparam.0)
        });
        if let Some(reply) = reply {
            let result: accesskit_windows::LRESULT = reply.into();
            return LRESULT(result.0);
        }
    }
    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }
    if msg == WM_CTLCOLOREDIT {
        let brush = WINDOWS.with(|slot| {
            slot.try_borrow()
                .ok()
                .and_then(|guard| {
                    find_window(&guard, key)
                        .and_then(|win| win.scene.as_ref())
                        .map(|scene| scene.child_brush())
                })
                .unwrap_or(0)
        });
        if brush != 0 {
            return LRESULT(brush);
        }
    }
    if msg == WM_PAINT {
        paint_window(hwnd);
        return LRESULT(0);
    }
    if msg == WM_WAKE {
        tick(hwnd);
        invalidate(hwnd);
        return LRESULT(0);
    }
    if msg == WM_TIMER {
        let dirty = WINDOWS.with(|slot| {
            find_window_mut(&mut slot.borrow_mut(), key)
                .and_then(|win| win.scene.as_mut())
                .is_some_and(|scene| scene.idle())
        });
        if dirty {
            invalidate(hwnd);
        }
        return LRESULT(0);
    }
    if msg == WM_GETMINMAXINFO {
        // SAFETY: queries the dpi of a window this module created.
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let dpi = if dpi >= 96 { dpi } else { 96 };
        let Some((width, height)) = WINDOWS.with(|slot| {
            find_window(&slot.borrow(), key)
                .and_then(|win| win.scene.as_ref())
                .map(|scene| scene.min_size())
        }) else {
            // SAFETY: before the scene is attached, use the system's default limits.
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        };
        let info = lparam.0 as *mut MINMAXINFO;
        if !info.is_null() {
            // SAFETY: Windows passes a valid MINMAXINFO for this message on this thread.
            unsafe {
                (*info).ptMinTrackSize = POINT {
                    x: (width * dpi as f32 / 96.0).round() as i32,
                    y: (height * dpi as f32 / 96.0).round() as i32,
                };
            }
        }
        return LRESULT(0);
    }
    if msg == WM_SIZE {
        resize_target(hwnd);
        invalidate(hwnd);
        return LRESULT(0);
    }
    if msg == WM_DPICHANGED {
        on_dpi(hwnd, wparam, lparam);
        return LRESULT(0);
    }
    if msg == WM_SETTINGCHANGE {
        let light = system_light();
        let contrast = system_contrast();
        WINDOWS.with(|slot| {
            if let Some(win) = find_window_mut(&mut slot.borrow_mut(), key) {
                if let Some(scene) = win.scene.as_mut() {
                    scene.set_system_light(light);
                    scene.set_system_contrast(contrast);
                }
            }
        });
        invalidate(hwnd);
        return LRESULT(0);
    }
    if msg == WM_SETCURSOR {
        let text = WINDOWS.with(|slot| {
            find_window(&slot.borrow(), key)
                .and_then(|win| win.scene.as_ref())
                .is_some_and(|scene| scene.text_cursor())
        });
        if text {
            // SAFETY: IDC_IBEAM is a shared system cursor.
            if let Ok(cursor) = unsafe { LoadCursorW(None, IDC_IBEAM) } {
                // SAFETY: the cursor handle stays owned by the system.
                unsafe { SetCursor(cursor) };
                return LRESULT(1);
            }
        }
        let hand = WINDOWS.with(|slot| {
            find_window(&slot.borrow(), key)
                .and_then(|win| win.scene.as_ref())
                .is_some_and(|scene| scene.hand_cursor())
        });
        if hand {
            // SAFETY: IDC_HAND is a shared system cursor.
            if let Ok(cursor) = unsafe { LoadCursorW(None, IDC_HAND) } {
                // SAFETY: the cursor outlives the call.
                unsafe { SetCursor(cursor) };
                return LRESULT(1);
            }
        }
        // SAFETY: forwards the untouched message parameters to the default window procedure.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    #[cfg(feature = "file-drop")]
    if msg == WM_DROPFILES {
        handle_drop_files(hwnd, wparam);
        return LRESULT(0);
    }

    let inline_ime = matches!(
        msg,
        WM_IME_SETCONTEXT | WM_IME_STARTCOMPOSITION | WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION
    ) && WINDOWS.with(|slot| {
        find_window(&slot.borrow(), key)
            .and_then(|win| win.scene.as_ref())
            .is_some_and(|scene| scene.inline_ime())
    });
    if inline_ime && msg == WM_IME_SETCONTEXT {
        // SAFETY: preserve candidate UI while suppressing the native preedit window.
        return unsafe {
            DefWindowProcW(
                hwnd,
                msg,
                wparam,
                LPARAM(lparam.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize)),
            )
        };
    }
    if inline_ime
        && matches!(
            msg,
            WM_IME_STARTCOMPOSITION | WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION
        )
    {
        handle_ime(hwnd, msg, lparam);
        return LRESULT(0);
    }
    if msg == WM_IME_STARTCOMPOSITION || msg == WM_IME_COMPOSITION {
        sync_ime_window(hwnd);
    }

    if msg == WM_SYSKEYDOWN {
        let modifiers = current_modifiers();
        let handled = WINDOWS.with(|slot| {
            find_window_mut(&mut slot.borrow_mut(), key)
                .and_then(|win| win.scene.as_mut())
                .is_some_and(|scene| scene.key_input(wparam.0 as u16, modifiers))
        });
        if handled {
            invalidate(hwnd);
            return LRESULT(0);
        }
        // SAFETY: let Windows handle system chords like Alt+F4 when not consumed.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    if matches!(
        msg,
        WM_MOUSEMOVE
            | WM_LBUTTONDOWN
            | WM_LBUTTONUP
            | WM_LBUTTONDBLCLK
            | WM_RBUTTONDOWN
            | WM_RBUTTONUP
            | WM_MBUTTONDOWN
            | WM_MBUTTONUP
            | WM_MOUSEWHEEL
            | WM_MOUSEHWHEEL
            | WM_MOUSELEAVE
            | WM_KEYDOWN
            | WM_CHAR
            | WM_IME_CHAR
    ) {
        handle_input(hwnd, msg, wparam, lparam);
        return LRESULT(0);
    }
    // SAFETY: forwards the untouched message parameters to the default window procedure.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn on_dpi(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    let key = hwnd.0 as isize;
    let dpi = (wparam.0 as u32) & 0xffff;
    let dpi = if dpi >= 96 { dpi } else { 96 };
    // SAFETY: WM_DPICHANGED passes a pointer to a suggested RECT, valid for this call.
    let suggested = unsafe { *(lparam.0 as *const RECT) };
    let design = WINDOWS.with(|slot| {
        let mut guard = slot.borrow_mut();
        let win = find_window_mut(&mut guard, key)?;
        win.render_dpi = dpi;
        win.target = None;
        if let Some(scene) = win.scene.as_mut() {
            scene.set_dpi(dpi);
        }
        Some(win.design)
    });
    paint::drop_brushes();
    if let Some(design) = design {
        apply_dpi(hwnd, design, dpi, Some(suggested));
    }
    let _ = sync_preferred_dpi(hwnd);
    invalidate(hwnd);
}

fn sync_preferred_dpi(hwnd: HWND) -> bool {
    let key = hwnd.0 as isize;
    let found = WINDOWS.with(|slot| {
        let guard = slot.borrow();
        let win = find_window(&guard, key)?;
        Some((
            win.scene.as_ref()?.preferred_dpi()?.max(96),
            win.render_dpi,
            win.design,
        ))
    });
    let Some((desired, current, design)) = found else {
        return false;
    };
    if desired == current {
        return false;
    }
    WINDOWS.with(|slot| {
        if let Some(win) = find_window_mut(&mut slot.borrow_mut(), key) {
            win.render_dpi = desired;
            win.target = None;
        }
    });
    paint::drop_brushes();
    apply_dpi(hwnd, design, desired, None);
    invalidate(hwnd);
    true
}

fn handle_input(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
    let key = hwnd.0 as isize;
    let dpi = WINDOWS.with(|slot| {
        find_window(&slot.borrow(), key)
            .map(|win| win.render_dpi)
            .unwrap_or(96)
    });
    let (x, y) = pointer(lparam, dpi);
    if msg == WM_LBUTTONDOWN {
        let inline = WINDOWS.with(|slot| {
            find_window(&slot.borrow(), key)
                .and_then(|win| win.scene.as_ref())
                .is_some_and(|scene| scene.inline_ime())
        });
        if inline {
            // SAFETY: this is the window's own context, released before borrowing the scene.
            unsafe {
                let context = ImmGetContext(hwnd);
                if !context.is_invalid() {
                    if ImmGetCompositionStringW(context, GCS_COMPSTR, None, 0) > 0 {
                        let _cancelled = ImmNotifyIME(context, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
                    }
                    let _released = ImmReleaseContext(hwnd, context);
                }
            }
        }
        // SAFETY: hwnd is this thread's live window.
        unsafe {
            let _focused = SetFocus(hwnd);
            SetCapture(hwnd);
        }
    } else if msg == WM_LBUTTONUP {
        // SAFETY: balance the capture taken on button down.
        let _released = unsafe { ReleaseCapture() };
    }
    let dirty = WINDOWS.with(|slot| {
        let mut guard = slot.borrow_mut();
        let Some(win) = find_window_mut(&mut guard, key) else {
            return false;
        };
        let Some(scene) = win.scene.as_mut() else {
            return false;
        };
        let changed = match msg {
            WM_MOUSEMOVE => {
                if !win.tracking {
                    let mut event = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    // SAFETY: event is a local describing this window.
                    let _tracked = unsafe { TrackMouseEvent(&mut event) };
                    win.tracking = true;
                }
                scene.pointer_move(x, y)
            }
            WM_MOUSELEAVE => {
                win.tracking = false;
                scene.pointer_leave();
                true
            }
            WM_LBUTTONDOWN => scene.mouse_down(MouseButton::Left, x, y),
            WM_LBUTTONUP => scene.mouse_up(MouseButton::Left, x, y),
            WM_LBUTTONDBLCLK => scene.double_click(MouseButton::Left, x, y),
            WM_RBUTTONDOWN => scene.mouse_down(MouseButton::Right, x, y),
            WM_RBUTTONUP => scene.mouse_up(MouseButton::Right, x, y),
            WM_MBUTTONDOWN => scene.mouse_down(MouseButton::Middle, x, y),
            WM_MBUTTONUP => scene.mouse_up(MouseButton::Middle, x, y),
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xffff) as u16 as i16 as i32;
                scene.wheel(delta);
                true
            }
            WM_MOUSEHWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xffff) as u16 as i16 as i32;
                scene.wheel_horizontal(delta);
                true
            }
            WM_KEYDOWN => {
                let modifiers = current_modifiers();
                scene.key_input(wparam.0 as u16, modifiers)
            }
            WM_CHAR | WM_IME_CHAR => {
                let ch = char::from_u32(wparam.0 as u32).unwrap_or('\0');
                if ch == '\0' || ch.is_control() {
                    false
                } else {
                    scene.insert_char(ch)
                }
            }
            _ => false,
        };
        let repaint = changed || scene.wants_frames();
        if repaint
            && matches!(msg, WM_MOUSEMOVE | WM_MOUSELEAVE)
            && PACER.with(|slot| slot.borrow().as_ref().is_some_and(|p| p.armed.get()))
        {
            win.pointer_dirty = true;
            return false;
        }
        repaint
    });
    if !sync_preferred_dpi(hwnd) && dirty {
        invalidate(hwnd);
    }
}

fn handle_ime(hwnd: HWND, msg: u32, lparam: LPARAM) {
    let mut committed = None;
    let mut preview = String::new();
    let mut cursor = 0;
    if msg == WM_IME_COMPOSITION {
        // SAFETY: the context belongs to this window and buffers are sized from IMM.
        unsafe {
            let context = ImmGetContext(hwnd);
            if !context.is_invalid() {
                let read = |kind| {
                    let bytes = ImmGetCompositionStringW(context, kind, None, 0);
                    if bytes <= 0 || bytes > 65536 {
                        return Vec::<u16>::new();
                    }
                    let mut units = vec![0u16; bytes as usize / 2];
                    let got = ImmGetCompositionStringW(
                        context,
                        kind,
                        Some(units.as_mut_ptr().cast()),
                        (units.len() * 2) as u32,
                    );
                    units.truncate((got.max(0) as usize / 2).min(units.len()));
                    units
                };
                if lparam.0 & GCS_RESULTSTR.0 as isize != 0 {
                    committed = Some(String::from_utf16_lossy(&read(GCS_RESULTSTR)));
                }
                if committed.is_none() || lparam.0 & GCS_COMPSTR.0 as isize != 0 {
                    let units = read(GCS_COMPSTR);
                    let offset =
                        ImmGetCompositionStringW(context, GCS_CURSORPOS, None, 0).max(0) as usize;
                    cursor = String::from_utf16_lossy(&units[..offset.min(units.len())])
                        .chars()
                        .count();
                    preview = String::from_utf16_lossy(&units);
                }
                let _released = ImmReleaseContext(hwnd, context);
            }
        }
    }
    let key = hwnd.0 as isize;
    WINDOWS.with(|slot| {
        if let Some(scene) =
            find_window_mut(&mut slot.borrow_mut(), key).and_then(|win| win.scene.as_mut())
        {
            if let Some(text) = committed {
                scene.ime_commit(&text);
            }
            scene.ime_preedit(&preview, cursor);
        }
    });
    sync_ime_window(hwnd);
    IME_DIRTY.with(|dirty| dirty.set(true));
    invalidate(hwnd);
}

fn sync_ime_window(hwnd: HWND) {
    let key = hwnd.0 as isize;
    let found = WINDOWS.with(|slot| {
        let guard = slot.borrow();
        let win = find_window(&guard, key)?;
        let caret = win.scene.as_ref()?.ime_caret()?;
        let mut font = LOGFONTW::default();
        let shared_guard = SHARED.with(|s| {
            let b = s.borrow();
            b.as_ref().map(|sh| sh.fonts.body.clone())
        });
        let body = win
            .custom_fonts
            .as_ref()
            .map(|f| &f.body)
            .or(shared_guard.as_ref())?;
        // SAFETY: the text format is live; buffer includes room for NUL.
        unsafe {
            font.lfHeight = -physical(body.GetFontSize(), win.render_dpi).max(1);
            font.lfWeight = body.GetFontWeight().0;
            if body.GetFontFamilyName(&mut font.lfFaceName).is_err() {
                return None;
            }
        }
        Some((
            caret,
            win.render_dpi,
            font,
            win.scene.as_ref()?.inline_ime(),
        ))
    });
    let Some((caret, dpi, font, inline)) = found else {
        return;
    };
    let x = physical(caret.x, dpi);
    let top = physical(caret.y, dpi);
    let below = physical(caret.bottom(), dpi) + physical(2.0, dpi);
    // SAFETY: hwnd is this module's window; IMM context is balanced and locals outlive calls.
    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc.is_invalid() {
            return;
        }
        if !inline {
            let _font = ImmSetCompositionFontW(himc, &font);
            let composition = COMPOSITIONFORM {
                dwStyle: CFS_POINT,
                ptCurrentPos: POINT { x, y: top },
                rcArea: RECT::default(),
            };
            let _composition = ImmSetCompositionWindow(himc, &composition);
        }
        let candidate = CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_EXCLUDE,
            ptCurrentPos: POINT { x, y: below },
            rcArea: RECT {
                left: x,
                top,
                right: x + physical(caret.w, dpi).max(1),
                bottom: below,
            },
        };
        let _candidate = ImmSetCandidateWindow(himc, &candidate);
        let _released = ImmReleaseContext(hwnd, himc);
    }
}

fn tick(hwnd: HWND) {
    let key = hwnd.0 as isize;
    let now = Instant::now();
    let still = WINDOWS.with(|slot| {
        let mut guard = slot.borrow_mut();
        let Some(win) = find_window_mut(&mut guard, key) else {
            return false;
        };
        let elapsed = now.saturating_duration_since(win.last_tick).as_secs_f32();
        let dt = if elapsed > 0.05 {
            1.0 / 60.0
        } else {
            elapsed.max(0.001)
        };
        win.last_tick = now;
        let pointer_dirty = std::mem::take(&mut win.pointer_dirty);
        win.scene.as_mut().is_some_and(|scene| scene.frame(dt)) || pointer_dirty
    });
    if still {
        invalidate(hwnd);
    }
}

fn invalidate(hwnd: HWND) {
    // SAFETY: a null rect invalidates the whole client area.
    let _marked = unsafe { InvalidateRect(hwnd, None, false) };
    arm_beat();
}

fn arm_beat() {
    PACER.with(|slot| {
        if let Some(pacer) = slot.borrow().as_ref() {
            if !pacer.armed.get() {
                pacer.arm(frame_micros(display_hz()));
            }
        }
    });
}

fn resize_target(hwnd: HWND) {
    let key = hwnd.0 as isize;
    let (w, h) = client_px(hwnd);
    if w == 0 || h == 0 {
        return;
    }
    WINDOWS.with(|slot| {
        let mut guard = slot.borrow_mut();
        let Some(win) = find_window_mut(&mut guard, key) else {
            return;
        };
        if let Some(target) = win.target.clone() {
            let size = D2D_SIZE_U {
                width: w,
                height: h,
            };
            // SAFETY: size is the current client area of this target's window.
            if unsafe { target.Resize(&size) }.is_ok() {
                // SAFETY: dpi matches the window that owns the target.
                unsafe { target.SetDpi(win.render_dpi as f32, win.render_dpi as f32) };
                return;
            }
            win.target = None;
            paint::drop_brushes();
        }
    });
}

fn paint_window(hwnd: HWND) {
    let key = hwnd.0 as isize;
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: BeginPaint and EndPaint are paired on this HWND.
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    let (quit, events) = WINDOWS.with(|slot| {
        let mut guard = slot.borrow_mut();
        let Some(win) = find_window_mut(&mut guard, key) else {
            return (false, None);
        };
        if ensure_target(win, hwnd).is_err() {
            return (false, None);
        }
        let Some(target) = win.target.clone() else {
            return (false, None);
        };
        let (px_w, px_h) = client_px(hwnd);
        let mut used = 0.0f32;
        let mut ignored = 0.0f32;
        // SAFETY: fills two out-parameters of a render target owned by this window.
        unsafe { target.GetDpi(&mut used, &mut ignored) };
        let dpi = if used >= 96.0 {
            used.round() as u32
        } else {
            win.render_dpi.max(96)
        };
        // SAFETY: force the target onto the DPI we lay out with.
        unsafe { target.SetDpi(dpi as f32, dpi as f32) };
        if dpi != win.render_dpi {
            win.render_dpi = dpi;
            if let Some(scene) = win.scene.as_mut() {
                scene.set_dpi(dpi);
            }
        }
        let width = to_dip(px_w as i32, dpi);
        let height = to_dip(px_h as i32, dpi);
        let next_sig = win
            .scene
            .as_ref()
            .and_then(|scene| scene.theme_tokens())
            .and_then(font_sig);
        if next_sig != win.tokens_sig {
            win.custom_fonts = next_sig.as_ref().and_then(|_| {
                let tokens = win.scene.as_ref()?.theme_tokens()?;
                SHARED.with(|slot| {
                    let shared = slot.borrow();
                    let write = &shared.as_ref()?.write;
                    Fonts::open_with(
                        write,
                        &tokens.font_family,
                        tokens.title_size,
                        tokens.body_size,
                        tokens.caption_size,
                        tokens.mono_size,
                    )
                    .ok()
                })
            });
            win.tokens_sig = next_sig;
        }
        // SAFETY: BeginDraw and EndDraw are paired.
        unsafe { target.BeginDraw() };
        SHARED.with(|s| {
            let shared = s.borrow();
            let Some(shared) = shared.as_ref() else {
                return;
            };
            let fonts = win.custom_fonts.as_ref().unwrap_or(&shared.fonts);
            if let Some(scene) = win.scene.as_mut() {
                scene.paint(&target, fonts, width, height);
            }
        });
        let events = win.uia.as_mut().and_then(|uia| {
            win.scene
                .as_ref()
                .and_then(|scene| uia.publish(win.render_dpi, scene.title(), scene.accessibility()))
        });
        // SAFETY: balances BeginDraw.
        let presented = if unsafe { target.EndDraw(None, None) }.is_err() {
            win.target = None;
            paint::drop_brushes();
            None
        } else {
            Some(Instant::now())
        };
        let dark = win.scene.as_ref().is_some_and(|scene| scene.dark_caption());
        #[cfg(feature = "backdrop")]
        {
            let backdrop = win
                .scene
                .as_ref()
                .map_or(Backdrop::None, |scene| scene.backdrop());
            if dark != win.dark_frame || backdrop != win.backdrop {
                win.dark_frame = dark;
                win.backdrop = backdrop;
                apply_frame(hwnd, dark, backdrop);
            }
        }
        #[cfg(not(feature = "backdrop"))]
        if dark != win.dark_frame {
            win.dark_frame = dark;
            apply_frame(hwnd, dark);
        }
        if let Some(scene) = win.scene.as_mut() {
            scene.sync_caption(hwnd.0 as isize);
            if scene.wants_frames() {
                arm_beat();
            }
        }
        (
            presented.is_some_and(|at| {
                win.scene
                    .as_mut()
                    .is_some_and(|scene| scene.on_presented(at))
            }),
            events,
        )
    });
    if let Some(events) = events {
        events.raise();
    }
    if quit {
        // SAFETY: close only this window instead of tearing down sibling windows.
        let _posted = unsafe {
            PostMessageW(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        };
    }
    if !hdc.is_invalid() {
        // SAFETY: ps was filled by BeginPaint for this exact WM_PAINT.
        let _ended = unsafe { EndPaint(hwnd, &ps) };
    }
    if IME_DIRTY.with(|dirty| dirty.replace(false)) {
        sync_ime_window(hwnd);
    }
}

fn ensure_target(win: &mut WindowState, hwnd: HWND) -> Result<(), String> {
    let (w, h) = client_px(hwnd);
    if w == 0 || h == 0 {
        return Err("window is not shown yet".to_owned());
    }
    if win.target.is_some() {
        return Ok(());
    }
    let dpi = win.render_dpi as f32;
    let render = D2D1_RENDER_TARGET_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        },
        dpiX: dpi,
        dpiY: dpi,
        ..Default::default()
    };
    let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
        hwnd,
        pixelSize: D2D_SIZE_U {
            width: w,
            height: h,
        },
        presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
    };
    let factory = SHARED
        .with(|slot| slot.borrow().as_ref().map(|s| s.factory.clone()))
        .ok_or_else(|| "graphics factory unavailable".to_owned())?;
    // SAFETY: hwnd is a live window. Both property structs outlive the call.
    let target = unsafe { factory.CreateHwndRenderTarget(&render, &hwnd_props) }
        .map_err(|error| error.to_string())?;
    // SAFETY: grayscale avoids ClearType fringes on the theme background.
    unsafe { target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE) };
    win.target = Some(target);
    Ok(())
}

#[cfg(feature = "backdrop")]
fn apply_frame(hwnd: HWND, dark: bool, backdrop: Backdrop) {
    apply_frame_base(hwnd, dark);
    let kind: DWM_SYSTEMBACKDROP_TYPE = match backdrop {
        Backdrop::None => DWMSBT_NONE,
        Backdrop::Mica => DWMSBT_MAINWINDOW,
        Backdrop::MicaAlt => DWMSBT_TABBEDWINDOW,
        Backdrop::Acrylic => DWMSBT_TRANSIENTWINDOW,
    };
    // SAFETY: documented DWM attribute on Windows 11; ignored gracefully on older OS versions.
    let _backdrop = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &kind as *const DWM_SYSTEMBACKDROP_TYPE as *const core::ffi::c_void,
            std::mem::size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        )
    };
}

#[cfg(not(feature = "backdrop"))]
fn apply_frame(hwnd: HWND, dark: bool) {
    apply_frame_base(hwnd, dark);
}

fn apply_frame_base(hwnd: HWND, dark: bool) {
    let dark_value: windows::Win32::Foundation::BOOL = dark.into();
    let corner = DWMWCP_ROUND;
    // SAFETY: both attributes are documented DWM window attributes. Failure is cosmetic.
    unsafe {
        let _dark = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_value as *const windows::Win32::Foundation::BOOL as *const core::ffi::c_void,
            std::mem::size_of::<windows::Win32::Foundation::BOOL>() as u32,
        );
        let _corner = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const DWM_WINDOW_CORNER_PREFERENCE as *const core::ffi::c_void,
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{frame_micros, tick, FramePacer, HWND, PACER, WAIT_OBJECT_0};

    #[test]
    fn idle_worker_wake_preserves_the_pending_frame() -> windows::core::Result<()> {
        let pacer = FramePacer::open()?;
        pacer.arm(7_000);
        PACER.with(|slot| *slot.borrow_mut() = Some(pacer));
        tick(HWND::default());
        if let Some(pacer) = PACER.with(|slot| slot.borrow_mut().take()) {
            // SAFETY: the local pacer owns this timer for the entire wait.
            let status = unsafe {
                windows::Win32::System::Threading::WaitForSingleObject(pacer.timer, 1000)
            };
            assert_eq!(status, WAIT_OBJECT_0);
        }
        Ok(())
    }

    #[test]
    fn frame_period_tracks_refresh_without_high_refresh_divisor_cliffs() {
        assert_eq!(frame_micros(0), 33_333);
        assert_eq!(frame_micros(60), 16_666);
        assert_eq!(frame_micros(90), 11_111);
        assert_eq!(frame_micros(100), 10_000);
        assert_eq!(frame_micros(120), 8_333);
        for hz in [144, 165, 216, 240, 280] {
            assert_eq!(frame_micros(hz), 6_944);
        }
    }
}
