//! `tableston-run.exe <action>`: runs one action without a console window (for PhoneBox keys).
#![windows_subsystem = "windows"]
mod actions;

fn main() {
    let name = std::env::args().nth(1).unwrap_or_default();
    std::process::exit(i32::from(actions::run(&name).is_err()));
}
