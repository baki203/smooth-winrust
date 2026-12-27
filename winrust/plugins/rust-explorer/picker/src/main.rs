//! The file dialogs without the file manager, for trying them out; installed, rust-explorer.exe does this.
#![windows_subsystem = "windows"]

fn main() {
    if !winrust_picker::companion::start() { winrust_picker::companion::listen(); }
}
