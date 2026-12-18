//! Bytes from Rust to the page, pulled by the page.
//!
//! A page cannot be handed a frame of video or a file's next megabyte without
//! the host writing it into a script, which is text. Here the page asks for
//! it instead: `rustx.stream(id)` is an async iterator that, for each step,
//! sends one request to `/__rustx/stream/<id>` and gets the next chunk as the
//! reply's bytes (an `ArrayBuffer`). The request is answered when a chunk is
//! there (a long poll), by the thread that sends it; the window's loop
//! never waits for it.
//!
//! The queue between the sender and the page is bounded: [`Sender::send`]
//! waits while it is full, so a page that reads slowly slows the producer
//! and memory stays at the queue's size, not at what was produced.
//!
//! ```ignore
//! let (id, sender) = rustx::stream::open();
//! // give the page `id` (a native's result), then, from a thread:
//! while let Some(chunk) = next_frame() {
//!     if sender.send(chunk).is_err() { break } // the page stopped, or the window closed
//! }
//! // dropping the sender ends the stream: the page's `for await` finishes
//! ```

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// What the page names a stream by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StreamId(pub u64);

impl StreamId {
    /// As a value a native can return, for the page to give to `rustx.stream`.
    pub fn value(self) -> crate::Value {
        crate::Value::Number(self.0 as f64)
    }
}

impl std::fmt::Display for StreamId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// How many chunks wait in the queue unless [`open_with`] says otherwise.
pub const QUEUE: usize = 4;

/// The page stopped reading, or the window closed: nothing more is wanted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closed;

impl std::fmt::Display for Closed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the page is no longer reading this stream")
    }
}

impl std::error::Error for Closed {}

/// Why [`Sender::try_send`] did not queue a chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrySend {
    /// The queue is full: the page is behind. The chunk is given back.
    Full(Vec<u8>),
    Closed,
}

/// What a pull of the page is answered with.
pub(crate) enum Pull {
    Chunk(Vec<u8>),
    /// The sender is done and everything it sent has been read.
    End,
    /// Another pull of the same stream is already waiting.
    Busy,
}

type Waiter = Box<dyn FnOnce(Pull) + Send>;

struct State {
    queue: VecDeque<Vec<u8>>,
    waiting: Option<Waiter>,
    sender_gone: bool,
    /// The page cancelled, or the window closed.
    page_gone: bool,
}

struct Shared {
    capacity: usize,
    state: Mutex<State>,
    room: Condvar,
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

static NEXT: AtomicU64 = AtomicU64::new(1);
static STREAMS: Mutex<Option<HashMap<u64, Arc<Shared>>>> = Mutex::new(None);

fn registry<T>(f: impl FnOnce(&mut HashMap<u64, Arc<Shared>>) -> T) -> T {
    let mut held = STREAMS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    f(held.get_or_insert_with(HashMap::new))
}

/// The sending end of a stream. Dropping it ends the stream once the page has
/// read what is queued.
pub struct Sender {
    id: StreamId,
    shared: Arc<Shared>,
}

/// A new stream with a queue of [`QUEUE`] chunks.
pub fn open() -> (StreamId, Sender) {
    open_with(QUEUE)
}

/// A new stream whose queue holds `capacity` chunks (at least one).
pub fn open_with(capacity: usize) -> (StreamId, Sender) {
    let id = StreamId(NEXT.fetch_add(1, Ordering::Relaxed));
    let shared = Arc::new(Shared {
        capacity: capacity.max(1),
        state: Mutex::new(State {
            queue: VecDeque::new(),
            waiting: None,
            sender_gone: false,
            page_gone: false,
        }),
        room: Condvar::new(),
    });
    registry(|streams| streams.insert(id.0, Arc::clone(&shared)));
    (id, Sender { id, shared })
}

impl Sender {
    pub fn id(&self) -> StreamId {
        self.id
    }

