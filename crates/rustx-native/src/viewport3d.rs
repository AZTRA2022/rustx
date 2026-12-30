//! `<Viewport3D>`: a surface in the page that the application draws with
//! wgpu, a 3D model, a simulation, a plot of a million points.
//!
//! The element is a Blitz custom widget (`rx-viewport3d`, the tag the `.rsx`
//! compiler writes for `<Viewport3D>`). Each frame it paints, it calls the
//! application's per-frame callback with its size in physical pixels and the
//! window's scale factor, then shows the texture the application registered
//! for it:
//!
//! - **On the GPU painter** (feature `gpu`, a hardware GPU), the texture is
//!   registered with Vello and drawn from GPU memory: the application and
//!   the window share one wgpu device, and no pixel crosses to the processor.
//! - **On the processor's painter** (`RUSTX_RENDERER=cpu`, no GPU, a virtual
//!   machine), the widget makes a wgpu device of its own (a software adapter
//!   if that is all there is), and reads the texture back each frame, as a
//!   WebGL canvas is read back (`webgl.rs`, `present`).
//!
//! The texture: `Rgba8Unorm`, `COPY_SRC` among its usages, unpremultiplied
//! alpha ([`FORMAT`], [`USAGES`]). It is stretched to the element's box.
//!
//! Everything here runs on the window's thread (the one `App::run` was
//! called on): callbacks and textures are kept per thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use anyrender::{AntiAliasing, PaintRef, PaintScene, RenderContext, ResourceId, Scene};
use anyrender_vello::DeviceHandle;
pub use anyrender_vello::wgpu;
use blitz_dom::node::ComputedStyles;
use blitz_traits::events::{UiEvent, UiEventData};
use keyboard_types::Modifiers;
use kurbo::{Affine, Rect};
use peniko::{Fill, ImageAlphaType, ImageBrush, ImageData, ImageFormat};

/// The element the compiler writes for `<Viewport3D>`.
pub const TAG: &str = "rx-viewport3d";

/// The format a viewport's texture has.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The usages a viewport's texture is made with: drawn into, sampled, and
/// copied from (Vello copies it into its atlas; the processor's painter
/// reads it back).
pub const USAGES: wgpu::TextureUsages = wgpu::TextureUsages::RENDER_ATTACHMENT
    .union(wgpu::TextureUsages::TEXTURE_BINDING)
    .union(wgpu::TextureUsages::COPY_SRC);

/// The wgpu device the viewports share, and its queue.
#[derive(Clone, Debug)]
pub struct Gpu {
    /// The device: make textures, buffers and pipelines on it.
    pub device: wgpu::Device,
    /// Its queue: submit the frame's commands here.
    pub queue: wgpu::Queue,
    /// The adapter the device came from (`get_info()` names the GPU).
    pub adapter: wgpu::Adapter,
    /// Whether the window paints on this device (the texture is shown from
    /// GPU memory) or on the processor (it is read back each frame).
    pub shared_with_window: bool,
}

/// What the per-frame callback is told: the viewport's size in physical
/// pixels, and the window's scale factor (physical pixels per CSS pixel).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Width in physical pixels.
    pub width: u32,
    /// Height in physical pixels.
    pub height: u32,
    /// Physical pixels per CSS pixel.
    pub scale: f64,
}

/// Which of the pointer's events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerKind {
    /// The pointer moved.
    Move,
    /// A button went down.
    Down,
    /// A button came up.
    Up,
    /// The pointer left the window or a press was cancelled.
    Leave,
}

/// The modifier keys held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    /// Shift.
    pub shift: bool,
    /// Control.
    pub ctrl: bool,
    /// Alt (Option on a Mac).
    pub alt: bool,
    /// The Windows key, or Cmd on a Mac.
    pub meta: bool,
}

impl From<Modifiers> for Keys {
    fn from(m: Modifiers) -> Self {
        Keys {
            shift: m.contains(Modifiers::SHIFT),
            ctrl: m.contains(Modifiers::CONTROL),
            alt: m.contains(Modifiers::ALT),
            meta: m.contains(Modifiers::META),
        }
    }
}

