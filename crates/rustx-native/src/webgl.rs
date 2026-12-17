//! WebGL 1 and 2 in the native window.
//!
//! Each WebGL canvas gets an OpenGL ES 3 context of the system's own, opened
//! through EGL (`libEGL.so.1`, loaded when the first context is asked for,
//! so a program runs where there is none: `getContext("webgl2")` then
//! answers `null`, as a browser without WebGL does). The context draws into
//! a framebuffer of the canvas's size, which stands for WebGL's default
//! framebuffer; when a frame is shown its pixels are read back and become
//! the canvas's image, as a 2D canvas's are.
//!
//! WebGL's calls are OpenGL ES 3's, its constants OpenGL's values, and its
//! shaders GLSL ES 1.00 or 3.00, which the driver compiles as they are. So
//! `js/dom.js` keeps the objects and the state WebGL defines on top (what
//! is bound, the extensions, the context attributes) and this side makes
//! the calls: the ones with numbers only through [`call`] and an op number,
//! the ones with data or text through functions of their own.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::rc::Rc;

use blitz_dom::Document as _;
use glow::HasContext;
use khronos_egl as egl;
use rquickjs::{Ctx, Function, Object, Value};

type Egl = egl::DynamicInstance<egl::EGL1_5>;

/// EGL, loaded once per thread (the window's).
struct System {
    egl: Egl,
    display: egl::Display,
    config: egl::Config,
    /// `GL_RENDERER`, for the error that says which driver refused.
    renderer: RefCell<String>,
}

/// What `getContext` was asked for (WebGL's `WebGLContextAttributes`).
#[derive(Clone, Copy)]
struct Attributes {
    alpha: bool,
    depth: bool,
    stencil: bool,
    antialias: bool,
    premultiplied: bool,
}

/// One WebGL context.
struct Gl {
    context: egl::Context,
    gl: glow::Context,
    version: u8,
    attributes: Attributes,
    width: i32,
    height: i32,
    samples: i32,
    /// Stands for the default framebuffer.
    fbo: glow::NativeFramebuffer,
    color: glow::NativeRenderbuffer,
    depth: Option<glow::NativeRenderbuffer>,
    /// With antialiasing: where the multisampled pixels are resolved to.
    resolve: Option<(glow::NativeFramebuffer, glow::NativeRenderbuffer)>,
    flip_y: bool,
    premultiply: bool,
    colorspace: i32,
    syncs: HashMap<u32, glow::NativeFence>,
    next_sync: u32,
}

thread_local! {
    static SYSTEM: RefCell<Option<Option<Rc<System>>>> = const { RefCell::new(None) };
    static CONTEXTS: RefCell<HashMap<u32, Gl>> = RefCell::new(HashMap::new());
    static CURRENT: Cell<u32> = const { Cell::new(0) };
    static NEXT: Cell<u32> = const { Cell::new(1) };
}

const PLATFORM_SURFACELESS_MESA: egl::Enum = 0x31DD;
const BACK: u32 = 0x0405;
const UNPACK_FLIP_Y_WEBGL: u32 = 0x9240;
const UNPACK_PREMULTIPLY_ALPHA_WEBGL: u32 = 0x9241;
const UNPACK_COLORSPACE_CONVERSION_WEBGL: u32 = 0x9243;
const BROWSER_DEFAULT_WEBGL: i32 = 0x9244;
const MAX_TEXTURE_MAX_ANISOTROPY: u32 = 0x84FF;

fn system() -> Option<Rc<System>> {
    SYSTEM.with(|cell| {
        let mut cell = cell.borrow_mut();
        if cell.is_none() {
            *cell = Some(open_system().map(Rc::new));
        }
        cell.clone().flatten()
    })
}

fn open_system() -> Option<System> {
    // SAFETY: loads libEGL.so.1 by name and resolves EGL 1.5's entry points;
    // a system without it answers an error, and WebGL is then unavailable.
    let egl = unsafe { Egl::load_required() }.ok()?;
    // Without a window of its own: Mesa's surfaceless platform, else the
    // default display (both draw into framebuffers only).
    // SAFETY: EGL_DEFAULT_DISPLAY is the null native display every platform accepts.
    let display = unsafe {
        egl.get_platform_display(
            PLATFORM_SURFACELESS_MESA,
            egl::DEFAULT_DISPLAY,
            &[egl::ATTRIB_NONE],
        )
    }
    .ok()
    .or_else(|| unsafe { egl.get_display(egl::DEFAULT_DISPLAY) })?;
    egl.initialize(display).ok()?;
    egl.bind_api(egl::OPENGL_ES_API).ok()?;
    let config = egl
        .choose_first_config(
            display,
            &[
                egl::RENDERABLE_TYPE,
                egl::OPENGL_ES3_BIT,
                egl::SURFACE_TYPE,
                0,
                egl::NONE,
            ],
        )
        .ok()??;
    Some(System {
        egl,
        display,
        config,
        renderer: RefCell::new(String::new()),
    })
}

/// Run `f` with context `id` current.
fn with<R>(id: u32, f: impl FnOnce(&mut Gl) -> R) -> Option<R> {
    let system = system()?;
    CONTEXTS.with(|all| {
        let mut all = all.borrow_mut();
        let gl = all.get_mut(&id)?;
        if CURRENT.get() != id {
            system
                .egl
                .make_current(system.display, None, None, Some(gl.context))
                .ok()?;
            CURRENT.set(id);
        }
        Some(f(gl))
    })
}

fn nz(name: f64) -> Option<NonZeroU32> {
    NonZeroU32::new(name as u32)
}

/// The names of the GL objects JS holds: OpenGL's own.
fn name_of(n: NonZeroU32) -> f64 {
    n.get() as f64
}

impl Gl {
    /// (Re)make the framebuffer that stands for the default one, at the
    /// canvas's size, keeping what JS has bound.
    fn allocate(&mut self) {
        let gl = &self.gl;
        // SAFETY: calls on this context, current on this thread (see `with`).
        unsafe {
            let draw = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING) as u32;
            let read = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING) as u32;
            let rb = gl.get_parameter_i32(glow::RENDERBUFFER_BINDING) as u32;
            let old = self.fbo.0.get();
            let (w, h) = (self.width.max(1), self.height.max(1));
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(self.color));
            gl.renderbuffer_storage_multisample(
                glow::RENDERBUFFER,
                self.samples,
                glow::RGBA8,
                w,
                h,
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::RENDERBUFFER,
                Some(self.color),
            );
            if let Some(depth) = self.depth {
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
                let (format, attachment) = if self.attributes.stencil {
                    (glow::DEPTH24_STENCIL8, glow::DEPTH_STENCIL_ATTACHMENT)
                } else {
                    (glow::DEPTH_COMPONENT24, glow::DEPTH_ATTACHMENT)
                };
                gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, self.samples, format, w, h);
                gl.framebuffer_renderbuffer(
                    glow::FRAMEBUFFER,
                    attachment,
                    glow::RENDERBUFFER,
                    Some(depth),
                );
            }
            if let Some((fbo, color)) = self.resolve {
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(color));
                gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, w, h);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                gl.framebuffer_renderbuffer(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::RENDERBUFFER,
                    Some(color),
                );
            }
            let back = |n: u32| {
                if n == 0 || n == old {
                    Some(self.fbo)
                } else {
                    NonZeroU32::new(n).map(glow::NativeFramebuffer)
                }
            };
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, back(draw));
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, back(read));
            gl.bind_renderbuffer(
                glow::RENDERBUFFER,
                NonZeroU32::new(rb).map(glow::NativeRenderbuffer),
            );
        }
    }

    fn default_bound(&self, target: u32) -> bool {
        let pname = if target == glow::READ_FRAMEBUFFER {
            glow::READ_FRAMEBUFFER_BINDING
        } else {
            glow::DRAW_FRAMEBUFFER_BINDING
        };
        // SAFETY: a query on this context, current on this thread.
        unsafe { self.gl.get_parameter_i32(pname) as u32 == self.fbo.0.get() }
    }

    /// The default framebuffer's pixels, resolved: (framebuffer to read, done).
    /// Saves and restores what it changes.
    #[allow(clippy::too_many_arguments)] // glReadPixels' own arguments
    fn read_default(&self, x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, out: &mut [u8]) {
        let gl = &self.gl;
        // SAFETY: calls on this context, current on this thread.
        unsafe {
            let draw = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING) as u32;
            let read = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING) as u32;
            let pack = gl.get_parameter_i32(glow::PIXEL_PACK_BUFFER_BINDING) as u32;
            let scissor = gl.is_enabled(glow::SCISSOR_TEST);
            let discard = gl.is_enabled(glow::RASTERIZER_DISCARD);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::RASTERIZER_DISCARD);
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            let source = match self.resolve {
                Some((fbo, _)) => {
                    let (cw, ch) = (self.width.max(1), self.height.max(1));
                    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.fbo));
                    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(fbo));
                    gl.blit_framebuffer(
                        0,
                        0,
                        cw,
                        ch,
                        0,
                        0,
                        cw,
                        ch,
                        glow::COLOR_BUFFER_BIT,
                        glow::NEAREST,
                    );
                    fbo
                }
                None => self.fbo,
            };
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(source));
            gl.read_buffer(glow::COLOR_ATTACHMENT0);
            gl.read_pixels(
                x,
                y,
                w,
                h,
                format,
                ty,
                glow::PixelPackData::Slice(Some(out)),
            );
            gl.bind_framebuffer(
                glow::DRAW_FRAMEBUFFER,
                NonZeroU32::new(draw).map(glow::NativeFramebuffer),
            );
            gl.bind_framebuffer(
                glow::READ_FRAMEBUFFER,
                NonZeroU32::new(read).map(glow::NativeFramebuffer),
            );
            gl.bind_buffer(
                glow::PIXEL_PACK_BUFFER,
                NonZeroU32::new(pack).map(glow::NativeBuffer),
            );
            if scissor {
                gl.enable(glow::SCISSOR_TEST);
            }
            if discard {
                gl.enable(glow::RASTERIZER_DISCARD);
            }
        }
    }
}

