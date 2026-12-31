//! The cells a promoted local becomes.
//!
//! The design document asks for `let mut n = 0;` and nothing else. The
//! compiler turns that one line into a call to [`cell`], and this module
//! is what makes the value survive the next render.
//!
//! # What identifies a cell
//!
//! Two things, and both are needed. The **slot** — the file, line and
//! column the declaration was written at — tells one `let mut` from
//! another inside the same component. The **instance** tells two
//! mountings of the same component apart: `<Counter /><Counter />` is one
//! line of code and two counters, and if the slot alone identified the
//! cell they would share it.
//!
//! # Why none of this is `Send`
//!
//! State belongs to the render process's UI thread. A handler written by
//! the developer captures whatever it likes — an `Rc`, a `Cell`, a file
//! handle — and never has to argue with the borrow checker about a thread
//! it will never reach. A worker thread reaches this state the only way
//! there is: by posting a job that runs here.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// One instance's cells, by the declaration they came from.
type Slots = HashMap<(Slot, String), Rc<dyn Any>>;

/// Where a `let mut` was written. Built by the generated code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Slot {
    pub file: &'static str,
    pub line: u32,
    pub column: u32,
}

/// One mounted component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstanceId(pub u64);

thread_local! {
    /// Every live instance's cells. Dropping an entry drops its values,
    /// which is how a component's `Drop` runs at unmount.
    static CELLS: RefCell<HashMap<InstanceId, Slots>> =
        RefCell::new(HashMap::new());
    /// The instance being rendered. A stack, because a component renders
    /// inside its parent's render.
    static RENDERING: RefCell<Vec<InstanceId>> = const { RefCell::new(Vec::new()) };
    /// Instances whose state changed since the last frame.
    /// The instances that changed, in the order they first changed, and
    /// the same ids as a set: one write read by eight thousand rows marks
    /// eight thousand instances, and a list searched for each would be
    /// thirty-two million comparisons.
    static DIRTY: RefCell<(Vec<InstanceId>, std::collections::HashSet<InstanceId>)> =
        RefCell::new((Vec::new(), std::collections::HashSet::new()));
    /// The keys of the rows being rendered, outermost first.
    static KEYS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Makes `id` the instance being rendered until this guard is dropped.
///
/// A guard rather than a pair of calls, because a component's body can
/// panic and the stack still has to unwind correctly — otherwise every
/// later render would write into the wrong instance.
pub struct Scope {
    _private: (),
}

impl Scope {
    pub fn enter(id: InstanceId) -> Self {
        RENDERING.with(|stack| stack.borrow_mut().push(id));
        // One frame per render in progress. A component renders inside
        // its parent's render, so without a frame of its own the
        // child's cells would be counted as the parent's and the
        // reach-check of plan 4 would accuse both of forgetting the
        // other's values.
        let keys_at = KEYS.with(|keys| keys.borrow().len());
        FRAMES.with(|frames| {
            frames.borrow_mut().push(Frame {
                keys_at,
                ..Frame::default()
            })
        });
        Self { _private: () }
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        RENDERING.with(|stack| {
            stack.borrow_mut().pop();
        });
        FRAMES.with(|frames| {
            frames.borrow_mut().pop();
        });
    }
}

/// What one render in progress has reached.
#[derive(Default)]
struct Frame {
    /// The cells, kept values and effects asked for.
    touched: Vec<(Slot, String)>,
    /// The components declared, in the order they were written.
    children: Vec<InstanceId>,
    /// The same, to ask "already declared?" without a scan.
    declared: std::collections::HashSet<InstanceId>,
    /// How many keys were already in force when this render began.
    ///
    /// A component's cells are keyed by the keys *it* opened, not by the
    /// ones it was rendered under. The router renders every page inside
    /// `with_key(pattern)`, and without this baseline the page's own
    /// keyed rows all began with the pattern: a row that left the list
    /// was then looked for by the outermost key, so removing one row
    /// would have taken every value the page held. The key it was
    /// rendered under is already in its instance number — that is what
    /// `component_at` keys a child by — so it has no business being in
    /// its cells' keys as well.
    keys_at: usize,
}

thread_local! {
    /// One frame per render on the stack, innermost last.
    static FRAMES: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) };
    /// The next instance number, for roots and for children alike.
    static NEXT_INSTANCE: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    /// A child's identity: the same call site under the same parent is
    /// the same component, render after render.
    static CHILD_IDS: RefCell<HashMap<(InstanceId, Slot, String), InstanceId>> =
        RefCell::new(HashMap::new());
    /// `CHILD_IDS` read the other way, child to its row, and each parent's
    /// children: so a release removes its rows without scanning the map
    /// (two whole scans per release made clearing 8 000 rows quadratic).
    static CHILD_KEYS: RefCell<HashMap<InstanceId, (InstanceId, Slot, String)>> =
        RefCell::new(HashMap::new());
    static CHILDREN_OF: RefCell<HashMap<InstanceId, std::collections::HashSet<InstanceId>>> =
        RefCell::new(HashMap::new());
    /// The children each instance declared on its last render.
    static CHILDREN: RefCell<HashMap<InstanceId, Vec<InstanceId>>> =
        RefCell::new(HashMap::new());
    /// Which instance renders each child.
    ///
    /// The engine re-renders roots, because a root is what it mounted
    /// and what it has a host element for. A child marked dirty — a
    /// layout whose own cell changed, a row that counts its own clicks
    /// — therefore has to be turned into the root that draws it, and
    /// this is what turns it.
    static PARENTS: RefCell<HashMap<InstanceId, InstanceId>> = RefCell::new(HashMap::new());
}

/// An instance number nobody else has.
///
/// Roots and children draw from one counter: the engine mounts roots and
/// this module makes children, and two numbering schemes would collide
/// the moment an application had both.
pub fn next_instance() -> InstanceId {
    InstanceId(NEXT_INSTANCE.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    }))
}

