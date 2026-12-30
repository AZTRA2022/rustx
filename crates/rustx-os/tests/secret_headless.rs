//! A headless run keeps its secrets in memory. Its own test binary: the
//! environment variable it sets reaches no other test.

#[test]
fn a_headless_run_keeps_its_secrets_in_memory() {
    // SAFETY: the only test in this binary; no other thread reads the
    // environment yet.
    unsafe { std::env::set_var("RUSTX_HEADLESS", "frames 1") };
    rustx_os::secret::store("rustx test", "nobody", "s3cret").unwrap();
    assert_eq!(
        rustx_os::secret::fetch("rustx test", "nobody")
            .unwrap()
            .as_deref(),
        Some("s3cret")
    );
    rustx_os::secret::forget("rustx test", "nobody").unwrap();
    assert_eq!(
        rustx_os::secret::fetch("rustx test", "nobody").unwrap(),
        None
    );
}