fn create(version: f64, width: f64, height: f64, attrs: Object<'_>) -> f64 {
    let Some(system) = system() else { return -1.0 };
    let flag = |name: &str, default: bool| {
        attrs
            .get::<_, Option<bool>>(name)
            .ok()
            .flatten()
            .unwrap_or(default)
    };
    let attributes = Attributes {
        alpha: flag("alpha", true),
        depth: flag("depth", true),
        stencil: flag("stencil", false),
        antialias: flag("antialias", true),
        premultiplied: flag("premultipliedAlpha", true),
    };
    let Ok(context) = system.egl.create_context(
        system.display,
        system.config,
        None,
        &[egl::CONTEXT_MAJOR_VERSION, 3, egl::NONE],
    ) else {
        return -1.0;
    };
    if system
        .egl
        .make_current(system.display, None, None, Some(context))
        .is_err()
    {
        let _ = system.egl.destroy_context(system.display, context);
        return -1.0;
    }
    let id = NEXT.get();
    NEXT.set(id + 1);
    CURRENT.set(id);
    // SAFETY: the context made current just above; the loader returns the
    // driver's entry points, or null for ones it lacks.
    let gl = unsafe {
        glow::Context::from_loader_function(|name| {
            system
                .egl
                .get_proc_address(name)
                .map_or(std::ptr::null(), |f| f as *const _)
        })
    };
    // SAFETY: calls on the context made current above.
    let made = unsafe {
        *system.renderer.borrow_mut() = gl.get_parameter_string(glow::RENDERER);
        let samples = if attributes.antialias {
            gl.get_parameter_i32(glow::MAX_SAMPLES).min(4)
        } else {
            0
        };
        (|| -> Result<Gl, String> {
            let fbo = gl.create_framebuffer()?;
            let color = gl.create_renderbuffer()?;
            let depth = if attributes.depth || attributes.stencil {
                Some(gl.create_renderbuffer()?)
            } else {
                None
            };
            let resolve = if samples > 0 {
                Some((gl.create_framebuffer()?, gl.create_renderbuffer()?))
            } else {
                None
            };
            Ok(Gl {
                context,
                gl,
                version: if version >= 2.0 { 2 } else { 1 },
                attributes,
                width: width as i32,
                height: height as i32,
                samples,
                fbo,
                color,
                depth,
                resolve,
                flip_y: false,
                premultiply: false,
                colorspace: BROWSER_DEFAULT_WEBGL,
                syncs: HashMap::new(),
                next_sync: 1,
            })
        })()
    };
    let Ok(mut made) = made else {
        let _ = system.egl.destroy_context(system.display, context);
        return -1.0;
    };
    made.allocate();
    // SAFETY: the context is current.
    unsafe {
        made.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(made.fbo));
        made.gl
            .viewport(0, 0, made.width.max(1), made.height.max(1));
        made.gl.scissor(0, 0, made.width.max(1), made.height.max(1));
        // The default framebuffer starts transparent black.
        made.gl.clear_color(0.0, 0.0, 0.0, 0.0);
        made.gl
            .clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT | glow::STENCIL_BUFFER_BIT);
    }
    CONTEXTS.with(|all| all.borrow_mut().insert(id, made));
    id as f64
}

fn destroy(id: f64) {
    let Some(system) = system() else { return };
    if let Some(gl) = CONTEXTS.with(|all| all.borrow_mut().remove(&(id as u32))) {
        let _ = system.egl.make_current(system.display, None, None, None);
        CURRENT.set(0);
        drop(gl.gl);
        let _ = system.egl.destroy_context(system.display, gl.context);
    }
}

