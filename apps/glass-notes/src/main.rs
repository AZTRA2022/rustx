//! A note in a frosted-glass window.
//!
//! The window has no frame and no background (`transparent`): the panel,
//! its rounded corners and its tint are the page's. Where the compositor
//! can (KWin), what is behind is blurred too (`blur_behind`); elsewhere
//! the tint alone keeps the text readable.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use rustx::{App, Config};
use rustx::menu::{popup, Item,application};
#[rustx::main]
fn main() -> Result<(), rustx::Error> {
    let app = App::new(
        Config::new("Notes")
            .size(760, 600)
            .frameless()
            .blur_behind(),
    )?;
    app.run()
}
