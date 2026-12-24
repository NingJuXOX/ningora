//! Optional native Windows COM file and folder dialogs (`file-dialog` feature).
use std::path::PathBuf;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog,
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};

struct ComGuard {
    uninit: bool,
}

impl ComGuard {
    fn enter() -> Option<Self> {
        // SAFETY: initializes COM STA on the current thread; CoUninitialize
        // runs only when the return code is S_OK or S_FALSE.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr.is_ok() {
            Some(Self { uninit: true })
        } else {
            // RPC_E_CHANGED_MODE means COM is already initialized differently on this thread.
            Some(Self { uninit: false })
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.uninit {
            // SAFETY: balanced with a successful CoInitializeEx on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn run_dialog(
    dialog: &IFileDialog,
    owner_hwnd: isize,
    title: &str,
    default_name: Option<&str>,
    filters: &[(&str, &str)],
    pick_folders: bool,
) -> Option<PathBuf> {
    let title_w = wide(title);
    // SAFETY: dialog is a valid COM object; title_w is NUL-terminated for this call.
    if !title.is_empty() && unsafe { dialog.SetTitle(PCWSTR(title_w.as_ptr())) }.is_err() {
        return None;
    }
    if pick_folders {
        // SAFETY: updates the filesystem + folder-picker flags on the local dialog.
        let mut opts = unsafe { dialog.GetOptions() }.ok()?;
        opts |= FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM;
        // SAFETY: writes back the updated options mask to the local dialog.
        unsafe { dialog.SetOptions(opts) }.ok()?;
    } else {
        // SAFETY: restrict picks to real filesystem paths.
        if let Ok(opts) = unsafe { dialog.GetOptions() } {
            // SAFETY: writes back the updated options mask to the local dialog.
            let _set = unsafe { dialog.SetOptions(opts | FOS_FORCEFILESYSTEM) };
        }
    }
    if let Some(name) = default_name {
        if !name.is_empty() {
            let name_w = wide(name);
            // SAFETY: name_w is NUL-terminated and outlives SetFileName.
            let _named = unsafe { dialog.SetFileName(PCWSTR(name_w.as_ptr())) };
        }
    }
    let storage: Vec<(Vec<u16>, Vec<u16>)> = filters
        .iter()
        .map(|(label, pattern)| (wide(label), wide(pattern)))
        .collect();
    let specs: Vec<COMDLG_FILTERSPEC> = storage
        .iter()
        .map(|(label, pattern)| COMDLG_FILTERSPEC {
            pszName: PCWSTR(label.as_ptr()),
            pszSpec: PCWSTR(pattern.as_ptr()),
        })
        .collect();
    if !specs.is_empty() {
        // SAFETY: specs and the backing UTF-16 buffers outlive SetFileTypes.
        let _typed = unsafe { dialog.SetFileTypes(&specs) };
    }
    let owner = HWND(owner_hwnd as *mut core::ffi::c_void);
    // SAFETY: displays the modal shell dialog owned by owner (or unowned if null).
    if unsafe { dialog.Show(owner) }.is_err() {
        return None;
    }
    // SAFETY: retrieves the user's chosen shell item from the local dialog.
    let item = unsafe { dialog.GetResult() }.ok()?;
    // SAFETY: requests a heap-allocated filesystem path string owned by us.
    let pwstr = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }.ok()?;
    // SAFETY: pwstr is a valid NUL-terminated UTF-16 string until CoTaskMemFree.
    let path = unsafe { pwstr.to_string() }.ok().map(PathBuf::from);
    // SAFETY: frees the buffer allocated by GetDisplayName.
    unsafe { CoTaskMemFree(Some(pwstr.as_ptr() as *const core::ffi::c_void)) };
    path
}

/// Show a native Windows file-open dialog and return the chosen path, if any.
pub fn open_file(owner_hwnd: isize, title: &str, filters: &[(&str, &str)]) -> Option<PathBuf> {
    let _com = ComGuard::enter()?;
    // SAFETY: creates a standard shell FileOpenDialog COM instance.
    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL) }.ok()?;
    run_dialog(&dialog.into(), owner_hwnd, title, None, filters, false)
}

/// Show a native Windows file-save dialog and return the chosen path, if any.
pub fn save_file(
    owner_hwnd: isize,
    title: &str,
    default_name: &str,
    filters: &[(&str, &str)],
) -> Option<PathBuf> {
    let _com = ComGuard::enter()?;
    // SAFETY: creates a standard shell FileSaveDialog COM instance.
    let dialog: IFileSaveDialog =
        unsafe { CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL) }.ok()?;
    run_dialog(
        &dialog.into(),
        owner_hwnd,
        title,
        Some(default_name),
        filters,
        false,
    )
}

/// Show a native Windows folder-picker dialog and return the chosen path, if any.
pub fn pick_folder(owner_hwnd: isize, title: &str) -> Option<PathBuf> {
    let _com = ComGuard::enter()?;
    // SAFETY: creates a standard shell FileOpenDialog COM instance configured for folders.
    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL) }.ok()?;
    run_dialog(&dialog.into(), owner_hwnd, title, None, &[], true)
}