/// Show the default framebuffer in canvas `node`.
fn present(id: f64, node: f64) {
    let Some(frame) = with(id as u32, |gl| {
        let (w, h) = (gl.width.max(1), gl.height.max(1));
        let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
        gl.read_default(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, &mut pixels);
        // GL's rows go up, an image's down.
        let row = w as usize * 4;
        let mut flipped = vec![0u8; pixels.len()];
        for (y, line) in pixels.chunks_exact(row).enumerate() {
            let to = (h as usize - 1 - y) * row;
            flipped[to..to + row].copy_from_slice(line);
        }
        for px in flipped.as_chunks_mut::<4>().0 {
            if !gl.attributes.alpha {
                px[3] = 255;
            } else if gl.attributes.premultiplied && px[3] != 0 && px[3] != 255 {
                let a = px[3] as u32;
                for c in &mut px[..3] {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        (w as u32, h as u32, flipped)
    }) else {
        return;
    };
    crate::js::with_doc_pub(|doc| {
        if let Some(n) = doc.ids.get(&(node as u64)).copied() {
            crate::canvas::show(&mut doc.html.inner_mut(), n, frame.0, frame.1, frame.2);
        }
    });
}

fn resize(id: f64, width: f64, height: f64) {
    with(id as u32, |gl| {
        gl.width = width as i32;
        gl.height = height as i32;
        gl.allocate();
    });
}

macro_rules! ops {
    ($($name:ident),* $(,)?) => {
        // The names are the WebGL functions'.
        #[allow(non_camel_case_types, clippy::upper_case_acronyms, clippy::enum_variant_names)]
        #[derive(Clone, Copy)]
        enum Op { $($name),* }
        const OPS: &[Op] = &[$(Op::$name),*];
        const OP_NAMES: &[&str] = &[$(stringify!($name)),*];
    };
}

ops!(
    activeTexture,
    attachShader,
    bindBuffer,
    bindBufferBase,
    bindBufferRange,
    bindFramebuffer,
    bindRenderbuffer,
    bindSampler,
    bindTexture,
    bindTransformFeedback,
    bindVertexArray,
    beginQuery,
    endQuery,
    beginTransformFeedback,
    endTransformFeedback,
    pauseTransformFeedback,
    resumeTransformFeedback,
    blendColor,
    blendEquation,
    blendEquationSeparate,
    blendFunc,
    blendFuncSeparate,
    blitFramebuffer,
    checkFramebufferStatus,
    clear,
    clearColor,
    clearDepth,
    clearStencil,
    clearBufferfi,
    colorMask,
    compileShader,
    copyTexImage2D,
    copyTexSubImage2D,
    copyTexSubImage3D,
    copyBufferSubData,
    createBuffer,
    createFramebuffer,
    createProgram,
    createRenderbuffer,
    createShader,
    createTexture,
    createVertexArray,
    createQuery,
    createSampler,
    createTransformFeedback,
    cullFace,
    deleteBuffer,
    deleteFramebuffer,
    deleteProgram,
    deleteRenderbuffer,
    deleteShader,
    deleteTexture,
    deleteVertexArray,
    deleteQuery,
    deleteSampler,
    deleteSync,
    deleteTransformFeedback,
    depthFunc,
    depthMask,
    depthRange,
    detachShader,
    disable,
    disableVertexAttribArray,
    drawArrays,
    drawArraysInstanced,
    drawElements,
    drawElementsInstanced,
    drawRangeElements,
    enable,
    enableVertexAttribArray,
    finish,
    flush,
    framebufferRenderbuffer,
    framebufferTexture2D,
    framebufferTextureLayer,
    frontFace,
    generateMipmap,
    getError,
    hint,
    isEnabled,
    lineWidth,
    linkProgram,
    pixelStorei,
    polygonOffset,
    readBuffer,
    renderbufferStorage,
    renderbufferStorageMultisample,
    sampleCoverage,
    samplerParameteri,
    samplerParameterf,
    scissor,
    stencilFunc,
    stencilFuncSeparate,
    stencilMask,
    stencilMaskSeparate,
    stencilOp,
    stencilOpSeparate,
    texParameteri,
    texParameterf,
    texStorage2D,
    texStorage3D,
    uniformBlockBinding,
    useProgram,
    validateProgram,
    vertexAttribDivisor,
    vertexAttribPointer,
    vertexAttribIPointer,
    vertexAttrib4f,
    viewport,
    uniform1f,
    uniform2f,
    uniform3f,
    uniform4f,
    uniform1i,
    uniform2i,
    uniform3i,
    uniform4i,
    uniform1ui,
    uniform2ui,
    uniform3ui,
    uniform4ui,
    getBufferParameter,
    getProgramParameter,
    getShaderParameter,
    getTexParameter,
    getRenderbufferParameter,
    getFramebufferAttachmentParameter,
    getQueryParameter,
    getQuery,
    getSamplerParameter,
    getSyncParameter,
    getActiveUniformBlockParameter,
    getVertexAttrib,
    fenceSync,
    clientWaitSync,
    waitSync,
    getIndexedParameter,
    isDefaultFramebuffer,
);

/// The calls made of numbers: `op` and its arguments, in WebGL's order;
/// objects are their GL names (0 for null). Returns the call's result, or 0.
fn call(id: u32, op: u32, a: &[f64]) -> f64 {
    let Some(&op) = OPS.get(op as usize) else {
        return 0.0;
    };
    with(id, |c| {
        let n = |k: usize| a.get(k).copied().unwrap_or(0.0);
        let i = |k: usize| n(k) as i32;
        let u = |k: usize| n(k) as u32;
        let f = |k: usize| n(k) as f32;
        let b = |k: usize| n(k) != 0.0;
        let buffer = |k: usize| nz(n(k)).map(glow::NativeBuffer);
        let texture = |k: usize| nz(n(k)).map(glow::NativeTexture);
        let program = |k: usize| nz(n(k)).map(glow::NativeProgram);
        let shader = |k: usize| nz(n(k)).map(glow::NativeShader);
        let renderbuffer = |k: usize| nz(n(k)).map(glow::NativeRenderbuffer);
        let query = |k: usize| nz(n(k)).map(glow::NativeQuery);
        let sampler = |k: usize| nz(n(k)).map(glow::NativeSampler);
        let location = |k: usize| glow::NativeUniformLocation(u(k));
        let default_fbo = c.fbo;
        let gl = &c.gl;
        // SAFETY: every call is on this context, current on this thread (see
        // `with`), with names JS got from this context; the driver reports a
        // wrong one through `getError`, as WebGL does.
        unsafe {
            match op {
                Op::activeTexture => gl.active_texture(u(0)),
                Op::attachShader => {
                    if let (Some(p), Some(s)) = (program(0), shader(1)) {
                        gl.attach_shader(p, s)
                    }
                }
                Op::bindBuffer => gl.bind_buffer(u(0), buffer(1)),
                Op::bindBufferBase => gl.bind_buffer_base(u(0), u(1), buffer(2)),
                Op::bindBufferRange => gl.bind_buffer_range(u(0), u(1), buffer(2), i(3), i(4)),
                Op::bindFramebuffer => gl.bind_framebuffer(u(0), Some(nz(n(1)).map(glow::NativeFramebuffer).unwrap_or(default_fbo))),
                Op::bindRenderbuffer => gl.bind_renderbuffer(u(0), renderbuffer(1)),
                Op::bindSampler => gl.bind_sampler(u(0), sampler(1)),
                Op::bindTexture => gl.bind_texture(u(0), texture(1)),
                Op::bindTransformFeedback => gl.bind_transform_feedback(u(0), nz(n(1)).map(glow::NativeTransformFeedback)),
                Op::bindVertexArray => gl.bind_vertex_array(nz(n(0)).map(glow::NativeVertexArray)),
                Op::beginQuery => {
                    if let Some(q) = query(1) {
                        gl.begin_query(u(0), q)
                    }
                }
                Op::endQuery => gl.end_query(u(0)),
                Op::beginTransformFeedback => gl.begin_transform_feedback(u(0)),
                Op::endTransformFeedback => gl.end_transform_feedback(),
                Op::pauseTransformFeedback => gl.pause_transform_feedback(),
                Op::resumeTransformFeedback => gl.resume_transform_feedback(),
                Op::blendColor => gl.blend_color(f(0), f(1), f(2), f(3)),
                Op::blendEquation => gl.blend_equation(u(0)),
                Op::blendEquationSeparate => gl.blend_equation_separate(u(0), u(1)),
                Op::blendFunc => gl.blend_func(u(0), u(1)),
                Op::blendFuncSeparate => gl.blend_func_separate(u(0), u(1), u(2), u(3)),
                Op::blitFramebuffer => gl.blit_framebuffer(i(0), i(1), i(2), i(3), i(4), i(5), i(6), i(7), u(8), u(9)),
                Op::checkFramebufferStatus => return gl.check_framebuffer_status(u(0)) as f64,
                Op::clear => gl.clear(u(0)),
                Op::clearColor => gl.clear_color(f(0), f(1), f(2), f(3)),
                Op::clearDepth => gl.clear_depth_f32(f(0)),
                Op::clearStencil => gl.clear_stencil(i(0)),
                Op::clearBufferfi => gl.clear_buffer_depth_stencil(u(0), u(1), f(2), i(3)),
                Op::colorMask => gl.color_mask(b(0), b(1), b(2), b(3)),
                Op::compileShader => {
                    if let Some(s) = shader(0) {
                        gl.compile_shader(s)
                    }
                }
                Op::copyTexImage2D => gl.copy_tex_image_2d(u(0), i(1), u(2), i(3), i(4), i(5), i(6), i(7)),
                Op::copyTexSubImage2D => gl.copy_tex_sub_image_2d(u(0), i(1), i(2), i(3), i(4), i(5), i(6), i(7)),
                Op::copyTexSubImage3D => gl.copy_tex_sub_image_3d(u(0), i(1), i(2), i(3), i(4), i(5), i(6), i(7), i(8)),
                Op::copyBufferSubData => gl.copy_buffer_sub_data(u(0), u(1), i(2), i(3), i(4)),
                Op::createBuffer => return gl.create_buffer().map(|o| name_of(o.0)).unwrap_or(0.0),
                Op::createFramebuffer => return gl.create_framebuffer().map(|o| name_of(o.0)).unwrap_or(0.0),
                Op::createProgram => return gl.create_program().map(|o| name_of(o.0)).unwrap_or(0.0),
                Op::createRenderbuffer => return gl.create_renderbuffer().map(|o| name_of(o.0)).unwrap_or(0.0),
                Op::createShader => return gl.create_shader(u(0)).map(|o| name_of(o.0)).unwrap_or(0.0),
                Op::createTexture => return gl.create_texture().map(|o| name_of(o.0)).unwrap_or(0.0),
                Op::createVertexArray => return gl.create_vertex_array().map(|o| name_of(o.0)).unwrap_or(0.0),
                Op::createQuery => return gl.create_query().map(|o| name_of(o.0)).unwrap_or(0.0),
                Op::createSampler => return gl.create_sampler().map(|o| name_of(o.0)).unwrap_or(0.0),
                Op::createTransformFeedback => return gl.create_transform_feedback().map(|o| name_of(o.0)).unwrap_or(0.0),
                Op::cullFace => gl.cull_face(u(0)),
                Op::deleteBuffer => buffer(0).into_iter().for_each(|o| gl.delete_buffer(o)),
                Op::deleteFramebuffer => {
                    if let Some(o) = nz(n(0)).map(glow::NativeFramebuffer).filter(|o| *o != default_fbo) {
                        // Deleting the bound framebuffer binds the default one back.
                        let bound_draw = c.default_bound(glow::DRAW_FRAMEBUFFER);
                        gl.delete_framebuffer(o);
                        if !bound_draw && gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING) == 0 {
                            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(default_fbo));
                        }
                        if gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING) == 0 {
                            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(default_fbo));
                        }
                    }
                }
                Op::deleteProgram => program(0).into_iter().for_each(|o| gl.delete_program(o)),
                Op::deleteRenderbuffer => renderbuffer(0).into_iter().for_each(|o| gl.delete_renderbuffer(o)),
                Op::deleteShader => shader(0).into_iter().for_each(|o| gl.delete_shader(o)),
                Op::deleteTexture => texture(0).into_iter().for_each(|o| gl.delete_texture(o)),
                Op::deleteVertexArray => nz(n(0)).into_iter().for_each(|o| gl.delete_vertex_array(glow::NativeVertexArray(o))),
                Op::deleteQuery => query(0).into_iter().for_each(|o| gl.delete_query(o)),
                Op::deleteSampler => sampler(0).into_iter().for_each(|o| gl.delete_sampler(o)),
                Op::deleteSync => {
                    if let Some(s) = c.syncs.remove(&u(0)) {
                        c.gl.delete_sync(s)
                    }
                }
                Op::deleteTransformFeedback => nz(n(0)).into_iter().for_each(|o| gl.delete_transform_feedback(glow::NativeTransformFeedback(o))),
                Op::depthFunc => gl.depth_func(u(0)),
                Op::depthMask => gl.depth_mask(b(0)),
                Op::depthRange => gl.depth_range_f32(f(0), f(1)),
                Op::detachShader => {
                    if let (Some(p), Some(s)) = (program(0), shader(1)) {
                        gl.detach_shader(p, s)
                    }
                }
                Op::disable => gl.disable(u(0)),
                Op::disableVertexAttribArray => gl.disable_vertex_attrib_array(u(0)),
                Op::drawArrays => gl.draw_arrays(u(0), i(1), i(2)),
                Op::drawArraysInstanced => gl.draw_arrays_instanced(u(0), i(1), i(2), i(3)),
                Op::drawElements => gl.draw_elements(u(0), i(1), u(2), i(3)),
                Op::drawElementsInstanced => gl.draw_elements_instanced(u(0), i(1), u(2), i(3), i(4)),
                // The range is a hint to the driver; drawElements draws the same.
                Op::drawRangeElements => gl.draw_elements(u(0), i(3), u(4), i(5)),
                Op::enable => gl.enable(u(0)),
                Op::enableVertexAttribArray => gl.enable_vertex_attrib_array(u(0)),
                Op::finish => gl.finish(),
                Op::flush => gl.flush(),
                Op::framebufferRenderbuffer => gl.framebuffer_renderbuffer(u(0), u(1), u(2), renderbuffer(3)),
                Op::framebufferTexture2D => gl.framebuffer_texture_2d(u(0), u(1), u(2), texture(3), i(4)),
                Op::framebufferTextureLayer => gl.framebuffer_texture_layer(u(0), u(1), texture(2), i(3), i(4)),
                Op::frontFace => gl.front_face(u(0)),
                Op::generateMipmap => gl.generate_mipmap(u(0)),
                Op::getError => return gl.get_error() as f64,
                Op::hint => gl.hint(u(0), u(1)),
                Op::isEnabled => return gl.is_enabled(u(0)) as u8 as f64,
                Op::lineWidth => gl.line_width(f(0)),
                Op::linkProgram => {
                    if let Some(p) = program(0) {
                        gl.link_program(p)
                    }
                }
                Op::pixelStorei => match u(0) {
                    UNPACK_FLIP_Y_WEBGL => c.flip_y = b(1),
                    UNPACK_PREMULTIPLY_ALPHA_WEBGL => c.premultiply = b(1),
                    UNPACK_COLORSPACE_CONVERSION_WEBGL => c.colorspace = i(1),
                    pname => gl.pixel_store_i32(pname, i(1)),
                },
                Op::polygonOffset => gl.polygon_offset(f(0), f(1)),
                Op::readBuffer => {
                    let src = if u(0) == BACK && c.default_bound(glow::READ_FRAMEBUFFER) { glow::COLOR_ATTACHMENT0 } else { u(0) };
                    gl.read_buffer(src)
                }
                Op::renderbufferStorage => gl.renderbuffer_storage(u(0), u(1), i(2), i(3)),
                Op::renderbufferStorageMultisample => gl.renderbuffer_storage_multisample(u(0), i(1), u(2), i(3), i(4)),
                Op::sampleCoverage => gl.sample_coverage(f(0), b(1)),
                Op::samplerParameteri => sampler(0).into_iter().for_each(|s| gl.sampler_parameter_i32(s, u(1), i(2))),
                Op::samplerParameterf => sampler(0).into_iter().for_each(|s| gl.sampler_parameter_f32(s, u(1), f(2))),
                Op::scissor => gl.scissor(i(0), i(1), i(2), i(3)),
                Op::stencilFunc => gl.stencil_func(u(0), i(1), u(2)),
                Op::stencilFuncSeparate => gl.stencil_func_separate(u(0), u(1), i(2), u(3)),
                Op::stencilMask => gl.stencil_mask(u(0)),
                Op::stencilMaskSeparate => gl.stencil_mask_separate(u(0), u(1)),
                Op::stencilOp => gl.stencil_op(u(0), u(1), u(2)),
                Op::stencilOpSeparate => gl.stencil_op_separate(u(0), u(1), u(2), u(3)),
                Op::texParameteri => gl.tex_parameter_i32(u(0), u(1), i(2)),
                Op::texParameterf => gl.tex_parameter_f32(u(0), u(1), f(2)),
                Op::texStorage2D => gl.tex_storage_2d(u(0), i(1), u(2), i(3), i(4)),
                Op::texStorage3D => gl.tex_storage_3d(u(0), i(1), u(2), i(3), i(4), i(5)),
                Op::uniformBlockBinding => program(0).into_iter().for_each(|p| gl.uniform_block_binding(p, u(1), u(2))),
                Op::useProgram => gl.use_program(program(0)),
                Op::validateProgram => {
                    if let Some(p) = program(0) {
                        gl.validate_program(p)
                    }
                }
                Op::vertexAttribDivisor => gl.vertex_attrib_divisor(u(0), u(1)),
                Op::vertexAttribPointer => gl.vertex_attrib_pointer_f32(u(0), i(1), u(2), b(3), i(4), i(5)),
                Op::vertexAttribIPointer => gl.vertex_attrib_pointer_i32(u(0), i(1), u(2), i(3), i(4)),
                Op::vertexAttrib4f => gl.vertex_attrib_4_f32(u(0), f(1), f(2), f(3), f(4)),
                Op::viewport => gl.viewport(i(0), i(1), i(2), i(3)),
                Op::uniform1f => gl.uniform_1_f32(Some(&location(0)), f(1)),
                Op::uniform2f => gl.uniform_2_f32(Some(&location(0)), f(1), f(2)),
                Op::uniform3f => gl.uniform_3_f32(Some(&location(0)), f(1), f(2), f(3)),
                Op::uniform4f => gl.uniform_4_f32(Some(&location(0)), f(1), f(2), f(3), f(4)),
                Op::uniform1i => gl.uniform_1_i32(Some(&location(0)), i(1)),
                Op::uniform2i => gl.uniform_2_i32(Some(&location(0)), i(1), i(2)),
                Op::uniform3i => gl.uniform_3_i32(Some(&location(0)), i(1), i(2), i(3)),
                Op::uniform4i => gl.uniform_4_i32(Some(&location(0)), i(1), i(2), i(3), i(4)),
                Op::uniform1ui => gl.uniform_1_u32(Some(&location(0)), u(1)),
                Op::uniform2ui => gl.uniform_2_u32(Some(&location(0)), u(1), u(2)),
                Op::uniform3ui => gl.uniform_3_u32(Some(&location(0)), u(1), u(2), u(3)),
                Op::uniform4ui => gl.uniform_4_u32(Some(&location(0)), u(1), u(2), u(3), u(4)),
                Op::getBufferParameter => return gl.get_buffer_parameter_i32(u(0), u(1)) as f64,
                Op::getProgramParameter => return program(0).map(|p| gl.get_program_parameter_i32(p, u(1)) as f64).unwrap_or(0.0),
                // COMPILE_STATUS and KHR_parallel_shader_compile's COMPLETION_STATUS;
                // SHADER_TYPE and DELETE_STATUS are answered by the JS side.
                Op::getShaderParameter => {
                    return shader(0)
                        .map(|s| if u(1) == 0x91B1 { gl.get_shader_completion_status(s) } else { gl.get_shader_compile_status(s) } as u8 as f64)
                        .unwrap_or(0.0)
                }
                Op::getTexParameter => return gl.get_tex_parameter_f32(u(0), u(1)) as f64,
                Op::getRenderbufferParameter => return gl.get_renderbuffer_parameter_i32(u(0), u(1)) as f64,
                Op::getFramebufferAttachmentParameter => {
                    let mut attachment = u(1);
                    if c.default_bound(u(0)) {
                        attachment = match attachment {
                            BACK => glow::COLOR_ATTACHMENT0,
                            glow::DEPTH => glow::DEPTH_ATTACHMENT,
                            glow::STENCIL => glow::STENCIL_ATTACHMENT,
                            other => other,
                        };
                    }
                    return gl.get_framebuffer_attachment_parameter_i32(u(0), attachment, u(2)) as f64;
                }
                Op::getQueryParameter => return query(0).map(|q| gl.get_query_parameter_u32(q, u(1)) as f64).unwrap_or(0.0),
                Op::getQuery => return gl.get_query_parameter_u32_target(u(0), u(1)),
                Op::getSamplerParameter => return sampler(0).map(|s| gl.get_sampler_parameter_f32(s, u(1)) as f64).unwrap_or(0.0),
                Op::getSyncParameter => return c.syncs.get(&u(0)).map(|s| c.gl.get_sync_parameter_i32(*s, u(1)) as f64).unwrap_or(0.0),
                Op::getActiveUniformBlockParameter => {
                    return program(0).map(|p| gl.get_active_uniform_block_parameter_i32(p, u(1), u(2)) as f64).unwrap_or(0.0)
                }
                Op::getVertexAttrib => {
                    let mut out = [0.0f32; 4];
                    gl.get_vertex_attrib_parameter_f32_slice(u(0), u(1), &mut out);
                    return out[0] as f64;
                }
                Op::fenceSync => {
                    return match c.gl.fence_sync(u(0), u(1)) {
                        Ok(s) => {
                            let id = c.next_sync;
                            c.next_sync += 1;
                            c.syncs.insert(id, s);
                            id as f64
                        }
                        Err(_) => 0.0,
                    };
                }
                Op::clientWaitSync => {
                    return c.syncs.get(&u(0)).map(|s| c.gl.client_wait_sync(*s, u(1), n(2).min(i32::MAX as f64) as i32) as f64).unwrap_or(glow::WAIT_FAILED as f64)
                }
                Op::waitSync => {
                    if let Some(s) = c.syncs.get(&u(0)) {
                        c.gl.wait_sync(*s, u(1), u64::MAX)
                    }
                }
                Op::getIndexedParameter => return gl.get_parameter_indexed_i32(u(0), u(1)) as f64,
                Op::isDefaultFramebuffer => return c.default_bound(u(0)) as u8 as f64,
            }
        }
        0.0
    })
    .unwrap_or(0.0)
}

