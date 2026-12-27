// Ngăn cửa sổ console xuất hiện trong bản release trên Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    claude_project_desk_lib::run()
}