/// Render `body` as a component of its own, inside the instance that is
/// rendering.
///
/// This is what a capitalised tag becomes. The child's identity is
/// `(parent, call site, keys in force)`, so the same line is the same
/// component on every render, and the same line written twice is two
/// components — exactly the rule a cell follows.
///
/// # Panics
///
/// Outside a [`Scope`]: a component has to be rendered by something.
pub fn component_at<R>(slot: Slot, body: impl FnOnce() -> R) -> R {
    let parent = current().unwrap_or_else(|| {
        panic!(
            "rustx: the component at {}:{}:{} was rendered outside a render. \
             A component function has to be called through the renderer.",
            slot.file, slot.line, slot.column
        )
    });
    let key = (parent, slot, key_path());

    let child = match CHILD_IDS.with(|ids| ids.borrow().get(&key).copied()) {
        Some(child) => child,
        None => {
            // Allocated outside the borrow: the counter is a cell of its
            // own, and reaching it through this map would nest two
            // borrows for no reason.
            let child = next_instance();
            CHILD_KEYS.with(|keys| keys.borrow_mut().insert(child, key.clone()));
            CHILDREN_OF.with(|of| of.borrow_mut().entry(parent).or_default().insert(child));
            CHILD_IDS.with(|ids| ids.borrow_mut().insert(key, child));
            child
        }
    };

    PARENTS.with(|parents| parents.borrow_mut().insert(child, parent));

    // Declared, so the parent's `end_render` knows it is still wanted.
    FRAMES.with(|frames| {
        if let Some(frame) = frames.borrow_mut().last_mut()
            && frame.declared.insert(child)
        {
            frame.children.push(child);
        }
    });

    let _scope = Scope::enter(child);
    let rendered = body();
    report_child_inconsistency(end_render());
    rendered
}

/// A child's reach-check complaint, said where a developer will see it.
///
/// It is not returned to the caller: the caller is the parent's body,
/// which is the developer's code, and the complaint is about the
/// child's. The engine prints the parent's; this prints the child's.
fn report_child_inconsistency(outcome: Result<(), String>) {
    if let Err(complaint) = outcome {
        eprintln!("{complaint}");
    }
}

/// The components an instance declared on its last render.
pub fn children_of(instance: InstanceId) -> Vec<InstanceId> {
    CHILDREN.with(|children| {
        children
            .borrow()
            .get(&instance)
            .cloned()
            .unwrap_or_default()
    })
}

/// The instance that has to render for `instance` to be redrawn.
///
/// For a root, itself. For a child, the root above it: a component does
/// not own a region of the page, its root does, so redrawing a child
/// means rendering the root again and letting the diff find what moved.
/// A cycle is impossible — a child's parent is always an instance that
/// was already rendering when the child was made — but the walk is
/// bounded anyway, because a frozen window is a worse failure than a
/// missed redraw.
pub fn root_of(instance: InstanceId) -> InstanceId {
    let mut at = instance;
    for _ in 0..10_000 {
        match PARENTS.with(|parents| parents.borrow().get(&at).copied()) {
            Some(parent) => at = parent,
            None => return at,
        }
    }
    at
}

/// The instance currently rendering.
pub fn current() -> Option<InstanceId> {
    RENDERING.with(|stack| stack.borrow().last().copied())
}

/// A handle on one piece of a component's state.
///
/// Cloning is cheap and shares the cell: that is what lets a handler keep
/// hold of state after the render that built it has returned.
///
/// A page writes `let mut clicks = 0;` and `clicks += 1`; the compiler turns
/// that into a `State` and its calls:
///
/// ```
/// # use rustx_dom::state::{Scope, Slot, cell, next_instance};
/// # let _rendering = Scope::enter(next_instance());
/// // What `let mut clicks = 0;` at the top of a component becomes:
/// let clicks = cell(Slot { file: "counter.rsx", line: 3, column: 5 }, || 0);
/// let in_handler = clicks.clone();
/// in_handler.update(|n| *n += 1);
/// assert_eq!(clicks.get(), 1);
/// ```
pub struct State<T> {
    value: Rc<RefCell<T>>,
    owner: InstanceId,
    /// Where the cell is in its instance. Carried so that a handle which
    /// crosses a thread can say which cell it means without holding it.
    key: (Slot, String),
}

impl<T> Clone for State<T> {
    fn clone(&self) -> Self {
        Self {
            value: Rc::clone(&self.value),
            owner: self.owner,
            key: self.key.clone(),
        }
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for State<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "State({:?})", self.value.borrow())
    }
}

impl<T: Clone> State<T> {
    /// The value, as a copy. Reading never marks anything dirty.
    ///
    /// ```
    /// # use rustx_dom::state::{Scope, Slot, cell, next_instance};
    /// # let _rendering = Scope::enter(next_instance());
    /// // What `let mut clicks = 0;` at the top of a component becomes:
    /// let clicks = cell(Slot { file: "counter.rsx", line: 3, column: 5 }, || 0);
    /// assert_eq!(clicks.get(), 0);
    /// ```
    pub fn get(&self) -> T {
        self.read().clone()
    }
}

impl<T> State<T> {
    /// Replace the value and mark this component for the next frame.
    ///
    /// ```
    /// # use rustx_dom::state::{Scope, Slot, cell, next_instance};
    /// # let _rendering = Scope::enter(next_instance());
    /// // What `let mut clicks = 0;` at the top of a component becomes:
    /// let clicks = cell(Slot { file: "counter.rsx", line: 3, column: 5 }, || 0);
    /// clicks.set(10);
    /// assert_eq!(clicks.get(), 10);
    /// ```
    pub fn set(&self, value: T) {
        *self.write() = value;
        self.soil();
    }

    /// Change the value in place — the shape `n += 1` is rewritten into.
    ///
    /// ```
    /// # use rustx_dom::state::{Scope, Slot, cell, next_instance};
    /// # let _rendering = Scope::enter(next_instance());
    /// // What `let mut clicks = 0;` at the top of a component becomes:
    /// let clicks = cell(Slot { file: "counter.rsx", line: 3, column: 5 }, || 0);
    /// clicks.update(|n| *n += 1);
    /// ```
    pub fn update(&self, change: impl FnOnce(&mut T)) {
        change(&mut self.write());
        self.soil();
    }

