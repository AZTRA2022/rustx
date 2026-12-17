//! The counter, in rustx: native engine (Blitz, Vello CPU, softbuffer).
use rustx::{App, Config};

#[rustx::main]
fn main() -> Result<(), rustx::Error> {
    App::new(Config::new("Counter").size(360, 240))?.run()
}
