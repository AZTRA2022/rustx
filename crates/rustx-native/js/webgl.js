// WebGL 1 and 2 for the native window: the objects and the state WebGL
// defines over OpenGL ES (what is bound, the extensions, the attributes),
// with the calls themselves made by `src/webgl.rs` on the system's OpenGL ES.
//
// `dom.js` calls `__rustx_webgl.create(canvas, version, attrs, helpers)`
// from `getContext`, and `__rustx_webgl.present()` once per frame.
"use strict";
(function () {
  const g = globalThis;
  const host = g.__host;
  if (!host || !host.gl) return;
  const gl = host.gl;
  const OP = {};
  gl.ops.forEach((name, i) => { OP[name] = i; });
  const C = gl.constants;
  let helpers = null;
  const live = new Set();

  // ---------------------------------------------------------------- objects
  class WebGLObject {
    constructor(ctx, name) { this._ctx = ctx; this._name = name; this._deleted = false; }
  }
  class WebGLBuffer extends WebGLObject {}
  class WebGLTexture extends WebGLObject {}
  class WebGLProgram extends WebGLObject {}
  class WebGLShader extends WebGLObject {}
  class WebGLFramebuffer extends WebGLObject {}
  class WebGLRenderbuffer extends WebGLObject {}
  class WebGLVertexArrayObject extends WebGLObject {}
  class WebGLQuery extends WebGLObject {}
  class WebGLSampler extends WebGLObject {}
  class WebGLSync extends WebGLObject {}
  class WebGLTransformFeedback extends WebGLObject {}
  class WebGLUniformLocation {
    constructor(program, location) { this._program = program; this._loc = location; }
  }
  class WebGLActiveInfo {
    constructor(size, type, name) { this.size = size; this.type = type; this.name = name; }
  }
  class WebGLShaderPrecisionFormat {
    constructor(min, max, precision) { this.rangeMin = min; this.rangeMax = max; this.precision = precision; }
  }
  const nameOf = (o) => (o && !o._deleted ? o._name : 0);

  // An ArrayBuffer or a view as [buffer, byte offset, byte length], with
  // WebGL 2's srcOffset/length counted in the view's elements.
  function bytes(data, srcOffset, length) {
    if (data instanceof ArrayBuffer) return [data, 0, data.byteLength];
    if (ArrayBuffer.isView(data)) {
      const size = data.BYTES_PER_ELEMENT || 1;
      const start = (srcOffset || 0) * size;
      const count = length ? length * size : data.byteLength - start;
      return [data.buffer, data.byteOffset + start, Math.max(0, count)];
    }
    return null;
  }
  function typed(data, Kind) {
    if (data instanceof Kind) return data;
    if (ArrayBuffer.isView(data)) return new Kind(data.buffer, data.byteOffset, data.byteLength / Kind.BYTES_PER_ELEMENT);
    return Kind.from(data || []);
  }

  // Which getParameter pname answers which binding.
  const BUFFER_BINDING = { 0x8892: 0x8894, 0x8f36: 0x8f36, 0x8f37: 0x8f37, 0x88eb: 0x88ed, 0x88ec: 0x88ef, 0x8c8e: 0x8c8f, 0x8a11: 0x8a28 };
  const TEXTURE_BINDING = { 0x0de1: 0x8069, 0x8513: 0x8514, 0x806f: 0x806a, 0x8c1a: 0x8c1d };
  const FLOAT_ARRAYS = { 0x846e: 2, 0x846d: 2, 0x0b70: 2, 0x8005: 4, 0x0c22: 4 };
  const INT_ARRAYS = { 0x0ba2: 4, 0x0c10: 4, 0x0d3a: 2 };

  class WebGLRenderingContext {
    constructor(canvas, id, version, attrs) {
      this.canvas = canvas;
      this._id = id;
      this._version = version;
      this._attrs = attrs;
      this._dirty = true;
      this._bound = {};
      this._unit = 0;
      this._units = [];
      this._vao = null;
      this._defaultElement = null;
      this._program = null;
      this._queries = {};
      this._samplers = [];
      this._extensions = null;
    }
    get drawingBufferWidth() { return this.canvas.width; }
    get drawingBufferHeight() { return this.canvas.height; }
    get drawingBufferColorSpace() { return "srgb"; }
    _call(op, ...args) { return gl.call(this._id, OP[op], ...args); }
    _drew() { if (!this._dirty) { this._dirty = true; host.wake(0); } }
    _make(Kind, op, ...args) { const name = this._call(op, ...args); return name ? new Kind(this, name) : null; }

    // Context.
    getContextAttributes() { return { ...this._attrs }; }
    isContextLost() { return false; }
    getSupportedExtensions() { return Object.keys(this._extensionTable()); }
    getExtension(name) {
      const table = this._extensionTable();
      const make = table[name];
      if (!make) return null;
      if (!this._extensions) this._extensions = {};
      return (this._extensions[name] ||= make());
    }
    _extensionTable() {
      const ext = new Set(gl.extensions(this._id));
      const has = (n) => ext.has(n);
      const t = {};
      const self = this;
      if (has("GL_EXT_texture_filter_anisotropic")) t.EXT_texture_filter_anisotropic = () => ({ TEXTURE_MAX_ANISOTROPY_EXT: 0x84fe, MAX_TEXTURE_MAX_ANISOTROPY_EXT: 0x84ff });
      if (has("GL_OES_texture_float_linear")) t.OES_texture_float_linear = () => ({});
      t.WEBGL_debug_renderer_info = () => ({ UNMASKED_VENDOR_WEBGL: 0x9245, UNMASKED_RENDERER_WEBGL: 0x9246 });
      t.WEBGL_lose_context = () => ({ loseContext() {}, restoreContext() {} });
      t.KHR_parallel_shader_compile = () => ({ COMPLETION_STATUS_KHR: 0x91b1 });
      if (this._version === 2) {
        t.EXT_color_buffer_float = () => ({});
        t.EXT_color_buffer_half_float = () => ({ RGBA16F_EXT: 0x881a, RGB16F_EXT: 0x881b, FRAMEBUFFER_ATTACHMENT_COMPONENT_TYPE_EXT: 0x8211, UNSIGNED_NORMALIZED_EXT: 0x8c17 });
        if (has("GL_EXT_float_blend")) t.EXT_float_blend = () => ({});
      } else {
        // WebGL 1's extensions are OpenGL ES 3's core.
        t.OES_texture_float = () => ({});
        t.OES_texture_half_float = () => ({ HALF_FLOAT_OES: 0x8d61 });
        t.OES_texture_half_float_linear = () => ({});
        t.OES_standard_derivatives = () => ({ FRAGMENT_SHADER_DERIVATIVE_HINT_OES: 0x8b8b });
        t.OES_element_index_uint = () => ({});
        t.OES_vertex_array_object = () => ({
          VERTEX_ARRAY_BINDING_OES: 0x85b5,
          createVertexArrayOES: () => self.createVertexArray(),
          deleteVertexArrayOES: (v) => self.deleteVertexArray(v),
          isVertexArrayOES: (v) => self.isVertexArray(v),
          bindVertexArrayOES: (v) => self.bindVertexArray(v),
        });
        t.ANGLE_instanced_arrays = () => ({
          VERTEX_ATTRIB_ARRAY_DIVISOR_ANGLE: 0x88fe,
          drawArraysInstancedANGLE: (m, f, c, n) => self.drawArraysInstanced(m, f, c, n),
          drawElementsInstancedANGLE: (m, c, ty, o, n) => self.drawElementsInstanced(m, c, ty, o, n),
          vertexAttribDivisorANGLE: (i, d) => self.vertexAttribDivisor(i, d),
        });
        t.WEBGL_depth_texture = () => ({ UNSIGNED_INT_24_8_WEBGL: 0x84fa });
        t.EXT_blend_minmax = () => ({ MIN_EXT: 0x8007, MAX_EXT: 0x8008 });
        t.EXT_shader_texture_lod = () => ({});
        t.EXT_frag_depth = () => ({});
        t.EXT_sRGB = () => ({ SRGB_EXT: 0x8c40, SRGB_ALPHA_EXT: 0x8c42, SRGB8_ALPHA8_EXT: 0x8c43, FRAMEBUFFER_ATTACHMENT_COLOR_ENCODING_EXT: 0x8210 });
        t.EXT_color_buffer_half_float = () => ({ RGBA16F_EXT: 0x881a, RGB16F_EXT: 0x881b });
        t.WEBGL_color_buffer_float = () => ({ RGBA32F_EXT: 0x8814 });
        t.WEBGL_draw_buffers = () => {
          const out = { drawBuffersWEBGL: (b) => self.drawBuffers(b), MAX_COLOR_ATTACHMENTS_WEBGL: 0x8cdf, MAX_DRAW_BUFFERS_WEBGL: 0x8824 };
          for (let i = 0; i < 16; i++) { out["COLOR_ATTACHMENT" + i + "_WEBGL"] = 0x8ce0 + i; out["DRAW_BUFFER" + i + "_WEBGL"] = 0x8825 + i; }
          return out;
        };
      }
      return t;
    }

    // Parameters.
    getParameter(p) {
      switch (p) {
        case 0x8b8d: return this._program;
        case 0x85b5: return this._vao;
        case 0x8895: return this._vao ? this._vao._element || null : this._defaultElement;
        case 0x8ca6: return this._bound.draw || null;
        case 0x8caa: return this._bound.read || null;
        case 0x8ca7: return this._bound.renderbuffer || null;
        case 0x8919: return this._samplers[this._unit] || null;
        case 0x8e25: return this._bound.transformFeedback || null;
        case 0x84e0: return 0x84c0 + this._unit;
        case 0x86a3: return new Uint32Array(0);
      }
      for (const target in BUFFER_BINDING) if (BUFFER_BINDING[target] === p) return this._bound["buffer" + target] || null;
      for (const target in TEXTURE_BINDING) if (TEXTURE_BINDING[target] === p) return (this._units[this._unit] || {})[target] || null;
      const v = gl.parameter(this._id, p);
      if (p in FLOAT_ARRAYS) return new Float32Array(v || []);
      if (p in INT_ARRAYS) return new Int32Array(v || []);
      return v;
    }
    getError() { return this._call("getError"); }
    isEnabled(cap) { return !!this._call("isEnabled", cap); }
    getShaderPrecisionFormat(shader, precision) { const [a, b, c] = gl.precision(this._id, shader, precision); return new WebGLShaderPrecisionFormat(a, b, c); }
    hint(t, m) { this._call("hint", t, m); }

    // State.
    enable(c) { this._call("enable", c); }
    disable(c) { this._call("disable", c); }
    activeTexture(t) { this._unit = t - 0x84c0; this._call("activeTexture", t); }
    blendColor(r, gr, b, a) { this._call("blendColor", r, gr, b, a); }
    blendEquation(m) { this._call("blendEquation", m); }
    blendEquationSeparate(a, b) { this._call("blendEquationSeparate", a, b); }
    blendFunc(s, d) { this._call("blendFunc", s, d); }
    blendFuncSeparate(a, b, c, d) { this._call("blendFuncSeparate", a, b, c, d); }
    clearColor(r, gr, b, a) { this._call("clearColor", r, gr, b, a); }
    clearDepth(d) { this._call("clearDepth", d); }
    clearStencil(s) { this._call("clearStencil", s); }
    colorMask(r, gr, b, a) { this._call("colorMask", +!!r, +!!gr, +!!b, +!!a); }
    cullFace(m) { this._call("cullFace", m); }
    depthFunc(f) { this._call("depthFunc", f); }
    depthMask(f) { this._call("depthMask", +!!f); }
    depthRange(n, f) { this._call("depthRange", n, f); }
    frontFace(m) { this._call("frontFace", m); }
    lineWidth(w) { this._call("lineWidth", w); }
    pixelStorei(p, v) { this._call("pixelStorei", p, typeof v === "boolean" ? +v : v); }
    polygonOffset(f, u) { this._call("polygonOffset", f, u); }
    sampleCoverage(v, inv) { this._call("sampleCoverage", v, +!!inv); }
    scissor(x, y, w, h) { this._call("scissor", x, y, w, h); }
    stencilFunc(f, r, m) { this._call("stencilFunc", f, r, m); }
    stencilFuncSeparate(face, f, r, m) { this._call("stencilFuncSeparate", face, f, r, m); }
    stencilMask(m) { this._call("stencilMask", m); }
    stencilMaskSeparate(face, m) { this._call("stencilMaskSeparate", face, m); }
    stencilOp(a, b, c) { this._call("stencilOp", a, b, c); }
    stencilOpSeparate(face, a, b, c) { this._call("stencilOpSeparate", face, a, b, c); }
    viewport(x, y, w, h) { this._call("viewport", x, y, w, h); }
    finish() { this._call("finish"); }
    flush() { this._call("flush"); }

    // Buffers.
    createBuffer() { return this._make(WebGLBuffer, "createBuffer"); }
    deleteBuffer(b) { if (b && !b._deleted) { this._call("deleteBuffer", b._name); b._deleted = true; } }
    isBuffer(b) { return b instanceof WebGLBuffer && !b._deleted && b._ctx === this; }
    bindBuffer(target, b) {
      if (target === 0x8893) { if (this._vao) this._vao._element = b; else this._defaultElement = b; }
      else this._bound["buffer" + target] = b;
      this._call("bindBuffer", target, nameOf(b));
    }
    bufferData(target, data, usage, srcOffset, length) {
      if (typeof data === "number") return gl.bufferData(this._id, target, data, 0, 0, usage);
      const b = bytes(data, srcOffset, length);
      if (b) gl.bufferData(this._id, target, b[0], b[1], b[2], usage);
    }
    bufferSubData(target, offset, data, srcOffset, length) {
      const b = bytes(data, srcOffset, length);
      if (b) gl.bufferSubData(this._id, target, offset, b[0], b[1], b[2]);
    }
    getBufferParameter(t, p) { return this._call("getBufferParameter", t, p); }

    // Shaders and programs.
    createShader(type) { const s = this._make(WebGLShader, "createShader", type); if (s) { s._type = type; s._source = ""; } return s; }
    deleteShader(s) { if (s && !s._deleted) { this._call("deleteShader", s._name); s._deleted = true; } }
    isShader(s) { return s instanceof WebGLShader && !s._deleted && s._ctx === this; }
    shaderSource(s, source) { if (!s) return; s._source = String(source); gl.shaderSource(this._id, s._name, s._source); }
    getShaderSource(s) { return s ? s._source : null; }
    compileShader(s) { if (s) this._call("compileShader", s._name); }
    getShaderParameter(s, p) {
      if (!s) return null;
      if (p === 0x8b4f) return s._type;
      if (p === 0x8b80) return s._deleted;
      return !!this._call("getShaderParameter", s._name, p);
    }
    getShaderInfoLog(s) { return s ? gl.infoLog(this._id, false, s._name) : null; }
    createProgram() { const p = this._make(WebGLProgram, "createProgram"); if (p) p._shaders = new Set(); return p; }
    deleteProgram(p) { if (p && !p._deleted) { this._call("deleteProgram", p._name); p._deleted = true; } }
    isProgram(p) { return p instanceof WebGLProgram && !p._deleted && p._ctx === this; }
    attachShader(p, s) { if (p && s) { p._shaders.add(s); this._call("attachShader", p._name, s._name); } }
    detachShader(p, s) { if (p && s) { p._shaders.delete(s); this._call("detachShader", p._name, s._name); } }
    getAttachedShaders(p) { return p ? [...p._shaders] : null; }
    linkProgram(p) { if (p) this._call("linkProgram", p._name); }
    validateProgram(p) { if (p) this._call("validateProgram", p._name); }
    useProgram(p) { this._program = p; this._call("useProgram", nameOf(p)); }
    getProgramParameter(p, pname) {
      if (!p) return null;
      if (pname === 0x8b80) return p._deleted;
      if (pname === 0x91b1) return true;
      const v = this._call("getProgramParameter", p._name, pname);
      return pname === 0x8b82 || pname === 0x8b83 ? !!v : v;
    }
    getProgramInfoLog(p) { return p ? gl.infoLog(this._id, true, p._name) : null; }
    getAttribLocation(p, name) { return p ? gl.locate(this._id, 0, p._name, String(name)) : -1; }
    bindAttribLocation(p, i, name) { if (p) gl.bindAttribLocation(this._id, p._name, i, String(name)); }
    getUniformLocation(p, name) {
      if (!p) return null;
      const loc = gl.locate(this._id, 1, p._name, String(name));
      return loc < 0 ? null : new WebGLUniformLocation(p, loc);
    }
    getActiveUniform(p, i) { const a = p && gl.active(this._id, 0, p._name, i); return a ? new WebGLActiveInfo(a[0], a[1], a[2]) : null; }
    getActiveAttrib(p, i) { const a = p && gl.active(this._id, 1, p._name, i); return a ? new WebGLActiveInfo(a[0], a[1], a[2]) : null; }
    getUniform() { return null; }

    // Uniforms: numbers through the op table, arrays as bytes.
    _u(op, loc, ...v) { if (loc) this._call(op, loc._loc, ...v); }
    uniform1f(l, x) { this._u("uniform1f", l, x); }
    uniform2f(l, x, y) { this._u("uniform2f", l, x, y); }
    uniform3f(l, x, y, z) { this._u("uniform3f", l, x, y, z); }
    uniform4f(l, x, y, z, w) { this._u("uniform4f", l, x, y, z, w); }
    uniform1i(l, x) { this._u("uniform1i", l, +x); }
    uniform2i(l, x, y) { this._u("uniform2i", l, x, y); }
    uniform3i(l, x, y, z) { this._u("uniform3i", l, x, y, z); }
    uniform4i(l, x, y, z, w) { this._u("uniform4i", l, x, y, z, w); }
    uniform1ui(l, x) { this._u("uniform1ui", l, x); }
    uniform2ui(l, x, y) { this._u("uniform2ui", l, x, y); }
    uniform3ui(l, x, y, z) { this._u("uniform3ui", l, x, y, z); }
    uniform4ui(l, x, y, z, w) { this._u("uniform4ui", l, x, y, z, w); }
    _uv(kind, Kind, loc, data, srcOffset, srcLength, transpose) {
      if (!loc) return;
      const b = bytes(typed(data, Kind), srcOffset, srcLength);
      gl.uniformv(this._id, kind, loc._loc, b[0], b[1], b[2], !!transpose);
    }
    uniform1fv(l, d, o, n) { this._uv(0, Float32Array, l, d, o, n); }
    uniform2fv(l, d, o, n) { this._uv(1, Float32Array, l, d, o, n); }
    uniform3fv(l, d, o, n) { this._uv(2, Float32Array, l, d, o, n); }
    uniform4fv(l, d, o, n) { this._uv(3, Float32Array, l, d, o, n); }
    uniform1iv(l, d, o, n) { this._uv(4, Int32Array, l, d, o, n); }
    uniform2iv(l, d, o, n) { this._uv(5, Int32Array, l, d, o, n); }
    uniform3iv(l, d, o, n) { this._uv(6, Int32Array, l, d, o, n); }
    uniform4iv(l, d, o, n) { this._uv(7, Int32Array, l, d, o, n); }
    uniform1uiv(l, d, o, n) { this._uv(8, Uint32Array, l, d, o, n); }
    uniform2uiv(l, d, o, n) { this._uv(9, Uint32Array, l, d, o, n); }
    uniform3uiv(l, d, o, n) { this._uv(10, Uint32Array, l, d, o, n); }
    uniform4uiv(l, d, o, n) { this._uv(11, Uint32Array, l, d, o, n); }
    uniformMatrix2fv(l, t, d, o, n) { this._uv(12, Float32Array, l, d, o, n, t); }
    uniformMatrix3fv(l, t, d, o, n) { this._uv(13, Float32Array, l, d, o, n, t); }
    uniformMatrix4fv(l, t, d, o, n) { this._uv(14, Float32Array, l, d, o, n, t); }
    uniformMatrix2x3fv(l, t, d, o, n) { this._uv(15, Float32Array, l, d, o, n, t); }
    uniformMatrix2x4fv(l, t, d, o, n) { this._uv(16, Float32Array, l, d, o, n, t); }
    uniformMatrix3x2fv(l, t, d, o, n) { this._uv(17, Float32Array, l, d, o, n, t); }
    uniformMatrix3x4fv(l, t, d, o, n) { this._uv(18, Float32Array, l, d, o, n, t); }
    uniformMatrix4x2fv(l, t, d, o, n) { this._uv(19, Float32Array, l, d, o, n, t); }
    uniformMatrix4x3fv(l, t, d, o, n) { this._uv(20, Float32Array, l, d, o, n, t); }

    // Vertex attributes.
    enableVertexAttribArray(i) { this._call("enableVertexAttribArray", i); }
    disableVertexAttribArray(i) { this._call("disableVertexAttribArray", i); }
    vertexAttribPointer(i, size, type, norm, stride, offset) { this._call("vertexAttribPointer", i, size, type, +!!norm, stride, offset); }
    vertexAttribIPointer(i, size, type, stride, offset) { this._call("vertexAttribIPointer", i, size, type, stride, offset); }
    vertexAttribDivisor(i, d) { this._call("vertexAttribDivisor", i, d); }
    vertexAttrib1f(i, x) { this._call("vertexAttrib4f", i, x, 0, 0, 1); }
    vertexAttrib2f(i, x, y) { this._call("vertexAttrib4f", i, x, y, 0, 1); }
    vertexAttrib3f(i, x, y, z) { this._call("vertexAttrib4f", i, x, y, z, 1); }
    vertexAttrib4f(i, x, y, z, w) { this._call("vertexAttrib4f", i, x, y, z, w); }
    vertexAttrib1fv(i, v) { gl.vertexAttribv(this._id, i, [v[0], 0, 0, 1]); }
    vertexAttrib2fv(i, v) { gl.vertexAttribv(this._id, i, [v[0], v[1], 0, 1]); }
    vertexAttrib3fv(i, v) { gl.vertexAttribv(this._id, i, [v[0], v[1], v[2], 1]); }
    vertexAttrib4fv(i, v) { gl.vertexAttribv(this._id, i, Array.from(v)); }
    getVertexAttrib(i, p) {
      if (p === 0x8626) return new Float32Array(gl.currentVertexAttrib(this._id, i));
      const v = this._call("getVertexAttrib", i, p);
      return p === 0x8622 || p === 0x886a || p === 0x88fd ? !!v : v;
    }
    getVertexAttribOffset() { return 0; }
    createVertexArray() { return this._make(WebGLVertexArrayObject, "createVertexArray"); }
    deleteVertexArray(v) { if (v && !v._deleted) { if (this._vao === v) this._vao = null; this._call("deleteVertexArray", v._name); v._deleted = true; } }
    isVertexArray(v) { return v instanceof WebGLVertexArrayObject && !v._deleted && v._ctx === this; }
    bindVertexArray(v) { this._vao = v || null; this._call("bindVertexArray", nameOf(v)); }

    // Drawing.
    clear(mask) { this._call("clear", mask); this._drew(); }
    drawArrays(m, f, c) { this._call("drawArrays", m, f, c); this._drew(); }
    drawElements(m, c, t, o) { this._call("drawElements", m, c, t, o); this._drew(); }
    drawArraysInstanced(m, f, c, n) { this._call("drawArraysInstanced", m, f, c, n); this._drew(); }
    drawElementsInstanced(m, c, t, o, n) { this._call("drawElementsInstanced", m, c, t, o, n); this._drew(); }
    drawRangeElements(m, s, e, c, t, o) { this._call("drawRangeElements", m, s, e, c, t, o); this._drew(); }
    drawBuffers(list) { gl.drawBuffers(this._id, Array.from(list)); }
    clearBufferfv(b, d, v, o) { gl.clearBuffer(this._id, 0, b, d, Array.from(v).slice(o || 0)); this._drew(); }
    clearBufferiv(b, d, v, o) { gl.clearBuffer(this._id, 1, b, d, Array.from(v).slice(o || 0)); this._drew(); }
    clearBufferuiv(b, d, v, o) { gl.clearBuffer(this._id, 2, b, d, Array.from(v).slice(o || 0)); this._drew(); }
    clearBufferfi(b, d, depth, stencil) { this._call("clearBufferfi", b, d, depth, stencil); this._drew(); }

    // Textures.
    createTexture() { return this._make(WebGLTexture, "createTexture"); }
    deleteTexture(t) { if (t && !t._deleted) { this._call("deleteTexture", t._name); t._deleted = true; } }
    isTexture(t) { return t instanceof WebGLTexture && !t._deleted && t._ctx === this; }
    bindTexture(target, t) { (this._units[this._unit] ||= {})[target] = t; this._call("bindTexture", target, nameOf(t)); }
    texParameteri(t, p, v) { this._call("texParameteri", t, p, v); }
    texParameterf(t, p, v) { this._call("texParameterf", t, p, v); }
    getTexParameter(t, p) { return this._call("getTexParameter", t, p); }
    generateMipmap(t) { this._call("generateMipmap", t); }
    texStorage2D(t, l, f, w, h) { this._call("texStorage2D", t, l, f, w, h); }
    texStorage3D(t, l, f, w, h, d) { this._call("texStorage3D", t, l, f, w, h, d); }
    copyTexImage2D(t, l, f, x, y, w, h, b) { this._call("copyTexImage2D", t, l, f, x, y, w, h, b); }
    copyTexSubImage2D(t, l, xo, yo, x, y, w, h) { this._call("copyTexSubImage2D", t, l, xo, yo, x, y, w, h); }
    copyTexSubImage3D(t, l, xo, yo, zo, x, y, w, h) { this._call("copyTexSubImage3D", t, l, xo, yo, zo, x, y, w, h); }
    // kind 0 image 2D, 1 sub 2D, 2 image 3D, 3 sub 3D; dims: [target, level,
    // internalformat, x, y, z, w, h, d, border, format, type].
    _tex(kind, dims, data, srcOffset) {
      if (data == null) return gl.tex(this._id, kind, dims, null, 0, 0);
      if (typeof data === "number") return gl.tex(this._id, kind, dims, data, 0, 0);
      const b = bytes(data, srcOffset);
      if (b) return gl.tex(this._id, kind, dims, b[0], b[1], b[2]);
      const src = helpers && helpers.source(data);
      if (!src) return;
      gl.texSource(this._id, kind, dims, src.ref);
    }
    texImage2D(t, l, f, ...a) {
      if (a.length === 3) return this._tex(0, [t, l, f, 0, 0, 0, 0, 0, 1, 0, a[0], a[1]], a[2]);
      const [w, h, border, format, type, data, off] = a;
      this._tex(0, [t, l, f, 0, 0, 0, w, h, 1, border, format, type], data, off);
    }
    texSubImage2D(t, l, x, y, ...a) {
      if (a.length === 3) return this._tex(1, [t, l, 0, x, y, 0, 0, 0, 1, 0, a[0], a[1]], a[2]);
      const [w, h, format, type, data, off] = a;
      this._tex(1, [t, l, 0, x, y, 0, w, h, 1, 0, format, type], data, off);
    }
    texImage3D(t, l, f, w, h, d, border, format, type, data, off) { this._tex(2, [t, l, f, 0, 0, 0, w, h, d, border, format, type], data, off); }
    texSubImage3D(t, l, x, y, z, w, h, d, format, type, data, off) { this._tex(3, [t, l, 0, x, y, z, w, h, d, 0, format, type], data, off); }
    compressedTexImage2D() { this._compressed(); }
    compressedTexSubImage2D() { this._compressed(); }
    compressedTexImage3D() { this._compressed(); }
    compressedTexSubImage3D() { this._compressed(); }
    // No compressed format is offered (getSupportedExtensions has none).
    _compressed() { host.log("warn", "WebGL: compressed textures are not offered by this window"); }

    // Framebuffers and renderbuffers.
    createFramebuffer() { return this._make(WebGLFramebuffer, "createFramebuffer"); }
    deleteFramebuffer(f) {
      if (!f || f._deleted) return;
      if (this._bound.draw === f) this._bound.draw = null;
      if (this._bound.read === f) this._bound.read = null;
      this._call("deleteFramebuffer", f._name);
      f._deleted = true;
    }
    isFramebuffer(f) { return f instanceof WebGLFramebuffer && !f._deleted && f._ctx === this; }
    bindFramebuffer(target, f) {
      if (target === 0x8d40 || target === 0x8ca9) this._bound.draw = f;
      if (target === 0x8d40 || target === 0x8ca8) this._bound.read = f;
      this._call("bindFramebuffer", target, nameOf(f));
    }
    checkFramebufferStatus(t) { return this._call("checkFramebufferStatus", t); }
    framebufferTexture2D(t, a, tt, tex, l) { this._call("framebufferTexture2D", t, a, tt, nameOf(tex), l); }
    framebufferTextureLayer(t, a, tex, l, layer) { this._call("framebufferTextureLayer", t, a, nameOf(tex), l, layer); }
    framebufferRenderbuffer(t, a, rt, rb) { this._call("framebufferRenderbuffer", t, a, rt, nameOf(rb)); }
    getFramebufferAttachmentParameter(t, a, p) { return this._call("getFramebufferAttachmentParameter", t, a, p); }
    blitFramebuffer(a, b, c, d, e, f, gg, h, mask, filter) { this._call("blitFramebuffer", a, b, c, d, e, f, gg, h, mask, filter); this._drew(); }
    readBuffer(src) { this._call("readBuffer", src); }
    invalidateFramebuffer(t, list) { gl.invalidateFramebuffer(this._id, t, Array.from(list)); }
    invalidateSubFramebuffer(t, list) { gl.invalidateFramebuffer(this._id, t, Array.from(list)); }
    createRenderbuffer() { return this._make(WebGLRenderbuffer, "createRenderbuffer"); }
    deleteRenderbuffer(r) { if (r && !r._deleted) { this._call("deleteRenderbuffer", r._name); r._deleted = true; } }
    isRenderbuffer(r) { return r instanceof WebGLRenderbuffer && !r._deleted && r._ctx === this; }
    bindRenderbuffer(t, r) { this._bound.renderbuffer = r; this._call("bindRenderbuffer", t, nameOf(r)); }
    renderbufferStorage(t, f, w, h) { this._call("renderbufferStorage", t, f, w, h); }
    renderbufferStorageMultisample(t, s, f, w, h) { this._call("renderbufferStorageMultisample", t, s, f, w, h); }
    getRenderbufferParameter(t, p) { return this._call("getRenderbufferParameter", t, p); }
    getInternalformatParameter(t, f, p) { return p === 0x80a9 ? new Int32Array([4]) : null; }
    readPixels(x, y, w, h, format, type, dst, dstOffset) {
      if (typeof dst === "number") return; // into a PIXEL_PACK_BUFFER: not offered
      const got = new Uint8Array(gl.readPixels(this._id, [x, y, w, h, format, type]));
      const out = new Uint8Array(dst.buffer, dst.byteOffset + (dstOffset || 0) * (dst.BYTES_PER_ELEMENT || 1));
      out.set(got.subarray(0, Math.min(got.length, out.length)));
    }

    // WebGL 2 objects.
    bindBufferBase(t, i, b) { this._bound["buffer" + t] = b; this._call("bindBufferBase", t, i, nameOf(b)); }
    bindBufferRange(t, i, b, o, s) { this._bound["buffer" + t] = b; this._call("bindBufferRange", t, i, nameOf(b), o, s); }
    copyBufferSubData(r, w, ro, wo, s) { this._call("copyBufferSubData", r, w, ro, wo, s); }
    getBufferSubData(t, srcByteOffset, dst, dstOffset, length) {
      const size = dst.BYTES_PER_ELEMENT || 1;
      const count = (length || dst.length - (dstOffset || 0)) * size;
      const got = new Uint8Array(gl.getBufferSubData(this._id, t, srcByteOffset, count));
      new Uint8Array(dst.buffer, dst.byteOffset + (dstOffset || 0) * size, count).set(got);
    }
    getIndexedParameter(t, i) { return this._call("getIndexedParameter", t, i); }
    getUniformBlockIndex(p, name) { return p ? gl.locate(this._id, 2, p._name, String(name)) : 0xffffffff; }
    uniformBlockBinding(p, i, b) { if (p) this._call("uniformBlockBinding", p._name, i, b); }
    getActiveUniformBlockName(p, i) { const a = p && gl.active(this._id, 2, p._name, i); return a ? a[2] : null; }
    getActiveUniformBlockParameter(p, i, pname) {
      if (!p) return null;
      if (pname === 0x8a43) {
        const count = this._call("getActiveUniformBlockParameter", p._name, i, 0x8a42);
        return new Uint32Array(count); // the indices themselves are not read back here
      }
      const v = this._call("getActiveUniformBlockParameter", p._name, i, pname);
      return pname === 0x8a44 || pname === 0x8a46 ? !!v : v;
    }
    getActiveUniforms(p, indices, pname) {
      const v = p ? gl.activeUniforms(this._id, p._name, Array.from(indices), pname) : [];
      return pname === 0x8a3e ? v.map((x) => !!x) : v;
    }
    getFragDataLocation(p, name) { return p ? gl.locate(this._id, 3, p._name, String(name)) : -1; }
    createQuery() { return this._make(WebGLQuery, "createQuery"); }
    deleteQuery(q) { if (q && !q._deleted) { this._call("deleteQuery", q._name); q._deleted = true; } }
    isQuery(q) { return q instanceof WebGLQuery && !q._deleted && q._ctx === this; }
    beginQuery(t, q) { this._queries[t] = q; this._call("beginQuery", t, nameOf(q)); }
    endQuery(t) { this._queries[t] = null; this._call("endQuery", t); }
    getQuery(t) { return this._queries[t] || null; }
    getQueryParameter(q, p) { const v = this._call("getQueryParameter", nameOf(q), p); return p === 0x8867 ? !!v : v; }
    createSampler() { return this._make(WebGLSampler, "createSampler"); }
    deleteSampler(s) { if (s && !s._deleted) { this._call("deleteSampler", s._name); s._deleted = true; } }
    isSampler(s) { return s instanceof WebGLSampler && !s._deleted && s._ctx === this; }
    bindSampler(unit, s) { this._samplers[unit] = s; this._call("bindSampler", unit, nameOf(s)); }
    samplerParameteri(s, p, v) { this._call("samplerParameteri", nameOf(s), p, v); }
    samplerParameterf(s, p, v) { this._call("samplerParameterf", nameOf(s), p, v); }
    getSamplerParameter(s, p) { return this._call("getSamplerParameter", nameOf(s), p); }
    fenceSync(c, f) { return this._make(WebGLSync, "fenceSync", c, f); }
    deleteSync(s) { if (s && !s._deleted) { this._call("deleteSync", s._name); s._deleted = true; } }
    isSync(s) { return s instanceof WebGLSync && !s._deleted; }
    clientWaitSync(s, f, t) { return this._call("clientWaitSync", nameOf(s), f, t); }
    waitSync(s, f, t) { this._call("waitSync", nameOf(s), f, t); }
    getSyncParameter(s, p) { return this._call("getSyncParameter", nameOf(s), p); }
    createTransformFeedback() { return this._make(WebGLTransformFeedback, "createTransformFeedback"); }
    deleteTransformFeedback(t) { if (t && !t._deleted) { this._call("deleteTransformFeedback", t._name); t._deleted = true; } }
    isTransformFeedback(t) { return t instanceof WebGLTransformFeedback && !t._deleted; }
    bindTransformFeedback(target, t) { this._bound.transformFeedback = t; this._call("bindTransformFeedback", target, nameOf(t)); }
    beginTransformFeedback(m) { this._call("beginTransformFeedback", m); }
    endTransformFeedback() { this._call("endTransformFeedback"); }
    pauseTransformFeedback() { this._call("pauseTransformFeedback"); }
    resumeTransformFeedback() { this._call("resumeTransformFeedback"); }
    transformFeedbackVaryings(p, list, mode) { if (p) gl.transformFeedbackVaryings(this._id, p._name, Array.from(list, String), mode); }
    getTransformFeedbackVarying() { return null; }
    makeXRCompatible() { return Promise.reject(new Error("WebXR is not offered by this window")); }
  }
  class WebGL2RenderingContext extends WebGLRenderingContext {}
  for (const [name, value] of Object.entries(C)) {
    for (const K of [WebGLRenderingContext, WebGL2RenderingContext]) {
      K[name] = value;
      Object.defineProperty(K.prototype, name, { value, enumerable: true });
    }
  }

  g.__rustx_webgl = {
    // A context for `canvas`, or null when the system has no OpenGL ES.
    create(canvas, version, attrs, given) {
      helpers = given;
      const a = { alpha: true, depth: true, stencil: false, antialias: true, premultipliedAlpha: true, preserveDrawingBuffer: false, powerPreference: "default", failIfMajorPerformanceCaveat: false, desynchronized: false, ...(attrs || {}) };
      const id = gl.create(version, canvas.width, canvas.height, a);
      if (id < 0) return null;
      const ctx = new (version === 2 ? WebGL2RenderingContext : WebGLRenderingContext)(canvas, id, version, a);
      live.add(ctx);
      return ctx;
    },
    resize(ctx) { gl.resize(ctx._id, ctx.canvas.width, ctx.canvas.height); ctx._drew(); },
    // What was drawn since the last frame becomes the canvases' pictures.
    present() {
      for (const ctx of live) {
        if (!ctx._dirty || ctx.canvas._id === undefined) continue;
        ctx._dirty = false;
        gl.present(ctx._id, ctx.canvas._id);
      }
    },
    classes: {
      WebGLRenderingContext, WebGL2RenderingContext, WebGLBuffer, WebGLTexture, WebGLProgram, WebGLShader, WebGLFramebuffer,
      WebGLRenderbuffer, WebGLVertexArrayObject, WebGLQuery, WebGLSampler, WebGLSync, WebGLTransformFeedback,
      WebGLUniformLocation, WebGLActiveInfo, WebGLShaderPrecisionFormat,
    },
  };
  for (const [name, K] of Object.entries(g.__rustx_webgl.classes)) g[name] = K;
})();