/// Input that reached the viewport. Positions are in CSS pixels from the
/// element's top left corner (times [`Frame::scale`] for the texture's).
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// The pointer moved, pressed, lifted or left.
    Pointer {
        /// Which of these.
        kind: PointerKind,
        /// Across, from the element's left edge.
        x: f32,
        /// Down, from the element's top edge.
        y: f32,
        /// The button that changed: 0 main, 1 middle, 2 secondary, as the DOM's `button`.
        button: u8,
        /// The buttons held, as the DOM's `buttons` (1 main, 2 secondary, 4 middle).
        buttons: u8,
        /// The modifiers held.
        keys: Keys,
    },
    /// A wheel or touchpad turn, in pixels.
    Wheel {
        /// Where the pointer is, across.
        x: f32,
        /// Where the pointer is, down.
        y: f32,
        /// The turn across.
        dx: f64,
        /// The turn down.
        dy: f64,
        /// The modifiers held.
        keys: Keys,
    },
    /// A key, while the viewport has the focus (a click gives it).
    Key {
        /// The key's value, as the DOM's `key` (`"a"`, `"ArrowLeft"`).
        key: String,
        /// The physical key, as the DOM's `code` (`"KeyA"`).
        code: String,
        /// Pressed (`true`) or released.
        down: bool,
        /// Held down and repeating.
        repeat: bool,
        /// The modifiers held.
        keys: Keys,
    },
}

/// A texture a viewport cannot show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextureError {
    /// It is not `Rgba8Unorm`.
    Format(wgpu::TextureFormat),
    /// It was not made with `COPY_SRC`.
    Usage(wgpu::TextureUsages),
    /// It was made on another device than [`gpu`]'s: only that device's
    /// textures can be shown.
    Device,
    /// There is no device yet ([`gpu`] is `None`): no texture can have been
    /// made on it. Register from [`on_frame`]'s callback.
    NoDevice,
}

impl std::fmt::Display for TextureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TextureError::Format(format) => {
                write!(f, "a viewport's texture is Rgba8Unorm, not {format:?}")
            }
            TextureError::Usage(usage) => write!(
                f,
                "a viewport's texture needs COPY_SRC among its usages ({usage:?})"
            ),
            TextureError::Device => f.write_str(
                "a viewport's texture is made on viewport3d::gpu()'s device, not another one",
            ),
            TextureError::NoDevice => f.write_str(
                "no viewport device yet: register a texture from on_frame's callback, \
                 made on viewport3d::gpu()'s device",
            ),
        }
    }
}

impl std::error::Error for TextureError {}

/// Pixels a viewport cannot show ([`set_pixels`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PixelsError {
    /// The bytes `width × height × 4` needs.
    pub expected: usize,
    /// The bytes given.
    pub got: usize,
}

impl std::fmt::Display for PixelsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "width x height x 4 is {} bytes of RGBA, {} were given",
            self.expected, self.got
        )
    }
}

impl std::error::Error for PixelsError {}

type FrameFn = Box<dyn FnMut(Frame)>;
type InputFn = Box<dyn FnMut(&Input)>;

#[derive(Default)]
struct Entry {
    on_frame: Option<FrameFn>,
    on_input: Option<InputFn>,
    texture: Option<(wgpu::Texture, u64)>,
    /// RGBA pixels the application drew itself ([`set_pixels`]).
    pixels: Option<ImageData>,
    continuous: bool,
}

// Leaked rather than dropped when the thread ends: textures and devices
// dropped from a thread-local destructor reach wgpu's own thread-locals,
// already gone by then (an abort). The window's thread ends with the program.
thread_local! {
    static ENTRIES: &'static RefCell<HashMap<String, Entry>> =
        Box::leak(Box::new(RefCell::new(HashMap::new())));
    static DEVICE: &'static RefCell<Option<(DeviceHandle, bool)>> =
        Box::leak(Box::new(RefCell::new(None)));
}

/// Features and limits asked for before the window opens.
static REQUIRED: Mutex<(Option<wgpu::Features>, Option<wgpu::Limits>)> = Mutex::new((None, None));
/// Why there is no wgpu device, once that is known ([`gpu_error`]).
static GPU_ERROR: Mutex<Option<String>> = Mutex::new(None);
/// A frame asked for by [`request_redraw`].
static REDRAW: AtomicBool = AtomicBool::new(false);
/// Each registered texture's number, so a viewport knows a new one.
static TEXTURES: AtomicU64 = AtomicU64::new(1);

