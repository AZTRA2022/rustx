//! A 300 ms tone on the default output: `cargo run -p rustx-os --features sound --example sound`.
fn main() -> Result<(), rustx_os::OsError> {
    let started = std::time::Instant::now();
    let playing =
        rustx_os::devices::sound::play(rustx_os::sound::tone(880.0, 300, 48_000), 48_000, 1)?;
    playing.wait();
    println!("played in {:?}", started.elapsed());
    Ok(())
}
