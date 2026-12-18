#![windows_subsystem = "windows"]

mod gallery;
mod host;

fn main() {
    if let Err(error) = host::run() {
        host::show_error(&error);
    }
}