/// The wgpu features and limits the application's drawing needs, asked of
/// the device when it is made: before the window opens
/// (`Config::wgpu_features`, `Config::wgpu_limits`). A feature the adapter
/// lacks is left out (check `Gpu::device.features()`); limits replace
/// wgpu's defaults, and the window's painter needs those defaults at least.
pub fn require(features: Option<wgpu::Features>, limits: Option<wgpu::Limits>) {
    let mut required = REQUIRED.lock().unwrap_or_else(|e| e.into_inner());
    if features.is_some() {
        required.0 = features;
    }
    if limits.is_some() {
        required.1 = limits;
    }
}

pub(crate) fn requirements() -> (Option<wgpu::Features>, Option<wgpu::Limits>) {
    REQUIRED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The device the viewports share, once there is one: from the first frame a
/// viewport paints (inside [`on_frame`]'s callback it always is, unless the
/// machine has no wgpu adapter at all).
pub fn gpu() -> Option<Gpu> {
    DEVICE.with(|d| {
        d.borrow().as_ref().map(|(h, shared)| Gpu {
            device: h.device.clone(),
            queue: h.queue.clone(),
            adapter: h.adapter.clone(),
            shared_with_window: *shared,
        })
    })
}

fn with_entry<T>(id: &str, f: impl FnOnce(&mut Entry) -> T) -> T {
    ENTRIES.with(|e| f(e.borrow_mut().entry(id.to_string()).or_default()))
}

/// Call `callback` each frame the viewport `id` (its `id` attribute) paints,
/// before its texture is shown: draw into the texture there.
pub fn on_frame(id: &str, callback: impl FnMut(Frame) + 'static) {
    with_entry(id, |e| e.on_frame = Some(Box::new(callback)));
}

/// Call `callback` with the pointer, wheel and key input the viewport `id`
/// receives.
pub fn on_input(id: &str, callback: impl FnMut(&Input) + 'static) {
    with_entry(id, |e| e.on_input = Some(Box::new(callback)));
}

/// Show `texture` in the viewport `id`, in place of the one before. It is
/// made on [`gpu`]'s device, `Rgba8Unorm` with `COPY_SRC` ([`USAGES`]);
/// a texture of another device is refused ([`TextureError::Device`]).
pub fn register_texture(id: &str, texture: wgpu::Texture) -> Result<(), TextureError> {
    if texture.format() != FORMAT {
        return Err(TextureError::Format(texture.format()));
    }
    if !texture.usage().contains(wgpu::TextureUsages::COPY_SRC) {
        return Err(TextureError::Usage(texture.usage()));
    }
    let Some(gpu) = gpu() else {
        return Err(TextureError::NoDevice);
    };
    if !made_on(&gpu.device, &texture) {
        return Err(TextureError::Device);
    }
    let number = TEXTURES.fetch_add(1, Ordering::Relaxed);
    with_entry(id, |e| e.texture = Some((texture, number)));
    Ok(())
}

/// Whether `texture` belongs to `device`. wgpu names no texture's device, but
/// refuses, as a validation error, a copy of a texture of another device: one
/// pixel copied in a command buffer that is never submitted, the error
/// caught in a scope.
///
/// That holds for devices of one wgpu `Instance` (every device made from
/// [`gpu`]'s adapter). A texture of another instance is named by an id that
/// instance gave it: wgpu panics when this instance has no such id (caught:
/// refused too), and takes it for this instance's resource of the same
/// number when there is one, which no check here can see.
fn made_on(device: &wgpu::Device, texture: &wgpu::Texture) -> bool {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let same = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        copy_is_valid(device, texture)
    }))
    .unwrap_or(false);
    std::panic::set_hook(before);
    same
}

fn copy_is_valid(device: &wgpu::Device, texture: &wgpu::Texture) -> bool {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rustx viewport3d device check"),
        size: 4,
        usage: wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: None,
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    drop(encoder.finish());
    pollster::block_on(scope.pop()).is_none()
}

