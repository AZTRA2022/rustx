//! A write posted from another thread asks for its frame at once.
//!
//! Its own test binary: the waker is installed once per process.

use std::sync::atomic::{AtomicU32, Ordering};

use rustx_dom::state::{InstanceId, Scope, Slot, cell, open_remote, set_remote_waker};

static WOKEN: AtomicU32 = AtomicU32::new(0);

fn wake() {
    WOKEN.fetch_add(1, Ordering::SeqCst);
}

#[test]
fn a_remote_write_wakes_the_engine_instead_of_waiting_for_its_floor_tick() {
    set_remote_waker(wake);
    open_remote();
    let _scope = Scope::enter(InstanceId(7_901));
    let counter = cell(
        Slot {
            file: file!(),
            line: line!(),
            column: column!(),
        },
        || 0_i32,
    );
    let remote = counter.remote();
    let before = WOKEN.load(Ordering::SeqCst);
    std::thread::spawn(move || remote.set(3))
        .join()
        .expect("the writing thread");
    assert!(
        WOKEN.load(Ordering::SeqCst) > before,
        "the write was posted and nothing asked for a frame"
    );
}
