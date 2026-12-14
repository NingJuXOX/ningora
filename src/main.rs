#![windows_subsystem = "windows"]

fn main() {
    if let Err(error) = ningora::run() {
        ningora::show_error(&error);
    }
}