    /// Read without copying, for a value that is not `Clone`.
    ///
    /// ```
    /// # use rustx_dom::state::{Scope, Slot, cell, next_instance};
    /// # let _rendering = Scope::enter(next_instance());
    /// let names = cell(Slot { file: "list.rsx", line: 2, column: 5 }, || vec!["Ada".to_string()]);
    /// let count = names.with(|list| list.len());
    /// assert_eq!(count, 1);
    /// ```
    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        read(&self.read())
    }

    /// The value, for reading, or a sentence instead of `RefCell`'s
    /// "already mutably borrowed".
    fn read(&self) -> std::cell::Ref<'_, T> {
        self.value.try_borrow().unwrap_or_else(|_| self.conflict())
    }

    /// The value, for changing, or the same sentence.
    fn write(&self) -> std::cell::RefMut<'_, T> {
        self.value
            .try_borrow_mut()
            .unwrap_or_else(|_| self.conflict())
    }

    fn conflict(&self) -> ! {
        let (slot, _) = &self.key;
        panic!(
            "rustx: the state at {}:{}:{} was read or written while it was being changed: \
             `n.update(|v| *v += n.get())` changes `n` and reads it at once. Read it into a \
             `let` first, then change it.",
            slot.file, slot.line, slot.column
        )
    }

    /// Change the value in place and give back what the change computed: `store.exec(line)`
    /// where `exec` takes `&mut self` and returns something. Not for a render, which would
    /// mark its own component for the next frame, every frame.
    ///
    /// ```
    /// # use rustx_dom::state::{Scope, Slot, cell, next_instance};
    /// # let _rendering = Scope::enter(next_instance());
    /// let queue = cell(Slot { file: "queue.rsx", line: 2, column: 5 }, || vec![1, 2]);
    /// let first = queue.update_with(|items| items.remove(0));
    /// assert_eq!(first, 1);
    /// ```
    pub fn update_with<R>(&self, change: impl FnOnce(&mut T) -> R) -> R {
        let result = change(&mut self.write());
        self.soil();
        result
    }

    /// Mutating does not draw. It says "this one, next frame".
    fn soil(&self) {
        mark_dirty(self.owner);
    }
}

/// Say that `id` has to render again on the next frame.
///
/// A cell marks its own owner; a store marks everyone who read it.
pub(crate) fn mark_dirty(id: InstanceId) {
    let first = DIRTY.with(|dirty| {
        let (order, seen) = &mut *dirty.borrow_mut();
        let empty = order.is_empty();
        if seen.insert(id) {
            order.push(id);
        }
        empty
    });
    // Mutating still does not draw — a frame does — but the frame has
    // to come soon, and whoever runs the frames is the only one who can
    // ask for one. Without this, a click waited for the next frame the
    // host happened to run: sixteen milliseconds on a window that
    // draws, a tenth of a second on one that does not, which is a lag a
    // hand can feel on every button in the application.
    if first {
        WOKEN.with(|woken| {
            if let Some(wake) = woken.borrow().as_ref() {
                wake();
            }
        });
    }
}

thread_local! {
    /// Who to tell that something changed, if anybody asked.
    static WOKEN: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
}

/// Be told, on this thread, that something has to render again.
///
/// The host calls this: state knows what changed and the host knows
/// when a frame can run, and neither has any business knowing the
/// other's job. Called again, the last caller wins — there is one frame
/// loop per thread.
pub fn when_dirty(wake: impl Fn() + 'static) {
    WOKEN.with(|woken| *woken.borrow_mut() = Some(Box::new(wake)));
}

/// The cell at `slot` for the instance being rendered, created on the
/// first render and found again on every one after.
///
/// # Panics
///
/// Outside a [`Scope`]. That means generated code called a component
/// function without mounting it, which is a bug in the framework rather
/// than in anything the developer wrote — so it says so.
pub fn cell<T: 'static>(slot: Slot, initial: impl FnOnce() -> T) -> State<T> {
    let owner = current().unwrap_or_else(|| {
        panic!(
            "rustx: state was asked for at {}:{}:{} outside a render. \
             A component function has to be called through the renderer.",
            slot.file, slot.line, slot.column
        )
    });

    let key = (slot, key_path());
    touch(key.clone());

    // Asked for first, cloned only when there is something to insert:
    // every render after the first finds the cell already there. And
    // `initial()` runs with `CELLS` released, because an initialiser may
    // itself declare state or read a store (it panicked with "already
    // borrowed" when it did).
    let found = CELLS.with(|cells| {
        cells
            .borrow()
            .get(&owner)
            .and_then(|slots| slots.get(&key))
            .map(Rc::clone)
    });
    let value = match found {
        Some(existing) => existing,
        None => {
            let made: Rc<dyn Any> = Rc::new(RefCell::new(initial()));
            CELLS.with(|cells| {
                let mut cells = cells.borrow_mut();
                Rc::clone(
                    cells
                        .entry(owner)
                        .or_default()
                        .entry(key.clone())
                        .or_insert(made),
                )
            })
        }
    };

    // The downcast cannot fail: the same slot is the same `let mut`, and
    // a `let mut` has one type.
    let value = value
        .downcast::<RefCell<T>>()
        .expect("a slot holds one type, because it is one declaration");

    State { value, owner, key }
}

/// The instances that changed since the last call, in the order they
/// first changed. Taking them clears them.
pub fn take_dirty() -> Vec<InstanceId> {
    DIRTY.with(|dirty| {
        let (order, seen) = &mut *dirty.borrow_mut();
        seen.clear();
        std::mem::take(order)
    })
}

/// Release everything an instance held.
///
/// This is where a component's cleanup happens, and it is Rust's own:
/// dropping the cells drops the values, which runs their `Drop`. No
/// second cleanup mechanism is invented on top.
/// Remove the `CHILD_IDS` row that names `child`, if there is one.
fn forget_child_row(child: InstanceId) {
    let Some(key) = CHILD_KEYS.with(|keys| keys.borrow_mut().remove(&child)) else {
        return;
    };
    let parent = key.0;
    CHILD_IDS.with(|ids| {
        let mut ids = ids.borrow_mut();
        if ids.get(&key) == Some(&child) {
            ids.remove(&key);
        }
    });
    CHILDREN_OF.with(|of| {
        if let Some(kids) = of.borrow_mut().get_mut(&parent) {
            kids.remove(&child);
        }
    });
}

