// No console window next to the launcher in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    rogue_revival_lib::run();
}
