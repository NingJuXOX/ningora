//! Windows clipboard helpers (CF_UNICODETEXT). Business-free: text in, text out.

use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

const CF_UNICODETEXT: u32 = 13;
const MAX_TEXT_UNITS: usize = 200_000;

thread_local! {
    // Library tests never touch the desktop clipboard. Downstream TestApp
    // instances supply a separate buffer for each simulated window.
    pub(crate) static MEMORY: std::cell::RefCell<Option<String>> = const {
        std::cell::RefCell::new(if cfg!(test) { Some(String::new()) } else { None })
    };
}

/// Copy `text` to the clipboard as CF_UNICODETEXT. Returns false when the
/// clipboard could not be opened or the data could not be set.
pub fn copy(text: &str) -> bool {
    if MEMORY.with(|slot| {
        if let Some(buffer) = slot.borrow_mut().as_mut() {
            text.clone_into(buffer);
            true
        } else {
            false
        }
    }) {
        return true;
    }
    let Some(_clipboard) = ClipboardGuard::open() else {
        return false;
    };
    let mut units: Vec<u16> = text.encode_utf16().collect();
    units.push(0);
    // SAFETY: emptying the clipboard of the thread that just opened it needs
    // no further preconditions.
    let _cleared = unsafe { EmptyClipboard() };
    // SAFETY: the requested size is the byte length of the buffer written below.
    let Ok(global) = (unsafe { GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) }) else {
        return false;
    };
    if global.0.is_null() {
        return false;
    }
    // SAFETY: the handle was just allocated above and is not locked yet.
    let ptr = unsafe { GlobalLock(global) };
    if ptr.is_null() {
        return false;
    }
    // SAFETY: the lock above returned a writable buffer of at least
    // `units.len() * 2` bytes, and `units` is alive until the copy finishes.
    unsafe { std::ptr::copy_nonoverlapping(units.as_ptr(), ptr.cast(), units.len()) };
    // SAFETY: the pointer was obtained from GlobalLock on this thread.
    let _unlocked = unsafe { GlobalUnlock(global) };
    // SAFETY: ownership of the global memory moves to the clipboard, which
    // frees it; the buffer holds a null-terminated UTF-16 string.
    unsafe { SetClipboardData(CF_UNICODETEXT, HANDLE(global.0)) }.is_ok()
}

/// Read the clipboard's CF_UNICODETEXT text. Returns None when absent or empty.
pub fn text() -> Option<String> {
    if let Some(text) = MEMORY.with(|slot| slot.borrow().clone()) {
        return (!text.is_empty()).then_some(text);
    }
    let _clipboard = ClipboardGuard::open()?;
    // SAFETY: the clipboard is open on this thread; a missing entry is reported
    // as an error instead of a dangling handle.
    let handle = unsafe { GetClipboardData(CF_UNICODETEXT) }.ok()?;
    let global = HGLOBAL(handle.0);
    // SAFETY: the handle belongs to the clipboard and stays valid while it is
    // open, which the guard guarantees for this scope.
    let ptr = unsafe { GlobalLock(global) };
    if ptr.is_null() {
        return None;
    }
    let mut units = Vec::new();
    let mut cursor = ptr as *const u16;
    // SAFETY: CF_UNICODETEXT is a null-terminated UTF-16 buffer owned by the
    // clipboard; the loop stops at the terminator and the length cap.
    unsafe {
        while *cursor != 0 {
            units.push(*cursor);
            cursor = cursor.add(1);
            if units.len() > MAX_TEXT_UNITS {
                break;
            }
        }
    }
    // SAFETY: the pointer came from GlobalLock above; the clipboard still owns
    // the underlying memory.
    let _unlocked = unsafe { GlobalUnlock(global) };
    let text = String::from_utf16_lossy(&units);
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Keeps the clipboard open for as long as it exists and closes it on every
/// exit path, including the early returns above.
struct ClipboardGuard;

impl ClipboardGuard {
    fn open() -> Option<Self> {
        // SAFETY: OpenClipboard takes no pointers and only succeeds when the
        // clipboard is free; success is what the guard owns and closes again.
        unsafe { OpenClipboard(None) }.ok().map(|()| Self)
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: the guard exists only after a successful OpenClipboard on
        // this thread, and it is dropped exactly once.
        let _closed = unsafe { CloseClipboard() };
    }
}