/// The last resort, for a machine with no wgpu adapter at all (not even a
/// software one: a macOS virtual machine without Metal): show `rgba`,
/// `width` x `height` pixels drawn on the processor by the application
/// (unpremultiplied alpha, rows top to bottom), stretched to the box. A
/// texture registered for the same viewport is shown instead when there is
/// one. Much slower than a texture: every frame is a picture handed over.
pub fn set_pixels(id: &str, width: u32, height: u32, rgba: Vec<u8>) -> Result<(), PixelsError> {
    let expected = width as usize * height as usize * 4;
    if rgba.len() != expected || expected == 0 {
        return Err(PixelsError {
            expected,
            got: rgba.len(),
        });
    }
    let image = ImageData {
        data: rgba.into(),
        format: ImageFormat::Rgba8,
        alpha_type: ImageAlphaType::Alpha,
        width,
        height,
    };
    with_entry(id, |e| e.pixels = Some(image));
    Ok(())
}

/// Why no wgpu device could be made for the viewports, if none could: the
/// application then draws with [`set_pixels`], or says so on the page. A
/// viewport with nothing to show paints a grey box crossed in red.
pub fn gpu_error() -> Option<String> {
    GPU_ERROR.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Show nothing in the viewport `id` any more.
pub fn unregister_texture(id: &str) {
    with_entry(id, |e| {
        e.texture = None;
        e.pixels = None;
    });
}

/// Paint the viewport `id` every frame (`true`, an animation), or only when
/// the page changes or [`request_redraw`] is called (`false`, the default).
pub fn set_continuous(id: &str, continuous: bool) {
    with_entry(id, |e| e.continuous = continuous);
    if continuous {
        request_redraw();
    }
}

/// Paint the window again soon: a viewport's picture changed. Callable from
/// any thread.
pub fn request_redraw() {
    REDRAW.store(true, Ordering::Release);
    rustx_runtime::host::wake();
}

/// Whether [`request_redraw`] was called since the last frame.
pub(crate) fn take_redraw() -> bool {
    REDRAW.swap(false, Ordering::AcqRel)
}

/// Run the viewport's callback, taken out of the table while it runs so
/// that it may call this module's functions.
fn call<T: ?Sized>(
    id: &str,
    take: impl Fn(&mut Entry) -> &mut Option<Box<T>>,
    run: impl FnOnce(&mut Box<T>),
) {
    let Some(mut callback) =
        ENTRIES.with(|e| e.borrow_mut().get_mut(id).and_then(|e| take(e).take()))
    else {
        return;
    };
    run(&mut callback);
    ENTRIES.with(|e| {
        let mut entries = e.borrow_mut();
        let slot = take(entries.entry(id.to_string()).or_default());
        // A callback that set a new one keeps the new one.
        if slot.is_none() {
            *slot = Some(callback);
        }
    });
}

/// How the viewport's texture reaches the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// Not painted since the window's painter started.
    Unknown,
    /// Registered with the GPU painter.
    Window,
    /// Read back to the processor.
    Readback,
    /// No wgpu adapter: nothing to show.
    Nothing,
}

/// The widget on each `rx-viewport3d` element.
pub(crate) struct Viewport3D {
    id: String,
    mode: Mode,
    /// The texture registered with the GPU painter: its id there, its number.
    shown: Option<(ResourceId, u64)>,
}

impl Viewport3D {
    pub(crate) fn new() -> Self {
        Viewport3D {
            id: String::new(),
            mode: Mode::Unknown,
            shown: None,
        }
    }

    /// The window's device if it paints on one, a device of our own if not.
    fn start(&mut self, ctx: &mut dyn RenderContext) {
        if let Some(handle) = ctx
            .renderer_specific_context()
            .and_then(|any| any.downcast::<DeviceHandle>().ok())
        {
            DEVICE.with(|d| *d.borrow_mut() = Some((*handle, true)));
            self.mode = Mode::Window;
            return;
        }
        // Painted on the processor: one device of our own for every viewport.
        let have = DEVICE.with(|d| d.borrow().as_ref().is_some_and(|(_, shared)| !shared));
        if have || own_device() {
            self.mode = Mode::Readback;
        } else {
            self.mode = Mode::Nothing;
        }
    }
}