trait QueryTarget {
    unsafe fn get_query_parameter_u32_target(&self, target: u32, pname: u32) -> f64;
}

impl QueryTarget for glow::Context {
    /// `getQuery(target, CURRENT_QUERY)`: the active query's name.
    unsafe fn get_query_parameter_u32_target(&self, target: u32, _pname: u32) -> f64 {
        // glow has no glGetQueryiv; WebGL's only pname is CURRENT_QUERY, which
        // the JS side answers from what it began. Here: none.
        let _ = target;
        0.0
    }
}

/// The bytes of `view` (an ArrayBuffer) from `offset`, `len` long.
fn bytes<'a>(
    buffer: &'a Option<rquickjs::ArrayBuffer<'_>>,
    offset: f64,
    len: f64,
) -> Option<&'a [u8]> {
    let buffer = buffer.as_ref()?;
    // SAFETY: read at once, on the thread that owns the buffer, while no
    // JavaScript runs that could detach or resize it.
    let all = unsafe { buffer.as_bytes() }?;
    let start = (offset.max(0.0) as usize).min(all.len());
    let end = (start + len.max(0.0) as usize).min(all.len());
    Some(&all[start..end])
}

fn array_buffer<'js>(value: &Value<'js>) -> Option<rquickjs::ArrayBuffer<'js>> {
    value
        .as_object()
        .and_then(|o| rquickjs::ArrayBuffer::from_object(o.clone()))
}