pub fn drop_instance(id: InstanceId) {
    // Depth first: a child's `Drop` runs before its parent's, the way a
    // tree of values is dropped in Rust.
    let children = CHILDREN.with(|children| children.borrow_mut().remove(&id));
    for child in children.unwrap_or_default() {
        drop_instance(child);
    }
    // The identities of the children it declared go too, or the map
    // would keep a row for every component the application ever showed.
    let rows = CHILDREN_OF.with(|of| of.borrow_mut().remove(&id).unwrap_or_default());
    for child in rows {
        forget_child_row(child);
    }
    // And the row that names this instance as somebody's child. Pruning
    // by parent alone left one row for every key the application had
    // ever shown — a page visited and left stayed on record for as long
    // as the window was open.
    forget_child_row(id);
    PARENTS.with(|parents| parents.borrow_mut().remove(&id));

    REACHED_BEFORE.with(|before| before.borrow_mut().remove(&id));
    let held = CELLS.with(|cells| cells.borrow_mut().remove(&id));
    drop(held);
    DIRTY.with(|dirty| {
        let (order, seen) = &mut *dirty.borrow_mut();
        if seen.remove(&id) {
            order.retain(|dirty| *dirty != id);
        }
    });

    // Anything else holding this instance's id has to let go of it, or
    // the id would be the one thing a component leaves behind.
    //
    // The list is cloned rather than taken out: a hook is the
    // developer's code once removed — it may ask for a store, release
    // another instance, or panic. Taking the list out would leave it
    // empty for a nested release and gone for good after a panic, and a
    // store that silently stops forgetting unmounted readers is the leak
    // this hook exists to prevent.
    // Each hook is contained, for the same reason the frame loop
    // contains a frame callback: one broken hook must not stop the
    // others from being told, nor take the unmount down with it.
    let hooks: Vec<ForgetHook> = FORGET.with(|hooks| hooks.borrow().clone());
    for hook in &hooks {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| hook(id)));
        if outcome.is_err() {
            eprintln!("rustx: a hook watching for released components panicked; carrying on");
        }
    }
}

type ForgetHook = Rc<dyn Fn(InstanceId)>;

thread_local! {
    /// Who else has to be told that an instance is gone.
    static FORGET: RefCell<Vec<ForgetHook>> = const { RefCell::new(Vec::new()) };
}

/// Be told when an instance leaves the tree.
///
/// `state` does not know what else keeps instance ids — the store does,
/// and so will the router. Rather than reach into them from here, they
/// say so themselves, which keeps this module's one job its only job.
pub(crate) fn forget_on_drop(hook: impl Fn(InstanceId) + 'static) {
    FORGET.with(|hooks| hooks.borrow_mut().push(Rc::new(hook)));
}

/// How many instances hold state. For tests and diagnostics.
pub fn live_instances() -> usize {
    CELLS.with(|cells| cells.borrow().len())
}

/// How many child identities are on record. For tests and diagnostics:
/// a number that grows with every key an application has ever shown is
/// a leak, however small each row is.
pub fn live_child_ids() -> usize {
    CHILD_IDS.with(|ids| ids.borrow().len())
}

/// Render `body` as the row identified by `key`.
///
/// A cell is identified by where it is written, which tells one `let
/// mut` from another. That is not enough for a list: ten rows built from
/// one `Vec` are one `let mut`, written once, and without a key they
/// would share one cell — so what was typed in the third field would
/// appear in the first the moment the list reordered.
///
/// The key is the row's identity, the same one the reconciler matches
/// children by. State follows it rather than following the position.
pub fn with_key<R>(key: impl std::fmt::Display, body: impl FnOnce() -> R) -> R {
    // A guard, for the same reason `Scope` is one: a component body can
    // panic, panics are caught at the frame boundary, and a key left on
    // the stack would silently detach every later cell on this thread
    // from the row it belongs to.
    struct Pop;
    impl Drop for Pop {
        fn drop(&mut self) {
            KEYS.with(|keys| {
                keys.borrow_mut().pop();
            });
        }
    }

    KEYS.with(|keys| keys.borrow_mut().push(key.to_string()));
    let _pop = Pop;
    body()
}

/// Nested keys are joined with a character nobody writes in a key.
const KEY_SEPARATOR: char = '\x1f';

/// The keys this render opened, as one string. Empty outside any list.
///
/// Keys that were already in force when the render began belong to the
/// component above — see `Frame::keys_at`.
fn key_path() -> String {
    let from = FRAMES.with(|frames| frames.borrow().last().map_or(0, |frame| frame.keys_at));
    KEYS.with(|keys| {
        let keys = keys.borrow();
        keys.get(from..).unwrap_or(&[]).join("\u{1f}")
    })
}

/// A value built once and held for as long as its component lives.
///
/// The same cell a `let mut` becomes, minus the writing. A camera, a
/// file, a background task's cancellation token: anything a component
/// opens and should close again. There is no closing to write, because
/// the value is dropped when the component is, and `Drop` is Rust's own
/// cleanup — the framework does not invent a second one.
pub struct Kept<T> {
    value: Rc<T>,
}

impl<T> Clone for Kept<T> {
    fn clone(&self) -> Self {
        Self {
            value: Rc::clone(&self.value),
        }
    }
}

impl<T> Kept<T> {
    /// Read without copying, for a value that is not `Clone` — which a
    /// camera or a file handle will not be.
    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        read(&self.value)
    }
}

impl<T: Clone> Kept<T> {
    pub fn get(&self) -> T {
        (*self.value).clone()
    }
}

/// Build `value` on the first render of this component and hand back the
/// same one on every render after.
pub fn keep_at<T: 'static>(slot: Slot, build: impl FnOnce() -> T) -> Kept<T> {
    let owner = current().unwrap_or_else(|| {
        panic!(
            "rustx: a kept value was asked for at {}:{}:{} outside a render.",
            slot.file, slot.line, slot.column
        )
    });
    let key = (slot, key_path());
    touch(key.clone());

    // Built with `CELLS` released, as `cell` does: a builder may declare
    // state of its own (`keep(|| …)` calling a helper that does).
    let found = CELLS.with(|cells| {
        cells
            .borrow()
            .get(&owner)
            .and_then(|slots| slots.get(&key))
            .map(Rc::clone)
    });
    let value = match found {
        Some(existing) => existing,
        None => {
            let made = Rc::new(build()) as Rc<dyn Any>;
            CELLS.with(|cells| {
                let mut cells = cells.borrow_mut();
                Rc::clone(cells.entry(owner).or_default().entry(key).or_insert(made))
            })
        }
    };

    let value = value
        .downcast::<T>()
        .expect("a slot holds one type, because it is one call");
    Kept { value }
}

/// What an effect's cell holds: the value it watches, and whatever its
/// last run left open.
type Effect<D, G> = RefCell<(D, Option<G>)>;

