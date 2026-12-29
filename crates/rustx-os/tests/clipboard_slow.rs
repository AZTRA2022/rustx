//! A clipboard helper that never answers does not freeze the caller.
//!
//! A fake `xclip` that sleeps 10 s is put first on `PATH`; reading and
//! writing the clipboard must each come back with an error within 1.5 s,
//! the helper killed. Alone in its own test binary, because it changes
//! `PATH` for the whole process.

#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

use rustx_os::clipboard;

#[test]
fn a_helper_that_hangs_is_stopped_and_the_call_returns() {
    let dir = std::env::temp_dir().join(format!("rustx-slow-xclip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let fake = dir.join("xclip");
    std::fs::write(&fake, "#!/bin/sh\nsleep 10\n").expect("the fake xclip");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![dir.clone()];
    paths.extend(std::env::split_paths(&path));
    // SAFETY: the only test in this binary; no other thread reads the
    // environment while it is changed.
    unsafe {
        std::env::set_var("PATH", std::env::join_paths(paths).expect("a PATH"));
        std::env::remove_var("WAYLAND_DISPLAY");
        std::env::remove_var("RUSTX_HEADLESS");
        std::env::set_var("DISPLAY", ":0");
    }

    let started = Instant::now();
    let read = clipboard::text();
    let took = started.elapsed();
    assert!(took < Duration::from_millis(1500), "reading took {took:?}");
    let said = read.expect_err("a hanging helper is an error");
    assert!(said.to_string().contains("did not answer"), "{said}");

    let started = Instant::now();
    let written = clipboard::set_text("hello");
    let took = started.elapsed();
    assert!(took < Duration::from_millis(1500), "writing took {took:?}");
    assert!(written.is_err());

    // The helpers were killed: no fake `xclip` shell is left running.
    std::thread::sleep(Duration::from_millis(100));
    let left = std::process::Command::new("pgrep")
        .args(["-f", &fake.display().to_string()])
        .output();
    let _ = std::fs::remove_dir_all(&dir);
    if let Ok(left) = left {
        assert!(
            left.stdout.is_empty(),
            "still running: {}",
            String::from_utf8_lossy(&left.stdout)
        );
    }
}