/// Bytes per pixel of `format` and `ty`, for flipping rows.
fn pixel_size(format: u32, ty: u32) -> Option<usize> {
    let channels = match format {
        glow::RGBA | glow::RGBA_INTEGER => 4,
        glow::RGB | glow::RGB_INTEGER => 3,
        glow::RG | glow::RG_INTEGER | glow::LUMINANCE_ALPHA => 2,
        glow::RED | glow::RED_INTEGER | glow::ALPHA | glow::LUMINANCE | glow::DEPTH_COMPONENT => 1,
        _ => return None,
    };
    let size = match ty {
        glow::UNSIGNED_BYTE | glow::BYTE => 1,
        glow::UNSIGNED_SHORT | glow::SHORT | glow::HALF_FLOAT | 0x8D61 => 2,
        glow::UNSIGNED_INT | glow::INT | glow::FLOAT => 4,
        glow::UNSIGNED_SHORT_5_6_5
        | glow::UNSIGNED_SHORT_4_4_4_4
        | glow::UNSIGNED_SHORT_5_5_5_1 => return Some(2),
        glow::UNSIGNED_INT_2_10_10_10_REV
        | glow::UNSIGNED_INT_24_8
        | glow::UNSIGNED_INT_10F_11F_11F_REV
        | glow::UNSIGNED_INT_5_9_9_9_REV => return Some(4),
        _ => return None,
    };
    Some(channels * size)
}

fn flip_rows(data: &[u8], row: usize, rows: usize) -> Vec<u8> {
    let mut out = data.to_vec();
    if row == 0 {
        return out;
    }
    for (y, line) in data.chunks(row).take(rows).enumerate() {
        let to = (rows - 1 - y) * row;
        if to + line.len() <= out.len() {
            out[to..to + line.len()].copy_from_slice(line);
        }
    }
    out
}

/// A picture's straight RGBA pixels in the `format` and `ty` asked for.
fn convert(rgba: &[u8], premultiply: bool, format: u32, ty: u32) -> Option<Vec<u8>> {
    let px = |p: &[u8]| -> [f32; 4] {
        let a = p[3] as f32 / 255.0;
        let m = if premultiply { a } else { 1.0 };
        [
            p[0] as f32 / 255.0 * m,
            p[1] as f32 / 255.0 * m,
            p[2] as f32 / 255.0 * m,
            a,
        ]
    };
    let pick: &[usize] = match format {
        glow::RGBA => &[0, 1, 2, 3],
        glow::RGB => &[0, 1, 2],
        glow::RG => &[0, 1],
        glow::RED | glow::LUMINANCE => &[0],
        glow::ALPHA => &[3],
        glow::LUMINANCE_ALPHA => &[0, 3],
        _ => return None,
    };
    let mut out = Vec::with_capacity(rgba.len() / 4 * pick.len() * 4);
    for p in rgba.as_chunks::<4>().0 {
        let v = px(p);
        for &k in pick {
            match ty {
                glow::UNSIGNED_BYTE => out.push((v[k] * 255.0).round() as u8),
                glow::FLOAT => out.extend_from_slice(&v[k].to_le_bytes()),
                glow::HALF_FLOAT | 0x8D61 => out.extend_from_slice(&half(v[k]).to_le_bytes()),
                _ => return None,
            }
        }
    }
    Some(out)
}

/// An f32 in [0, 1] as an IEEE half.
fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mant = bits & 0x7f_ffff;
    if exp <= 0 {
        return sign;
    }
    if exp >= 31 {
        return sign | 0x7c00;
    }
    sign | ((exp as u16) << 10) | ((mant >> 13) as u16)
}

/// texImage2D/3D and texSubImage2D/3D. `kind`: 0 image 2D, 1 sub 2D, 2 image
/// 3D, 3 sub 3D. `data`: an ArrayBuffer (with offset and length), a number
/// (an offset in the bound PIXEL_UNPACK_BUFFER), or null.
#[allow(clippy::too_many_arguments)]
fn tex(id: f64, kind: f64, dims: rquickjs::Array<'_>, data: Value<'_>, offset: f64, len: f64) {
    let d: Vec<f64> = dims.iter::<f64>().flatten().collect();
    let g = |k: usize| d.get(k).copied().unwrap_or(0.0);
    let (target, level, ifmt, x, y, z, w, h, depth, border, format, ty) = (
        g(0) as u32,
        g(1) as i32,
        g(2) as i32,
        g(3) as i32,
        g(4) as i32,
        g(5) as i32,
        g(6) as i32,
        g(7) as i32,
        g(8) as i32,
        g(9) as i32,
        g(10) as u32,
        g(11) as u32,
    );
    let buffer = array_buffer(&data);
    with(id as u32, |c| {
        let flipped;
        let pixels = if let Some(offset) = data.as_number() {
            glow::PixelUnpackData::BufferOffset(offset as u32)
        } else {
            let slice = bytes(&buffer, offset, len);
            let slice = match (slice, c.flip_y, pixel_size(format, ty)) {
                (Some(s), true, Some(size)) if h > 1 => {
                    flipped = flip_rows(s, size * w.max(0) as usize, h as usize);
                    Some(flipped.as_slice())
                }
                (s, _, _) => s,
            };
            glow::PixelUnpackData::Slice(slice)
        };
        // SAFETY: the context is current; the slice outlives the call.
        unsafe {
            match kind as u8 {
                0 => {
                    c.gl.tex_image_2d(target, level, ifmt, w, h, border, format, ty, pixels)
                }
                1 => {
                    c.gl.tex_sub_image_2d(target, level, x, y, w, h, format, ty, pixels)
                }
                2 => {
                    c.gl.tex_image_3d(target, level, ifmt, w, h, depth, border, format, ty, pixels)
                }
                _ => {
                    c.gl.tex_sub_image_3d(target, level, x, y, z, w, h, depth, format, ty, pixels)
                }
            }
        }
    });
}