/// Run `run` when `watched` is not what it was last render.
///
/// The value `run` returns is a guard. It is held for as long as the
/// watched value stays the same, dropped before the next run, and
/// dropped when the component leaves the tree — so an effect that opens
/// something has nothing to write about closing it.
///
/// There is no dependency array to keep in step with the body: the one
/// value the effect watches is the argument.
///
/// # Panics
///
/// Outside a [`Scope`], for the same reason [`cell`] does.
pub fn effect_at<D: PartialEq + 'static, G: 'static>(
    slot: Slot,
    watched: D,
    run: impl FnOnce() -> G,
) {
    let owner = current().unwrap_or_else(|| {
        panic!(
            "rustx: an effect was asked for at {}:{}:{} outside a render. \
             A component function has to be called through the renderer.",
            slot.file, slot.line, slot.column
        )
    });

    let key = (slot, key_path());
    touch(key.clone());

    // Taken out of the map rather than read through it: `run` is the
    // developer's code and may declare state of its own, which borrows
    // the same map.
    let existing = CELLS.with(|cells| {
        cells
            .borrow()
            .get(&owner)
            .and_then(|slots| slots.get(&key))
            .map(Rc::clone)
    });

    let Some(existing) = existing else {
        let guard = run();
        let memo: Rc<dyn Any> = Rc::new(RefCell::new((watched, Some(guard))));
        CELLS.with(|cells| {
            cells
                .borrow_mut()
                .entry(owner)
                .or_default()
                .insert(key, memo);
        });
        return;
    };

    let memo = existing
        .downcast::<Effect<D, G>>()
        .expect("a slot holds one type, because it is one call");

    if memo.borrow().0 == watched {
        return;
    }

    // Close before opening. A camera does not open twice, so the old
    // guard goes before `run` is called — and it goes outside the borrow,
    // because its `Drop` is the developer's code too.
    let previous = memo.borrow_mut().1.take();
    drop(previous);

    // `watched` is stored only once `run` has returned: an effect that
    // panics leaves the old value behind, so the next render tries again
    // rather than treating the failed run as done.
    let guard = run();
    *memo.borrow_mut() = (watched, Some(guard));
}

thread_local! {
    /// What the previous render of each instance reached.
    static REACHED_BEFORE: RefCell<HashMap<InstanceId, Vec<(Slot, String)>>> =
        RefCell::new(HashMap::new());
}

fn touch(key: (Slot, String)) {
    FRAMES.with(|frames| {
        if let Some(frame) = frames.borrow_mut().last_mut() {
            frame.touched.push(key);
        }
    });
}

/// Close a render, and say so if it stopped reaching something it used
/// to reach.
///
/// Identity by place assumes the same lines run every time. A `keep`
/// inside an `if` breaks that assumption quietly: the value comes back
/// attached to a line that did not ask for it this time, and the bug
/// surfaces much later as a stale camera or a count that will not
/// reset. Saying so here costs one comparison per render and turns a
/// mystery into a sentence.
///
/// Called by the engine at the end of each render; public so that it
/// can be exercised without one.
pub fn end_render() -> Result<(), String> {
    let Some(instance) = current() else {
        return Ok(());
    };
    let (reached, declared) = FRAMES.with(|frames| {
        let mut frames = frames.borrow_mut();
        match frames.last_mut() {
            Some(frame) => {
                frame.declared.clear();
                (
                    std::mem::take(&mut frame.touched),
                    std::mem::take(&mut frame.children),
                )
            }
            None => (Vec::new(), Vec::new()),
        }
    });

    // A component this render did not declare is a component that left
    // the tree — a page the router no longer shows. Releasing it here is
    // what makes a navigation drop a page's tasks without anybody
    // unmounting anything by hand.
    // Sets, not `Vec::contains` inside a loop over the same list: that
    // was quadratic, 0.7 s for 8 000 keyed rows on every render.
    let declared_set: std::collections::HashSet<InstanceId> = declared.iter().copied().collect();
    let left: Vec<InstanceId> = CHILDREN.with(|children| {
        children
            .borrow()
            .get(&instance)
            .map(|before| {
                before
                    .iter()
                    .filter(|child| !declared_set.contains(child))
                    .copied()
                    .collect()
            })
            .unwrap_or_default()
    });
    CHILDREN.with(|children| children.borrow_mut().insert(instance, declared));
    for child in left {
        drop_instance(child);
    }

    // A row that left a keyed list takes its cells with it. That has to
    // happen before the check below, or a row the developer legitimately
    // removed would be reported as a value this render forgot to reach.
    let gone: Vec<String> = REACHED_BEFORE.with(|before| {
        let before = before.borrow();
        let Some(previous) = before.get(&instance) else {
            return Vec::new();
        };
        // A row is still there when a reached path's *first segment* is
        // its key. `starts_with` kept row `1` alive for as long as row
        // `10` was: its cells leaked and came back if `1` did.
        let rows_reached: std::collections::HashSet<&str> = reached
            .iter()
            .filter_map(|(_, path)| path.split(KEY_SEPARATOR).next())
            .collect();
        let reached_set: std::collections::HashSet<&(Slot, String)> = reached.iter().collect();
        let mut gone: Vec<String> = previous
            .iter()
            .filter(|key| !reached_set.contains(key))
            .filter_map(|(_, path)| path.split(KEY_SEPARATOR).next())
            .filter(|row| !row.is_empty())
            .filter(|row| !rows_reached.contains(row))
            .map(str::to_string)
            .collect();
        gone.sort();
        gone.dedup();
        gone
    });
    for row in gone {
        drop_key(instance, &row);
    }

    // Two calls landing on one cell means two components are sharing a
    // piece of state that looks private. Saying so is the difference
    // between a puzzle and a sentence.
    let mut seen: std::collections::HashSet<&(Slot, String)> =
        std::collections::HashSet::with_capacity(reached.len());
    let shared = reached.iter().find(|key| !seen.insert(*key)).cloned();
    drop(seen);
    if let Some((slot, _)) = shared {
        let complaint = format!(
            "rustx: the state at {}:{}:{} was asked for twice in one render.
Two components are sharing it — wrap each call in `with_key` so they get one each.",
            slot.file, slot.line, slot.column
        );
        REACHED_BEFORE.with(|before| before.borrow_mut().insert(instance, reached));
        return Err(complaint);
    }

    let complaint = REACHED_BEFORE.with(|before| {
        let before = before.borrow();
        let previous = before.get(&instance)?;
        let reached_set: std::collections::HashSet<&(Slot, String)> = reached.iter().collect();
        previous
            .iter()
            .find(|key| !reached_set.contains(key))
            .map(|(slot, _)| {
                format!(
                    "rustx: the value kept at {}:{}:{} was not reached by this render.
A kept value has to be asked for on every render — move it out of the `if`, or give the branch a key with `with_key`.",
                    slot.file, slot.line, slot.column
                )
            })
    });

    REACHED_BEFORE.with(|before| before.borrow_mut().insert(instance, reached));
    match complaint {
        Some(complaint) => Err(complaint),
        None => Ok(()),
    }
}