    /// Queue `chunk` for the page, waiting while the queue is full. An error
    /// means nobody will read it: stop producing.
    pub fn send(&self, chunk: Vec<u8>) -> Result<(), Closed> {
        let mut state = self.shared.lock();
        loop {
            if state.page_gone {
                return Err(Closed);
            }
            if state.queue.len() < self.shared.capacity || state.waiting.is_some() {
                break;
            }
            state = self
                .shared
                .room
                .wait(state)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        self.hand_over(state, chunk);
        Ok(())
    }

    /// Queue `chunk` if there is room, else give it back.
    pub fn try_send(&self, chunk: Vec<u8>) -> Result<(), TrySend> {
        let state = self.shared.lock();
        if state.page_gone {
            return Err(TrySend::Closed);
        }
        if state.queue.len() >= self.shared.capacity && state.waiting.is_none() {
            return Err(TrySend::Full(chunk));
        }
        self.hand_over(state, chunk);
        Ok(())
    }

    /// To the page that is waiting for it, else to the queue. The page is
    /// answered after the lock is let go: answering is a system call.
    fn hand_over(&self, mut state: std::sync::MutexGuard<'_, State>, chunk: Vec<u8>) {
        match state.waiting.take() {
            Some(waiter) => {
                drop(state);
                waiter(Pull::Chunk(chunk));
            }
            None => state.queue.push_back(chunk),
        }
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.sender_gone = true;
        // A page that is waiting and has nothing left to wait for is told so.
        let waiter = state
            .queue
            .is_empty()
            .then(|| state.waiting.take())
            .flatten();
        drop(state);
        if let Some(waiter) = waiter {
            waiter(Pull::End);
            registry(|streams| streams.remove(&self.id.0));
        }
    }
}

/// The page asks for the next chunk of stream `id`: `reply` is called with it,
/// at once if one is queued, else when the sender sends (or ends).
pub(crate) fn pull(id: u64, reply: Waiter) {
    let Some(shared) = registry(|streams| streams.get(&id).cloned()) else {
        return reply(Pull::End);
    };
    let mut state = shared.lock();
    if let Some(chunk) = state.queue.pop_front() {
        shared.room.notify_all();
        drop(state);
        return reply(Pull::Chunk(chunk));
    }
    if state.sender_gone || state.page_gone {
        drop(state);
        registry(|streams| streams.remove(&id));
        return reply(Pull::End);
    }
    if state.waiting.is_some() {
        drop(state);
        return reply(Pull::Busy);
    }
    state.waiting = Some(reply);
    // A sender blocked in `send` on a full queue has room now that a pull waits.
    shared.room.notify_all();
}

/// The page will not read stream `id` any more.
pub(crate) fn cancel(id: u64) {
    if let Some(shared) = registry(|streams| streams.remove(&id)) {
        end(&shared);
    }
}

fn end(shared: &Shared) {
    let mut state = shared.lock();
    state.page_gone = true;
    state.queue.clear();
    let waiter = state.waiting.take();
    drop(state);
    shared.room.notify_all();
    if let Some(waiter) = waiter {
        waiter(Pull::End);
    }
}

/// The window is closing: every stream ends, and every sender is told.
pub(crate) fn close_all() {
    let all = registry(std::mem::take);
    for shared in all.values() {
        end(shared);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn pulled(id: StreamId) -> mpsc::Receiver<Pull> {
        let (tx, rx) = mpsc::channel();
        pull(id.0, Box::new(move |answer| tx.send(answer).unwrap_or(())));
        rx
    }

    fn chunk(of: Pull) -> Vec<u8> {
        match of {
            Pull::Chunk(bytes) => bytes,
            Pull::End => panic!("ended"),
            Pull::Busy => panic!("busy"),
        }
    }

    #[test]
    fn chunks_come_in_order_and_the_end_comes_after_the_last() {
        let (id, sender) = open();
        sender.send(vec![1]).unwrap();
        sender.send(vec![2]).unwrap();
        drop(sender);
        assert_eq!(chunk(pulled(id).recv().unwrap()), vec![1]);
        assert_eq!(chunk(pulled(id).recv().unwrap()), vec![2]);
        assert!(matches!(pulled(id).recv().unwrap(), Pull::End));
    }

    #[test]
    fn a_pull_that_waits_is_answered_by_the_next_send_and_the_end() {
        let (id, sender) = open();
        let first = pulled(id);
        assert!(first.recv_timeout(Duration::from_millis(50)).is_err());
        sender.send(vec![9, 9]).unwrap();
        assert_eq!(chunk(first.recv().unwrap()), vec![9, 9]);
        let second = pulled(id);
        drop(sender);
        assert!(matches!(second.recv().unwrap(), Pull::End));
    }

    #[test]
    fn the_queue_is_bounded_and_a_pull_makes_room() {
        let (id, sender) = open_with(2);
        sender.try_send(vec![1]).unwrap();
        sender.try_send(vec![2]).unwrap();
        assert_eq!(sender.try_send(vec![3]), Err(TrySend::Full(vec![3])));
        assert_eq!(chunk(pulled(id).recv().unwrap()), vec![1]);
        sender.try_send(vec![3]).unwrap();
    }

    #[test]
    fn a_blocked_send_goes_on_when_the_page_reads() {
        let (id, sender) = open_with(1);
        sender.send(vec![1]).unwrap();
        let producer = std::thread::spawn(move || sender.send(vec![2]));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!producer.is_finished(), "the queue is full: send waits");
        assert_eq!(chunk(pulled(id).recv().unwrap()), vec![1]);
        producer.join().unwrap().unwrap();
        assert_eq!(chunk(pulled(id).recv().unwrap()), vec![2]);
    }

    #[test]
    fn cancelling_or_closing_the_window_fails_the_sender_and_ends_a_waiting_pull() {
        let (id, sender) = open_with(1);
        let waiting = pulled(id);
        cancel(id.0);
        assert!(matches!(waiting.recv().unwrap(), Pull::End));
        assert_eq!(sender.send(vec![1]), Err(Closed));
        assert_eq!(sender.try_send(vec![1]), Err(TrySend::Closed));

        let (id, sender) = open_with(1);
        let shared = Arc::clone(&sender.shared);
        sender.send(vec![1]).unwrap();
        let blocked = std::thread::spawn(move || sender.send(vec![2]));
        std::thread::sleep(Duration::from_millis(50));
        // What `close_all` does to each stream (it cannot run here: the tests share the process).
        end(&shared);
        assert_eq!(blocked.join().unwrap(), Err(Closed));
        assert!(matches!(pulled(id).recv().unwrap(), Pull::End));
    }

    #[test]
    fn a_second_pull_while_one_waits_is_refused() {
        let (id, sender) = open();
        let _first = pulled(id);
        assert!(matches!(pulled(id).recv().unwrap(), Pull::Busy));
        drop(sender);
    }

    #[test]
    fn a_stream_nobody_opened_has_ended() {
        assert!(matches!(
            pulled(StreamId(u64::MAX)).recv().unwrap(),
            Pull::End
        ));
    }
}