/// A texture from a picture: an `<img>`, a canvas (node id) or `{w, h, data}`.
/// Returns false when the picture has no pixels (not loaded yet).
fn tex_source(id: f64, kind: f64, dims: rquickjs::Array<'_>, source: Value<'_>) -> bool {
    let d: Vec<f64> = dims.iter::<f64>().flatten().collect();
    let g = |k: usize| d.get(k).copied().unwrap_or(0.0);
    let (target, level, ifmt, x, y, z, format, ty) = (
        g(0) as u32,
        g(1) as i32,
        g(2) as i32,
        g(3) as i32,
        g(4) as i32,
        g(5) as i32,
        g(10) as u32,
        g(11) as u32,
    );
    let picture = if let Some(node) = source.as_number() {
        crate::js::with_doc_pub(|doc| {
            doc.ids
                .get(&(node as u64))
                .copied()
                .and_then(|n| crate::canvas::source_of(&doc.html.inner(), n))
        })
        .flatten()
    } else if let Some(obj) = source.as_object() {
        let w: u32 = obj.get("w").unwrap_or(0);
        let h: u32 = obj.get("h").unwrap_or(0);
        let data = obj
            .get::<_, Value<'_>>("data")
            .ok()
            .and_then(|v| array_buffer(&v));
        bytes(&data, 0.0, f64::MAX)
            .filter(|b| b.len() >= (w * h * 4) as usize && w > 0 && h > 0)
            .map(|b| crate::canvas::Source {
                width: w,
                height: h,
                rgba: std::sync::Arc::new(b.to_vec()),
            })
    } else {
        None
    };
    let Some(picture) = picture else { return false };
    with(id as u32, |c| {
        let rgba = if c.flip_y {
            flip_rows(
                &picture.rgba,
                picture.width as usize * 4,
                picture.height as usize,
            )
        } else {
            picture.rgba.to_vec()
        };
        let Some(data) = convert(&rgba, c.premultiply, format, ty) else {
            return false;
        };
        let (w, h) = (picture.width as i32, picture.height as i32);
        // SAFETY: the context is current; rows of these formats are packed,
        // so unpacking starts from alignment 1 and goes back to what it was.
        unsafe {
            let align = c.gl.get_parameter_i32(glow::UNPACK_ALIGNMENT);
            let unpack = c.gl.get_parameter_i32(glow::PIXEL_UNPACK_BUFFER_BINDING) as u32;
            c.gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            c.gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            let pixels = glow::PixelUnpackData::Slice(Some(&data));
            match kind as u8 {
                0 => {
                    c.gl.tex_image_2d(target, level, ifmt, w, h, 0, format, ty, pixels)
                }
                1 => {
                    c.gl.tex_sub_image_2d(target, level, x, y, w, h, format, ty, pixels)
                }
                2 => {
                    c.gl.tex_image_3d(target, level, ifmt, w, h, 1, 0, format, ty, pixels)
                }
                _ => {
                    c.gl.tex_sub_image_3d(target, level, x, y, z, w, h, 1, format, ty, pixels)
                }
            }
            c.gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, align);
            c.gl.bind_buffer(
                glow::PIXEL_UNPACK_BUFFER,
                NonZeroU32::new(unpack).map(glow::NativeBuffer),
            );
        }
        true
    })
    .unwrap_or(false)
}

/// uniform*v and uniformMatrix*v. `kind`: 0-3 f32 vec1-4, 4-7 i32, 8-11
/// u32, 12 mat2, 13 mat3, 14 mat4, 15 mat2x3, 16 mat2x4, 17 mat3x2,
/// 18 mat3x4, 19 mat4x2, 20 mat4x3.
fn uniformv(
    id: f64,
    kind: f64,
    location: f64,
    data: Value<'_>,
    offset: f64,
    len: f64,
    transpose: bool,
) {
    let buffer = array_buffer(&data);
    with(id as u32, |c| {
        let Some(bytes) = bytes(&buffer, offset, len) else {
            return;
        };
        let loc = glow::NativeUniformLocation(location as u32);
        let loc = Some(&loc);
        let f: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let i: Vec<i32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let u: Vec<u32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let gl = &c.gl;
        // SAFETY: the context is current.
        unsafe {
            match kind as u8 {
                0 => gl.uniform_1_f32_slice(loc, &f),
                1 => gl.uniform_2_f32_slice(loc, &f),
                2 => gl.uniform_3_f32_slice(loc, &f),
                3 => gl.uniform_4_f32_slice(loc, &f),
                4 => gl.uniform_1_i32_slice(loc, &i),
                5 => gl.uniform_2_i32_slice(loc, &i),
                6 => gl.uniform_3_i32_slice(loc, &i),
                7 => gl.uniform_4_i32_slice(loc, &i),
                8 => gl.uniform_1_u32_slice(loc, &u),
                9 => gl.uniform_2_u32_slice(loc, &u),
                10 => gl.uniform_3_u32_slice(loc, &u),
                11 => gl.uniform_4_u32_slice(loc, &u),
                12 => gl.uniform_matrix_2_f32_slice(loc, transpose, &f),
                13 => gl.uniform_matrix_3_f32_slice(loc, transpose, &f),
                14 => gl.uniform_matrix_4_f32_slice(loc, transpose, &f),
                15 => gl.uniform_matrix_2x3_f32_slice(loc, transpose, &f),
                16 => gl.uniform_matrix_2x4_f32_slice(loc, transpose, &f),
                17 => gl.uniform_matrix_3x2_f32_slice(loc, transpose, &f),
                18 => gl.uniform_matrix_3x4_f32_slice(loc, transpose, &f),
                19 => gl.uniform_matrix_4x2_f32_slice(loc, transpose, &f),
                _ => gl.uniform_matrix_4x3_f32_slice(loc, transpose, &f),
            }
        }
    });
}

fn list<'js, T: rquickjs::IntoJs<'js>>(
    ctx: &Ctx<'js>,
    items: impl IntoIterator<Item = T>,
) -> rquickjs::Result<Value<'js>> {
    let out = rquickjs::Array::new(ctx.clone())?;
    for (i, v) in items.into_iter().enumerate() {
        out.set(i, v)?;
    }
    Ok(out.into_value())
}