/// Release the cells a keyed row held.
///
/// A cell is identified by instance, place and key. `drop_instance`
/// removes a whole instance, but a row leaving a list is not a whole
/// instance: without this, a list's state map grows for every row that
/// ever existed, a row that comes back resurrects its old value, and a
/// row holding a file handle never runs its `Drop`.
pub fn drop_key(instance: InstanceId, key: &str) {
    let prefix = key.to_string();
    let held: Vec<Rc<dyn Any>> = CELLS.with(|cells| {
        let mut cells = cells.borrow_mut();
        let Some(slots) = cells.get_mut(&instance) else {
            return Vec::new();
        };
        let going: Vec<(Slot, String)> = slots
            .keys()
            .filter(|(_, path)| path == &prefix || path.starts_with(&format!("{prefix}\u{1f}")))
            .cloned()
            .collect();
        going.iter().filter_map(|key| slots.remove(key)).collect()
    });
    drop(held);

    REACHED_BEFORE.with(|before| {
        if let Some(reached) = before.borrow_mut().get_mut(&instance) {
            reached.retain(|(_, path)| {
                path != &prefix && !path.starts_with(&format!("{prefix}\u{1f}"))
            });
        }
    });
}

/// The keys this render has reached, so the engine can tell which rows
/// of a keyed list have gone.
pub fn reached_keys() -> Vec<String> {
    FRAMES.with(|frames| {
        let frames = frames.borrow();
        let mut keys: Vec<String> = frames
            .last()
            .map(|frame| frame.touched.as_slice())
            .unwrap_or_default()
            .iter()
            .filter(|(_, path)| !path.is_empty())
            .map(|(_, path)| path.split('\u{1f}').next().unwrap_or_default().to_string())
            .collect();
        keys.sort();
        keys.dedup();
        keys
    })
}

// --- A write that comes from somewhere else -------------------------
//
// State belongs to the render thread: a cell is an `Rc` around a
// `RefCell`, there is no lock on the hot path, and a `let mut n = 0;`
// puts no thread bound on what a closure captures. That is the bargain
// of §7.4, and it is what makes a future unable to touch a cell.
//
// So a future does not. It holds a `Remote`, which carries the identity
// of a cell and nothing else — an instance number, a slot, a key path,
// all of them `Send` — and posting a write puts a job in the mailbox of
// the thread that owns the cell. The frame drains the mailbox. The same
// coalescing as every other write follows for free: a thousand writes
// mark one instance dirty once, so they cost one render.
//
// The mailbox belongs to the render thread and not to the process,
// because the cells do. One window is one render process is one such
// thread; a test is several, and each gets its own.

/// A job a frame will run on the thread that owns the cells.
type RemoteJob = Box<dyn FnOnce() + Send>;

/// The mailbox of one render thread.
///
/// `None` inside the mutex means closed: the window is going, nothing
/// will draw again, and a write has nobody to reach. Refused rather
/// than queued, exactly as the frame queue refuses a post, so a future
/// still producing can be told to stop.
struct Mailbox {
    jobs: std::sync::Mutex<Option<Vec<RemoteJob>>>,
    /// Writes this mailbox would not take, counted here rather than in a
    /// thread-local: posting happens on a runtime worker and asking
    /// happens on the render thread, so a per-thread count was always
    /// zero to the only thread that ever asked.
    refused: std::sync::atomic::AtomicU64,
}

impl Mailbox {
    fn new() -> Self {
        Self {
            jobs: std::sync::Mutex::new(Some(Vec::new())),
            refused: std::sync::atomic::AtomicU64::new(0),
        }
    }
}

/// A token that says whether the work behind a handle is still wanted.
///
/// `Clone` and `Send`, and it carries one bit. The engine's `Task` holds
/// one and drops it when the component goes; every [`Remote`] built for
/// that task holds the other end. Abandoning a future stops it making
/// new writes, and this is what refuses the ones it had already posted
/// — which for a value found by name is the difference between a write
/// that lands on the next page and one that does not.
#[derive(Clone, Default)]
pub struct Cancel(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Cancel {
    pub fn new() -> Self {
        Self::default()
    }

    /// The work is no longer wanted.
    pub fn cancel(&self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Acquire)
    }
}

/// A thread's own end of its mailbox.
///
/// The mailbox outlives the thread, because every handle given out holds
/// an `Arc` to it. What must not outlive the thread is its being *open*:
/// a render thread that ends without `close_remote` -- a panic, a test,
/// a window whose teardown did not run -- would otherwise leave every
/// future posting into a vector nobody will ever drain again, neither
/// applied nor refused, and growing for as long as the future produces.
/// This end is dropped when the thread is, and closing it there is what
/// turns those writes into refusals.
struct Owned(std::sync::Arc<Mailbox>);

impl Drop for Owned {
    fn drop(&mut self) {
        let mut jobs = self
            .0
            .jobs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *jobs = None;
    }
}

