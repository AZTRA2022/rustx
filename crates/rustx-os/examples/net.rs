//! What `rustx_os::net` reads on this machine: `cargo run -p rustx-os --example net`.
fn main() -> Result<(), rustx_os::OsError> {
    println!("{:?}", rustx_os::net::network()?);
    for card in rustx_os::net::interfaces()? {
        println!("{card:#?}");
        if let Some(w) = &card.wifi {
            println!("  band: {:?}", w.band().map(|b| b.to_string()));
        }
    }
    Ok(())
}