/// `getParameter`: numbers, booleans, strings, or arrays (JS makes them
/// typed arrays and objects by pname).
fn parameter<'js>(ctx: Ctx<'js>, id: f64, pname: f64) -> rquickjs::Result<Value<'js>> {
    let pname = pname as u32;
    let out = with(id as u32, |c| -> rquickjs::Result<Value<'js>> {
        let gl = &c.gl;
        let floats = |count: usize| -> rquickjs::Result<Value<'js>> {
            let mut v = vec![0.0f32; count];
            // SAFETY: the context is current; `v` holds what the pname writes.
            unsafe { gl.get_parameter_f32_slice(pname, &mut v) };
            list(&ctx, v.into_iter().map(f64::from))
        };
        let ints = |count: usize| -> rquickjs::Result<Value<'js>> {
            let mut v = vec![0i32; count];
            // SAFETY: as above.
            unsafe { gl.get_parameter_i32_slice(pname, &mut v) };
            list(&ctx, v)
        };
        let text = |s: String| -> rquickjs::Result<Value<'js>> {
            Ok(rquickjs::String::from_str(ctx.clone(), &s)?.into_value())
        };
        // SAFETY: queries on the current context.
        unsafe {
            match pname {
                glow::VERSION => text(format!(
                    "WebGL {}.0 ({})",
                    c.version,
                    gl.get_parameter_string(glow::VERSION)
                )),
                glow::SHADING_LANGUAGE_VERSION => text(format!(
                    "WebGL GLSL ES {} ({})",
                    if c.version == 2 { "3.00" } else { "1.0" },
                    gl.get_parameter_string(glow::SHADING_LANGUAGE_VERSION)
                )),
                glow::VENDOR | glow::RENDERER => text("rustx".to_string()),
                // WEBGL_debug_renderer_info.
                0x9245 => text(gl.get_parameter_string(glow::VENDOR)),
                0x9246 => text(gl.get_parameter_string(glow::RENDERER)),
                glow::ALIASED_LINE_WIDTH_RANGE
                | glow::ALIASED_POINT_SIZE_RANGE
                | glow::DEPTH_RANGE => floats(2),
                glow::BLEND_COLOR | glow::COLOR_CLEAR_VALUE => floats(4),
                glow::VIEWPORT | glow::SCISSOR_BOX => ints(4),
                glow::MAX_VIEWPORT_DIMS => ints(2),
                glow::COLOR_WRITEMASK => {
                    let v: [bool; 4] = gl.get_parameter_bool_array(pname);
                    list(&ctx, v)
                }
                glow::LINE_WIDTH
                | glow::POLYGON_OFFSET_FACTOR
                | glow::POLYGON_OFFSET_UNITS
                | glow::SAMPLE_COVERAGE_VALUE
                | glow::DEPTH_CLEAR_VALUE
                | glow::MAX_TEXTURE_LOD_BIAS
                | MAX_TEXTURE_MAX_ANISOTROPY => Ok(Value::new_float(
                    ctx.clone(),
                    gl.get_parameter_f32(pname) as f64,
                )),
                glow::BLEND
                | glow::CULL_FACE
                | glow::DEPTH_TEST
                | glow::DITHER
                | glow::POLYGON_OFFSET_FILL
                | glow::SAMPLE_ALPHA_TO_COVERAGE
                | glow::SAMPLE_COVERAGE
                | glow::SCISSOR_TEST
                | glow::STENCIL_TEST
                | glow::DEPTH_WRITEMASK
                | glow::SAMPLE_COVERAGE_INVERT
                | glow::RASTERIZER_DISCARD
                | glow::TRANSFORM_FEEDBACK_ACTIVE
                | glow::TRANSFORM_FEEDBACK_PAUSED => {
                    Ok(Value::new_bool(ctx.clone(), gl.get_parameter_bool(pname)))
                }
                UNPACK_FLIP_Y_WEBGL => Ok(Value::new_bool(ctx.clone(), c.flip_y)),
                UNPACK_PREMULTIPLY_ALPHA_WEBGL => Ok(Value::new_bool(ctx.clone(), c.premultiply)),
                UNPACK_COLORSPACE_CONVERSION_WEBGL => Ok(Value::new_int(ctx.clone(), c.colorspace)),
                glow::FRAMEBUFFER_BINDING | glow::READ_FRAMEBUFFER_BINDING => {
                    let v = gl.get_parameter_i32(pname) as u32;
                    Ok(Value::new_int(
                        ctx.clone(),
                        if v == c.fbo.0.get() { 0 } else { v as i32 },
                    ))
                }
                // GL's unsigned "all bits" masks would come out negative.
                glow::STENCIL_WRITEMASK
                | glow::STENCIL_BACK_WRITEMASK
                | glow::STENCIL_VALUE_MASK
                | glow::STENCIL_BACK_VALUE_MASK => Ok(Value::new_float(
                    ctx.clone(),
                    gl.get_parameter_i64(pname) as u32 as f64,
                )),
                glow::MAX_SAMPLES => Ok(Value::new_int(
                    ctx.clone(),
                    gl.get_parameter_i32(pname).max(c.samples),
                )),
                glow::SAMPLES => Ok(Value::new_int(
                    ctx.clone(),
                    if c.default_bound(glow::DRAW_FRAMEBUFFER) {
                        c.samples
                    } else {
                        gl.get_parameter_i32(pname)
                    },
                )),
                _ => Ok(Value::new_float(
                    ctx.clone(),
                    gl.get_parameter_i64(pname) as f64,
                )),
            }
        }
    });
    match out {
        Some(v) => v,
        None => Ok(Value::new_null(ctx)),
    }
}

/// `getActiveUniform`, `getActiveAttrib`, the uniform block's name.
fn gl_active<'js>(
    ctx: Ctx<'js>,
    id: f64,
    kind: f64,
    program: f64,
    index: f64,
) -> rquickjs::Result<Value<'js>> {
    let found = with(id as u32, |c| {
        let p = glow::NativeProgram(nz(program)?);
        // SAFETY: the context is current.
        unsafe {
            match kind as u8 {
                0 => {
                    c.gl.get_active_uniform(p, index as u32)
                        .map(|u| (u.size, u.utype, u.name))
                }
                1 => {
                    c.gl.get_active_attribute(p, index as u32)
                        .map(|a| (a.size, a.atype, a.name))
                }
                _ => Some((0, 0, c.gl.get_active_uniform_block_name(p, index as u32))),
            }
        }
    })
    .flatten();
    match found {
        Some((size, ty, name)) => {
            let out = rquickjs::Array::new(ctx.clone())?;
            out.set(0, size)?;
            out.set(1, ty)?;
            out.set(2, name)?;
            Ok(out.into_value())
        }
        None => Ok(Value::new_null(ctx)),
    }
}

fn gl_get_buffer_sub_data<'js>(
    ctx: Ctx<'js>,
    id: f64,
    target: f64,
    at: f64,
    len: f64,
) -> rquickjs::Result<rquickjs::ArrayBuffer<'js>> {
    let mut out = vec![0u8; len.max(0.0) as usize];
    with(id as u32, |c| {
        // SAFETY: the context is current; `out` is `len` long.
        unsafe { c.gl.get_buffer_sub_data(target as u32, at as i32, &mut out) }
    });
    rquickjs::ArrayBuffer::new(ctx, out)
}

fn gl_read_pixels<'js>(
    ctx: Ctx<'js>,
    id: f64,
    rect: Vec<f64>,
) -> rquickjs::Result<rquickjs::ArrayBuffer<'js>> {
    // [x, y, width, height, format, type]
    let r = |k: usize| rect.get(k).copied().unwrap_or(0.0);
    let (x, y) = (r(0), r(1));
    let (w, h, format, ty) = (
        r(2).max(0.0) as i32,
        r(3).max(0.0) as i32,
        r(4) as u32,
        r(5) as u32,
    );
    let size = pixel_size(format, ty).unwrap_or(4);
    let mut out = vec![0u8; size * w as usize * h as usize];
    with(id as u32, |c| {
        // SAFETY: the context is current; rows are packed (alignment 1
        // for the call, then restored), so `out` is exactly the size.
        unsafe {
            let align = c.gl.get_parameter_i32(glow::PACK_ALIGNMENT);
            c.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            if c.default_bound(glow::READ_FRAMEBUFFER) {
                c.read_default(x as i32, y as i32, w, h, format, ty, &mut out);
            } else {
                c.gl.read_pixels(
                    x as i32,
                    y as i32,
                    w,
                    h,
                    format,
                    ty,
                    glow::PixelPackData::Slice(Some(&mut out)),
                );
            }
            c.gl.pixel_store_i32(glow::PACK_ALIGNMENT, align);
        }
    });
    rquickjs::ArrayBuffer::new(ctx, out)
}