/// A wgpu device with no window, for the processor's painter: the adapter
/// wgpu picks (`WGPU_ADAPTER_NAME`, `WGPU_BACKEND` choose), else wgpu's
/// fallback adapter, a software one (llvmpipe or Lavapipe on Linux, WARP on
/// Windows). With neither, [`gpu_error`] says why.
fn own_device() -> bool {
    let (features, limits) = requirements();
    let instance = || {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if let Some(backends) = wgpu::Backends::from_env() {
            descriptor.backends = backends;
        }
        wgpu::Instance::new(descriptor)
    };
    // wgpu panics when `WGPU_ADAPTER_NAME` names no adapter: one more
    // reason to try the fallback adapter, not to stop the program.
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let first = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pollster::block_on(DeviceHandle::new_from_compatible_surface(
            instance(),
            None,
            features,
            limits.clone(),
        ))
        .map_err(|e| e.to_string())
    }))
    .unwrap_or_else(|_| Err("WGPU_ADAPTER_NAME names no adapter".to_string()));
    std::panic::set_hook(before);
    let handle = match first {
        Ok(handle) => Ok(handle),
        Err(first) => {
            let instance = instance();
            pollster::block_on(async {
                let adapter = instance
                    .request_adapter(&wgpu::RequestAdapterOptions {
                        force_fallback_adapter: true,
                        ..Default::default()
                    })
                    .await
                    .map_err(|e| format!("{first}; no fallback adapter either ({e})"))?;
                let (device, queue) = adapter
                    .request_device(&wgpu::DeviceDescriptor {
                        label: Some("rustx viewport3d (fallback adapter)"),
                        required_features: features.unwrap_or_default() & adapter.features(),
                        required_limits: limits.unwrap_or_default(),
                        ..Default::default()
                    })
                    .await
                    .map_err(|e| format!("{first}; the fallback adapter gave no device ({e})"))?;
                eprintln!(
                    "rustx-native: <Viewport3D> on wgpu's fallback adapter ({}): software, slower",
                    adapter.get_info().name
                );
                Ok::<_, String>(DeviceHandle {
                    instance,
                    adapter,
                    device,
                    queue,
                })
            })
        }
    };
    match handle {
        Ok(handle) => {
            if crate::render::frame_log() {
                eprintln!(
                    "rustx-native: <Viewport3D> device: {}",
                    handle.adapter.get_info().name
                );
            }
            DEVICE.with(|d| *d.borrow_mut() = Some((handle, false)));
            true
        }
        Err(e) => {
            eprintln!(
                "rustx-native: no wgpu device for <Viewport3D> ({e}); it shows only what \
                 `viewport3d::set_pixels` hands it"
            );
            *GPU_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = Some(e.to_string());
            false
        }
    }
}

impl blitz_dom::Widget for Viewport3D {
    fn attribute_changed(&mut self, name: &str, _old: Option<&str>, new: Option<&str>) {
        if name == "id" {
            self.id = new.unwrap_or_default().to_string();
        }
    }

    fn can_create_surfaces(&mut self, ctx: &mut dyn RenderContext) {
        self.start(ctx);
    }

    fn destroy_surfaces(&mut self) {
        // The painter that held the texture is gone, and its registrations
        // with it.
        self.mode = Mode::Unknown;
        self.shown = None;
    }

    fn requires_redraw(&self) -> bool {
        ENTRIES.with(|e| e.borrow().get(&self.id).is_some_and(|e| e.continuous))
    }

    fn handle_event(&mut self, event: &UiEvent) {
        let Some(input) = input_of(&event.data) else {
            return;
        };
        call(&self.id, |e| &mut e.on_input, |f| f(&input));
    }