thread_local! {
    /// This thread's mailbox, made on the first `remote()` it is asked for.
    static MAILBOX: RefCell<Option<Owned>> = const { RefCell::new(None) };
    /// Writes that arrived for a component that had already gone.
    static DROPPED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Has a remote write changed a value `rustx dev` carries over?
    static CARRIED_STALE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn mailbox() -> std::sync::Arc<Mailbox> {
    MAILBOX.with(|held| {
        let mut held = held.borrow_mut();
        std::sync::Arc::clone(
            &held
                .get_or_insert_with(|| Owned(std::sync::Arc::new(Mailbox::new())))
                .0,
        )
    })
}

/// Accept remote writes on this thread again.
///
/// Called by the host when a window's render thread starts, and by a
/// test. A thread that has never closed its mailbox needs no call: the
/// first `remote()` opens one.
pub fn open_remote() {
    // In place, not a fresh mailbox: every handle already given out
    // holds an `Arc` to this one, and replacing it would orphan them —
    // their writes would go into a vector nobody drains, neither
    // applied nor refused.
    let held = mailbox();
    let mut jobs = held
        .jobs
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if jobs.is_none() {
        *jobs = Some(Vec::new());
    }
}

/// Refuse remote writes on this thread from now on.
///
/// The window is going. What a future posts next is refused instead of
/// waiting for a frame that will never come.
pub fn close_remote() {
    let held = mailbox();
    let mut jobs = held
        .jobs
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *jobs = None;
}

/// Run every remote write waiting on this thread.
///
/// The host calls this at the start of a frame, before it asks what is
/// dirty: a write that landed has to be in the render it asked for, not
/// in the one after.
pub fn apply_remote() {
    let held = mailbox();
    let taken = {
        let mut jobs = held
            .jobs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match jobs.as_mut() {
            Some(waiting) => std::mem::take(waiting),
            None => Vec::new(),
        }
    };
    for job in taken {
        // A job is the developer's code once removed, and it runs at the
        // top of a frame: one that panics must not take the frame with
        // it, for the same reason a frame callback may not.
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_err() {
            eprintln!("rustx: a write posted from a future panicked; the frame carried on");
        }
    }
    // Once for the whole drain. A thousand writes from an `async` loop
    // cost one render, and they have to cost one file write too, or the
    // frame they are coalesced into is the one that stalls.
    if CARRIED_STALE.with(|stale| stale.replace(false)) {
        crate::carried::keep();
    }
}

/// How many writes this thread refused because its window had gone.
pub fn remote_refused() -> u64 {
    mailbox().refused.load(std::sync::atomic::Ordering::Relaxed)
}

/// How many writes arrived for a component that had already left.
/// Said by a remote write to a shared value: the file `rustx dev`
/// carries over is out of date, and the frame will say so once.
pub(crate) fn carried_is_stale() {
    CARRIED_STALE.with(|stale| stale.set(true));
}

pub fn remote_dropped() -> u64 {
    DROPPED.with(std::cell::Cell::get)
}

/// The identity of a cell, and a way to write to it from anywhere.
///
/// `Send` and `Clone`, and it carries no value: a cell is not `Send` and
/// never becomes one. What crosses a thread is where the cell is, never
/// the cell.
pub struct Remote<T> {
    which: Which,
    mailbox: std::sync::Arc<Mailbox>,
    /// The task this handle belongs to, when it belongs to one. `None`
    /// for a handle a page asked for itself, which nothing cancels.
    until: Option<Cancel>,
    what: std::marker::PhantomData<fn(T)>,
}

/// Which value a remote means.
///
/// A `let mut` inside a component is a cell of an instance; a `let mut`
/// at the top of a page is a shared value with a name. Both are written
/// the same way by a developer, so both are reachable the same way from
/// a future.
#[derive(Clone)]
enum Which {
    /// A component's own cell: the instance, and the declaration.
    Cell(InstanceId, (Slot, String)),
    /// A value the page declared, by the name it was written with.
    Shared(&'static str),
}

impl<T> Clone for Remote<T> {
    fn clone(&self) -> Self {
        Self {
            which: self.which.clone(),
            mailbox: std::sync::Arc::clone(&self.mailbox),
            until: self.until.clone(),
            what: std::marker::PhantomData,
        }
    }
}

// No `unsafe` anywhere: `fn(T)` is `Send` and `Sync` whatever `T` is, so
// a handle that holds an instance number, a slot, a key and an `Arc` is
// one too, by the compiler's own reckoning. What crosses a thread is the
// closure, and that is where `Send` is asked for.

impl<T: 'static> Remote<T> {
    /// Change the value in place, on the next frame of the thread that
    /// owns it — the shape `n += 1` is rewritten into inside an `async`
    /// block.
    ///
    /// Nothing is returned, and nothing panics. There are two ways for a
    /// write not to happen and neither is the developer's mistake: the
    /// window has gone, or the component has. Both are counted, and
    /// [`remote_refused`] and [`remote_dropped`] say how often.
    pub fn update(&self, change: impl FnOnce(&mut T) + Send + 'static) {
        let which = self.which.clone();
        let until = self.until.clone();
        let mailbox = std::sync::Arc::clone(&self.mailbox);
        self.post(Box::new(move || {
            // The task went while this was waiting for a frame. A
            // component's cell would have been gone too, but a shared
            // value is found by a name the next page also uses — so the
            // refusal has to be said here, not left to a lookup.
            if until.is_some_and(|until| until.is_cancelled()) {
                mailbox
                    .refused
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return;
            }
            let landed = match which {
                Which::Cell(owner, key) => write_to_cell(owner, key, change),
                Which::Shared(name) => crate::store::write_to_shared(name, change),
            };
            if !landed {
                DROPPED.with(|dropped| dropped.set(dropped.get() + 1));
            }
        }));
    }

    /// Replace the value, on the next frame of the thread that owns it.
    pub fn set(&self, value: T)
    where
        T: Send,
    {
        self.update(move |held| *held = value);
    }

    /// Is there still somewhere for a write through this handle to go?
    ///
    /// `false` once the window has gone, or once the thread that owned
    /// the cell has. A future that computes something expensive can ask
    /// before it starts rather than post into a refusal.
    pub fn is_open(&self) -> bool {
        self.mailbox
            .jobs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_some()
    }

    fn post(&self, job: RemoteJob) {
        post_to(&self.mailbox, job);
    }
}

fn post_to(mailbox: &Mailbox, job: RemoteJob) {
    let mut jobs = mailbox
        .jobs
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match jobs.as_mut() {
        Some(waiting) => {
            waiting.push(job);
            drop(jobs);
            // A write from a task's thread is applied by a frame that
            // nothing else would ask for: without this it waited for
            // the engine's 100 ms floor tick.
            if let Some(wake) = REMOTE_WAKER.get() {
                wake();
            }
        }
        None => {
            mailbox
                .refused
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// The thread that draws, reachable from a future.
///
/// What a plain `fn` of the page is called through when a `task(async
/// { … })` calls it. The function binds the page's values where it
/// runs, and those values live on the thread that draws: called on a
/// runtime worker it would have found a second, empty set of them and
/// written there, silently. Posted, it runs at the top of the next
/// frame, in order with the block's own writes.
#[derive(Clone)]
pub struct Page {
    mailbox: std::sync::Arc<Mailbox>,
    until: Cancel,
}

/// The thread this is called on, for the future `until` belongs to.
pub fn page_until(until: &Cancel) -> Page {
    Page {
        mailbox: mailbox(),
        until: until.clone(),
    }
}

impl Page {
    /// The cancellation of the task this page handle belongs to.
    pub fn until(&self) -> &Cancel {
        &self.until
    }

    /// Run `call` on the next frame, unless the task has gone by then.
    /// What it returns is dropped there: the future has already moved on.
    pub fn run<R>(&self, call: impl FnOnce() -> R + Send + 'static) {
        let until = self.until.clone();
        let mailbox = std::sync::Arc::clone(&self.mailbox);
        post_to(
            &self.mailbox,
            Box::new(move || {
                if until.is_cancelled() {
                    mailbox
                        .refused
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    return;
                }
                let _ = call();
            }),
        );
    }
}

/// What asks the engine for a frame, from any thread (`rustx-runtime`
/// installs `host::wake`).
static REMOTE_WAKER: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// Say how a write posted from another thread asks for a frame.
pub fn set_remote_waker(wake: fn()) {
    let _ = REMOTE_WAKER.set(wake);
}

/// Apply `change` to the cell at `key` of `owner`, or say it has gone.
///
/// Runs on the thread that owns the cells, which is the only thread that
/// can look in `CELLS`.
fn write_to_cell<T: 'static>(
    owner: InstanceId,
    key: (Slot, String),
    change: impl FnOnce(&mut T),
) -> bool {
    let held = CELLS.with(|cells| {
        let cells = cells.borrow();
        cells
            .get(&owner)
            .and_then(|slots| slots.get(&key))
            .map(Rc::clone)
    });
    let Some(held) = held else {
        return false;
    };
    // The downcast cannot fail for a handle this module made: a slot is
    // one declaration and a declaration has one type. It is written as a
    // question anyway, because a write that arrives for a slot reused by
    // a different type would otherwise be a panic inside a frame.
    let Ok(held) = held.downcast::<RefCell<T>>() else {
        return false;
    };
    change(&mut held.borrow_mut());
    mark_dirty(owner);
    true
}

impl<T: 'static> State<T> {
    /// A handle on this cell that may cross a thread.
    ///
    /// What a `task(async { … })` captures. Writing through it posts on
    /// the mailbox of the thread this call is made on — the render
    /// thread, because that is where a component renders.
    pub fn remote(&self) -> Remote<T> {
        self.remote_for(None)
    }

    /// The same, bound to a task: when `until` is cancelled, what this
    /// handle had already posted is refused instead of applied.
    pub fn remote_until(&self, until: &Cancel) -> Remote<T> {
        self.remote_for(Some(until.clone()))
    }

    fn remote_for(&self, until: Option<Cancel>) -> Remote<T> {
        Remote {
            which: Which::Cell(self.owner, self.key.clone()),
            mailbox: mailbox(),
            until,
            what: std::marker::PhantomData,
        }
    }
}

/// A remote on the value the page declared under `name`.
///
/// Built here rather than in `store`, because the mailbox and the job
/// are this module's, and a shared value differs only in how the frame
/// finds it.
pub(crate) fn remote_for_shared<T: 'static>(
    name: &'static str,
    until: Option<Cancel>,
) -> Remote<T> {
    Remote {
        which: Which::Shared(name),
        mailbox: mailbox(),
        until,
        what: std::marker::PhantomData,
    }
}

#[cfg(test)]
mod tests {
    //! The list of "tell me when an instance goes" hooks. It is taken
    //! out of its cell for the call, because a hook may ask for a store
    //! and the store registers hooks — so the putting back has to
    //! survive a hook that panics, or a store silently stops forgetting
    //! unmounted readers for the rest of the process.

    use super::*;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    #[test]
    fn a_hook_that_panics_does_not_take_the_other_hooks_with_it() {
        let seen = Rc::new(RefCell::new(Vec::new()));

        forget_on_drop(|_| panic!("a forget hook panicked on purpose"));
        let witness = Rc::clone(&seen);
        forget_on_drop(move |gone| witness.borrow_mut().push(gone));

        let _ = catch_unwind(AssertUnwindSafe(|| drop_instance(InstanceId(10))));
        drop_instance(InstanceId(11));

        assert_eq!(
            *seen.borrow(),
            vec![InstanceId(10), InstanceId(11)],
            "a panicking hook stopped the one standing next to it"
        );
    }

    #[test]
    fn an_instance_dropped_from_inside_a_hook_is_still_announced() {
        // A cell's `Drop` may release another instance — a child, a row
        // of a list. The hooks have to be there for that one too.
        let seen = Rc::new(RefCell::new(Vec::new()));
        let witness = Rc::clone(&seen);

        forget_on_drop(move |gone| {
            witness.borrow_mut().push(gone);
            if gone == InstanceId(20) {
                drop_instance(InstanceId(21));
            }
        });
        drop_instance(InstanceId(20));

        assert_eq!(*seen.borrow(), vec![InstanceId(20), InstanceId(21)]);
    }

    #[test]
    fn a_page_fn_run_from_another_thread_writes_the_page_value_only_when_posted() {
        fn bump() {
            let n = crate::store::shared("posted_bump", || 0u32);
            n.update(|n| *n += 1);
        }
        open_remote();
        let seen = || crate::store::shared("posted_bump", || 0u32).get();
        assert_eq!(seen(), 0);

        // The bug: called on a worker, the fn finds that thread's own value.
        std::thread::spawn(bump).join().unwrap();
        assert_eq!(seen(), 0, "a worker reached the page's value directly");

        let cancel = Cancel::new();
        let page = page_until(&cancel);
        std::thread::spawn(move || page.run(bump)).join().unwrap();
        apply_remote();
        assert_eq!(seen(), 1, "the posted call did not land");

        let page = page_until(&cancel);
        cancel.cancel();
        page.run(bump);
        apply_remote();
        assert_eq!(seen(), 1, "a call posted by a cancelled task ran");
    }
}