pub(crate) fn install<'js>(ctx: &Ctx<'js>, host: &Object<'js>) -> rquickjs::Result<()> {
    let gl = Object::new(ctx.clone())?;
    gl.set("create", Function::new(ctx.clone(), create)?)?;
    gl.set("destroy", Function::new(ctx.clone(), destroy)?)?;
    gl.set("present", Function::new(ctx.clone(), present)?)?;
    gl.set("resize", Function::new(ctx.clone(), resize)?)?;
    gl.set("ops", OP_NAMES.to_vec())?;
    let constants = Object::new(ctx.clone())?;
    for (name, value) in crate::webgl_consts::CONSTANTS {
        constants.set(*name, *value)?;
    }
    gl.set("constants", constants)?;
    gl.set(
        "call",
        Function::new(
            ctx.clone(),
            |id: f64, op: f64, args: rquickjs::prelude::Rest<f64>| {
                call(id as u32, op as u32, &args.0)
            },
        )?,
    )?;
    gl.set(
        "shaderSource",
        Function::new(ctx.clone(), |id: f64, shader: f64, source: String| {
            with(id as u32, |c| {
                if let Some(s) = nz(shader) {
                    // SAFETY: the context is current.
                    unsafe { c.gl.shader_source(glow::NativeShader(s), &source) }
                }
            });
        })?,
    )?;
    gl.set(
        "infoLog",
        Function::new(
            ctx.clone(),
            |id: f64, program: bool, object: f64| -> String {
                with(id as u32, |c| {
                    let Some(o) = nz(object) else {
                        return String::new();
                    };
                    // SAFETY: the context is current.
                    unsafe {
                        if program {
                            c.gl.get_program_info_log(glow::NativeProgram(o))
                        } else {
                            c.gl.get_shader_info_log(glow::NativeShader(o))
                        }
                    }
                })
                .unwrap_or_default()
            },
        )?,
    )?;
    // kind: 0 attribute, 1 uniform, 2 uniform block, 3 fragment data. -1: none.
    gl.set(
        "locate",
        Function::new(
            ctx.clone(),
            |id: f64, kind: f64, program: f64, name: String| -> f64 {
                with(id as u32, |c| {
                    let Some(p) = nz(program).map(glow::NativeProgram) else {
                        return -1.0;
                    };
                    // SAFETY: the context is current.
                    unsafe {
                        match kind as u8 {
                            0 => {
                                c.gl.get_attrib_location(p, &name)
                                    .map_or(-1.0, |l| l as f64)
                            }
                            1 => {
                                c.gl.get_uniform_location(p, &name)
                                    .map_or(-1.0, |l| l.0 as f64)
                            }
                            2 => {
                                c.gl.get_uniform_block_index(p, &name)
                                    .map_or(glow::INVALID_INDEX as f64, |l| l as f64)
                            }
                            _ => c.gl.get_frag_data_location(p, &name) as f64,
                        }
                    }
                })
                .unwrap_or(-1.0)
            },
        )?,
    )?;
    gl.set(
        "bindAttribLocation",
        Function::new(
            ctx.clone(),
            |id: f64, program: f64, index: f64, name: String| {
                with(id as u32, |c| {
                    if let Some(p) = nz(program) {
                        // SAFETY: the context is current.
                        unsafe {
                            c.gl.bind_attrib_location(glow::NativeProgram(p), index as u32, &name)
                        }
                    }
                });
            },
        )?,
    )?;
    // kind: 0 uniform, 1 attribute, 2 uniform block name. [size, type, name] or null.
    gl.set("active", Function::new(ctx.clone(), gl_active)?)?;
    gl.set("parameter", Function::new(ctx.clone(), parameter)?)?;
    gl.set(
        "extensions",
        Function::new(ctx.clone(), |id: f64| -> Vec<String> {
            with(id as u32, |c| {
                c.gl.supported_extensions().iter().cloned().collect()
            })
            .unwrap_or_default()
        })?,
    )?;
    gl.set(
        "precision",
        Function::new(
            ctx.clone(),
            |id: f64, shader: f64, precision: f64| -> Vec<i32> {
                with(id as u32, |c| {
                    // SAFETY: the context is current.
                    unsafe {
                        c.gl.get_shader_precision_format(shader as u32, precision as u32)
                    }
                    .map(|p| vec![p.range_min, p.range_max, p.precision])
                    .unwrap_or_else(|| vec![127, 127, 23])
                })
                .unwrap_or_default()
            },
        )?,
    )?;
    gl.set(
        "bufferData",
        Function::new(
            ctx.clone(),
            |id: f64, target: f64, data: Value<'_>, offset: f64, len: f64, usage: f64| {
                let buffer = array_buffer(&data);
                with(id as u32, |c| {
                    // SAFETY: the context is current.
                    unsafe {
                        match (data.as_number(), bytes(&buffer, offset, len)) {
                            (Some(size), _) => {
                                c.gl.buffer_data_size(target as u32, size as i32, usage as u32)
                            }
                            (None, Some(b)) => {
                                c.gl.buffer_data_u8_slice(target as u32, b, usage as u32)
                            }
                            _ => {}
                        }
                    }
                });
            },
        )?,
    )?;
    gl.set(
        "bufferSubData",
        Function::new(
            ctx.clone(),
            |id: f64, target: f64, at: f64, data: Value<'_>, offset: f64, len: f64| {
                let buffer = array_buffer(&data);
                with(id as u32, |c| {
                    if let Some(b) = bytes(&buffer, offset, len) {
                        // SAFETY: the context is current.
                        unsafe { c.gl.buffer_sub_data_u8_slice(target as u32, at as i32, b) }
                    }
                });
            },
        )?,
    )?;
    gl.set(
        "getBufferSubData",
        Function::new(ctx.clone(), gl_get_buffer_sub_data)?,
    )?;
    gl.set("tex", Function::new(ctx.clone(), tex)?)?;
    gl.set("texSource", Function::new(ctx.clone(), tex_source)?)?;
    gl.set("uniformv", Function::new(ctx.clone(), uniformv)?)?;
    gl.set("readPixels", Function::new(ctx.clone(), gl_read_pixels)?)?;
    gl.set(
        "drawBuffers",
        Function::new(ctx.clone(), |id: f64, buffers: Vec<f64>| {
            with(id as u32, |c| {
                let default = c.default_bound(glow::DRAW_FRAMEBUFFER);
                let list: Vec<u32> = buffers
                    .iter()
                    .map(|b| {
                        if default && *b as u32 == BACK {
                            glow::COLOR_ATTACHMENT0
                        } else {
                            *b as u32
                        }
                    })
                    .collect();
                // SAFETY: the context is current.
                unsafe { c.gl.draw_buffers(&list) }
            });
        })?,
    )?;
    gl.set(
        "invalidateFramebuffer",
        Function::new(
            ctx.clone(),
            |id: f64, target: f64, attachments: Vec<f64>| {
                with(id as u32, |c| {
                    let default = c.default_bound(target as u32);
                    let list: Vec<u32> = attachments
                        .iter()
                        .map(|a| match (default, *a as u32) {
                            (true, glow::COLOR) => glow::COLOR_ATTACHMENT0,
                            (true, glow::DEPTH) => glow::DEPTH_ATTACHMENT,
                            (true, glow::STENCIL) => glow::STENCIL_ATTACHMENT,
                            (_, other) => other,
                        })
                        .collect();
                    // SAFETY: the context is current.
                    unsafe { c.gl.invalidate_framebuffer(target as u32, &list) }
                });
            },
        )?,
    )?;
    // kind: 0 float, 1 int, 2 uint.
    gl.set(
        "clearBuffer",
        Function::new(
            ctx.clone(),
            |id: f64, kind: f64, buffer: f64, draw_buffer: f64, values: Vec<f64>| {
                with(id as u32, |c| {
                    // SAFETY: the context is current.
                    unsafe {
                        match kind as u8 {
                            0 => c.gl.clear_buffer_f32_slice(
                                buffer as u32,
                                draw_buffer as u32,
                                &values.iter().map(|v| *v as f32).collect::<Vec<_>>(),
                            ),
                            1 => c.gl.clear_buffer_i32_slice(
                                buffer as u32,
                                draw_buffer as u32,
                                &values.iter().map(|v| *v as i32).collect::<Vec<_>>(),
                            ),
                            _ => c.gl.clear_buffer_u32_slice(
                                buffer as u32,
                                draw_buffer as u32,
                                &values.iter().map(|v| *v as u32).collect::<Vec<_>>(),
                            ),
                        }
                    }
                });
            },
        )?,
    )?;
    gl.set(
        "transformFeedbackVaryings",
        Function::new(
            ctx.clone(),
            |id: f64, program: f64, varyings: Vec<String>, mode: f64| {
                with(id as u32, |c| {
                    if let Some(p) = nz(program) {
                        let names: Vec<&str> = varyings.iter().map(String::as_str).collect();
                        // SAFETY: the context is current.
                        unsafe {
                            c.gl.transform_feedback_varyings(
                                glow::NativeProgram(p),
                                &names,
                                mode as u32,
                            )
                        }
                    }
                });
            },
        )?,
    )?;
    gl.set(
        "activeUniforms",
        Function::new(
            ctx.clone(),
            |id: f64, program: f64, indices: Vec<f64>, pname: f64| -> Vec<i32> {
                with(id as u32, |c| {
                    let Some(p) = nz(program) else {
                        return Vec::new();
                    };
                    let list: Vec<u32> = indices.iter().map(|i| *i as u32).collect();
                    // SAFETY: the context is current.
                    unsafe {
                        c.gl.get_active_uniforms_parameter(
                            glow::NativeProgram(p),
                            &list,
                            pname as u32,
                        )
                    }
                })
                .unwrap_or_default()
            },
        )?,
    )?;
    gl.set(
        "currentVertexAttrib",
        Function::new(ctx.clone(), |id: f64, index: f64| -> Vec<f64> {
            with(id as u32, |c| {
                let mut out = [0.0f32; 4];
                // SAFETY: the context is current.
                unsafe {
                    c.gl.get_vertex_attrib_parameter_f32_slice(
                        index as u32,
                        glow::CURRENT_VERTEX_ATTRIB,
                        &mut out,
                    )
                };
                out.iter().map(|v| *v as f64).collect()
            })
            .unwrap_or_default()
        })?,
    )?;
    gl.set(
        "vertexAttribv",
        Function::new(ctx.clone(), |id: f64, index: f64, values: Vec<f64>| {
            with(id as u32, |c| {
                let mut v = [0.0f32, 0.0, 0.0, 1.0];
                for (k, x) in values.iter().take(4).enumerate() {
                    v[k] = *x as f32;
                }
                // SAFETY: the context is current.
                unsafe { c.gl.vertex_attrib_4_f32_slice(index as u32, &v) }
            });
        })?,
    )?;
    host.set("gl", gl)?;
    Ok(())
}