    fn paint(
        &mut self,
        ctx: &mut dyn RenderContext,
        _styles: &ComputedStyles,
        width: u32,
        height: u32,
        scale: f64,
    ) -> Scene {
        if self.mode == Mode::Unknown {
            self.start(ctx);
        }
        let frame = Frame {
            width,
            height,
            scale,
        };
        call(&self.id, |e| &mut e.on_frame, |f| f(frame));
        let mut scene = Scene::new();
        let (texture, pixels) = ENTRIES.with(|e| {
            e.borrow()
                .get(&self.id)
                .map(|e| (e.texture.clone(), e.pixels.clone()))
                .unwrap_or_default()
        });
        let rect = Rect::new(0.0, 0.0, width as f64, height as f64);
        let texture = texture.filter(|_| matches!(self.mode, Mode::Window | Mode::Readback));
        let Some((texture, number)) = texture else {
            if let Some((old, _)) = self.shown.take() {
                ctx.unregister_resource(old);
            }
            match pixels {
                Some(image) => image_fill(&mut scene, image, &rect),
                None if self.mode == Mode::Nothing => no_device(&mut scene, &rect),
                None => {}
            }
            return scene;
        };
        let (tw, th) = (texture.width().max(1), texture.height().max(1));
        // The texture stretched over the element's box.
        let stretch =
            Affine::scale_non_uniform(width as f64 / tw as f64, height as f64 / th as f64);
        match self.mode {
            Mode::Window => {
                if self.shown.is_none_or(|(_, n)| n != number) {
                    if let Some((old, _)) = self.shown.take() {
                        ctx.unregister_resource(old);
                    }
                    match ctx.try_register_custom_resource(Box::new(texture)) {
                        Ok(id) => self.shown = Some((id, number)),
                        Err(e) => eprintln!("rustx-native: <Viewport3D> texture refused: {e:?}"),
                    }
                }
                if let Some((id, _)) = self.shown {
                    let brush = ImageBrush {
                        image: id,
                        sampler: Default::default(),
                    };
                    scene.fill(
                        Fill::NonZero,
                        Affine::IDENTITY,
                        PaintRef::Resource(brush),
                        Some(stretch),
                        &rect,
                        AntiAliasing::Enabled,
                    );
                }
            }
            Mode::Readback => {
                let pixels = DEVICE.with(|d| {
                    d.borrow()
                        .as_ref()
                        .and_then(|(h, _)| read_back(&h.device, &h.queue, &texture))
                });
                if let Some(pixels) = pixels {
                    let image = ImageData {
                        data: pixels.into(),
                        format: ImageFormat::Rgba8,
                        alpha_type: ImageAlphaType::Alpha,
                        width: tw,
                        height: th,
                    };
                    image_fill(&mut scene, image, &rect);
                }
            }
            Mode::Unknown | Mode::Nothing => {}
        }
        scene
    }
}

/// `image` stretched over `rect`.
fn image_fill(scene: &mut Scene, image: ImageData, rect: &Rect) {
    let stretch = Affine::scale_non_uniform(
        rect.width() / image.width.max(1) as f64,
        rect.height() / image.height.max(1) as f64,
    );
    // Pixel for pixel (the usual case: the texture made at the frame's
    // size), nearest sampling: the same picture, a cheaper paint.
    let exact = (image.width as f64, image.height as f64) == (rect.width(), rect.height());
    let mut brush = ImageBrush::new(image);
    if exact {
        brush.sampler.quality = peniko::ImageQuality::Low;
    }
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        PaintRef::Image(brush.as_ref()),
        Some(stretch),
        rect,
        AntiAliasing::Enabled,
    );
}

/// What a viewport with no device and nothing to show paints: a grey box
/// crossed in red, so that the failure is seen, not a blank.
fn no_device(scene: &mut Scene, rect: &Rect) {
    use peniko::Color;
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        Color::from_rgb8(64, 64, 64),
        None,
        rect,
        AntiAliasing::Enabled,
    );
    let mut cross = kurbo::BezPath::new();
    cross.move_to((rect.x0, rect.y0));
    cross.line_to((rect.x1, rect.y1));
    cross.move_to((rect.x1, rect.y0));
    cross.line_to((rect.x0, rect.y1));
    scene.stroke(
        &kurbo::Stroke::new(3.0),
        Affine::IDENTITY,
        Color::from_rgb8(220, 40, 40),
        None,
        &cross,
        AntiAliasing::Enabled,
    );
}

/// The input a viewport hands the application, from Blitz's.
fn input_of(data: &UiEventData) -> Option<Input> {
    let pointer = |kind, e: &blitz_traits::events::BlitzPointerEvent| Input::Pointer {
        kind,
        x: e.coords.client_x,
        y: e.coords.client_y,
        button: e.button as u8,
        buttons: e.buttons.bits(),
        keys: e.mods.into(),
    };
    let key = |down, e: &blitz_traits::events::BlitzKeyEvent| Input::Key {
        key: e.key.to_string(),
        code: e.code.to_string(),
        down,
        repeat: e.is_auto_repeating,
        keys: e.modifiers.into(),
    };
    Some(match data {
        UiEventData::PointerMove(e) => pointer(PointerKind::Move, e),
        UiEventData::PointerDown(e) => pointer(PointerKind::Down, e),
        UiEventData::PointerUp(e) => pointer(PointerKind::Up, e),
        UiEventData::PointerCancel(e) | UiEventData::PointerLeave(e) => {
            pointer(PointerKind::Leave, e)
        }
        UiEventData::Wheel(e) => {
            let (dx, dy) = e.delta.to_pixels(16.0);
            Input::Wheel {
                x: e.coords.client_x,
                y: e.coords.client_y,
                dx,
                dy,
                keys: e.mods.into(),
            }
        }
        UiEventData::KeyDown(e) => key(true, e),
        UiEventData::KeyUp(e) => key(false, e),
        _ => return None,
    })
}

/// Rows of `width` RGBA pixels, `padded` bytes apart as a copy to a buffer
/// lays them, put end to end.
pub(crate) fn unpad(bytes: &[u8], width: u32, height: u32, padded: u32) -> Vec<u8> {
    let row = width as usize * 4;
    let mut out = Vec::with_capacity(row * height as usize);
    for y in 0..height as usize {
        let at = y * padded as usize;
        out.extend_from_slice(&bytes[at..at + row]);
    }
    out
}

/// `texture`'s pixels, RGBA, rows top to bottom. Waits for the GPU.
pub fn read_back(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
) -> Option<Vec<u8>> {
    let (width, height) = (texture.width(), texture.height());
    if width == 0 || height == 0 {
        return None;
    }
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = (width * 4).div_ceil(align) * align;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rustx viewport3d read back"),
        size: padded as u64 * height as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = sender.send(r);
    });
    device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
    receiver.recv().ok()?.ok()?;
    let pixels = unpad(&slice.get_mapped_range().ok()?, width, height, padded);
    buffer.unmap();
    Some(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_viewport_with_no_device_paints_a_crossed_box() {
        let mut scene = Scene::new();
        no_device(&mut scene, &Rect::new(0.0, 0.0, 40.0, 20.0));
        // A grey fill, then the red cross over it: never a blank.
        assert_eq!(scene.commands.len(), 2);
    }

    #[test]
    fn rows_lose_their_padding() {
        // 2x2 pixels, rows 12 bytes apart (8 of pixels, 4 of padding).
        let bytes: Vec<u8> = (0..24).collect();
        let out = unpad(&bytes, 2, 2, 12);
        assert_eq!(
            out,
            [0, 1, 2, 3, 4, 5, 6, 7, 12, 13, 14, 15, 16, 17, 18, 19]
        );
    }

    #[test]
    fn a_texture_of_the_wrong_kind_is_refused_before_any_gpu() {
        // No device needed to say no: format and usage are checked first,
        // but a texture needs a device to exist. Only the error text here.
        let e = TextureError::Format(wgpu::TextureFormat::Bgra8Unorm);
        assert!(e.to_string().contains("Rgba8Unorm"));
    }

    #[test]
    fn callbacks_are_kept_per_viewport_and_may_replace_themselves() {
        use std::rc::Rc;
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = seen.clone();
        on_frame("a", move |f| s.borrow_mut().push(("a", f.width)));
        let s = seen.clone();
        on_frame("b", move |f| {
            s.borrow_mut().push(("b", f.width));
            // Calling the module from inside a callback does not deadlock.
            set_continuous("b", true);
        });
        let frame = |width| Frame {
            width,
            height: 1,
            scale: 1.0,
        };
        call("a", |e| &mut e.on_frame, |f| f(frame(10)));
        call("b", |e| &mut e.on_frame, |f| f(frame(20)));
        call("b", |e| &mut e.on_frame, |f| f(frame(30)));
        assert_eq!(*seen.borrow(), [("a", 10), ("b", 20), ("b", 30)]);
        let mut widget = Viewport3D::new();
        blitz_dom::Widget::attribute_changed(&mut widget, "id", None, Some("b"));
        assert!(blitz_dom::Widget::requires_redraw(&widget));
        assert!(take_redraw());
        assert!(!take_redraw());
    }
}
