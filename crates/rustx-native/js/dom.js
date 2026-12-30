// A DOM for what React owns, in a window rustx draws itself.
//
// The tree lives here, so a library can read what it wrote (parents,
// children, attributes, listeners); every change is also written to the
// window as the commands the rustx runtime uses (`el`, `tx`, `sa`, `ra`,
// `sp`, `ap`, `ib`, `rm`, plus `td` for a text node's data), applied by
// rustx-native to the Blitz document. Geometry and focus are asked of the
// window directly: same thread, no message.
//
// `__host` (Rust) gives: apply(json), rect(id), focus(id), blur(id), now(),
// log(level, text), callback(id, json), listen(type), tag(id), wake(ms).
"use strict";
(function () {
  const host = globalThis.__host;
  const g = globalThis;
  let nextId = 2 ** 40; // ids the runtime never hands out
  let ops = [];
  // Geometry interfaces (CSSWG Geometry Interfaces 1).
  class DOMRectReadOnly {
    constructor(x = 0, y = 0, width = 0, height = 0) { this._x = +x; this._y = +y; this._w = +width; this._h = +height; }
    static fromRect(r = {}) { return new this(r.x, r.y, r.width, r.height); }
    get x() { return this._x; } get y() { return this._y; }
    get width() { return this._w; } get height() { return this._h; }
    get left() { return Math.min(this._x, this._x + this._w); }
    get right() { return Math.max(this._x, this._x + this._w); }
    get top() { return Math.min(this._y, this._y + this._h); }
    get bottom() { return Math.max(this._y, this._y + this._h); }
    toJSON() { return { x: this.x, y: this.y, width: this.width, height: this.height, top: this.top, right: this.right, bottom: this.bottom, left: this.left }; }
  }
  class DOMRect extends DOMRectReadOnly {
    get x() { return this._x; } set x(v) { this._x = +v; }
    get y() { return this._y; } set y(v) { this._y = +v; }
    get width() { return this._w; } set width(v) { this._w = +v; }
    get height() { return this._h; } set height(v) { this._h = +v; }
  }
  class DOMPointReadOnly {
    constructor(x = 0, y = 0, z = 0, w = 1) { this.x = +x; this.y = +y; this.z = +z; this.w = +w; }
    static fromPoint(p = {}) { return new this(p.x, p.y, p.z, p.w); }
    toJSON() { return { x: this.x, y: this.y, z: this.z, w: this.w }; }
  }
  class DOMPoint extends DOMPointReadOnly {}
  // Containers handed to React (see `adopt`); declared first: `adopt` runs during start-up.
  const adoptedRoots = new Set();
  // The page's nodes by id. A node rustx made (its id given by Rust) is
  // held here for good: the runtime frees it with its own `rm`. A node the
  // page's scripts made is held weakly: while it is in a tree the page can
  // reach, it lives; once nothing reaches it (removed and forgotten, or made
  // and never inserted), the collector takes it and its Blitz node is freed
  // too. Without this every tooltip, popover and list row ever shown stayed
  // in Blitz's node table, which its passes walk each frame: the window got
  // slower the longer it was used.
  const byId = new Map();
  const weakById = new Map();
  const reaper = typeof FinalizationRegistry === "function" && typeof WeakRef === "function"
    ? new FinalizationRegistry((id) => {
      weakById.delete(id);
      emit(["rm", id]);
      host.wake(0);
    })
    : null;
  function nodeById(id) {
    const node = byId.get(id);
    if (node !== undefined) return node;
    const ref = weakById.get(id);
    return ref === undefined ? undefined : ref.deref();
  }
  const listenedTypes = new Set();

  function emit(op) {
    ops.push(op);
  }
  // Selects whose option on show may have changed (htmlClasses.Select).
  const selects = new Set();
  // The MutationObservers observing something (see `mutated`).
  const observing = new Set();
  function flush() {
    if (selects.size) {
      for (const s of selects) if (s.isConnected) s._mark();
      selects.clear();
    }
    if (ops.length) {
      const batch = ops;
      ops = [];
      host.apply(JSON.stringify(batch));
    }
  }

  // ---------------------------------------------------------------- events
  class Event {
    constructor(type, init) {
      init = init || {};
      this.type = String(type);
      this.bubbles = !!init.bubbles;
      this.cancelable = !!init.cancelable;
      this.composed = !!init.composed;
      this.defaultPrevented = false;
      this.target = null;
      this.currentTarget = null;
      this.eventPhase = 0;
      this.timeStamp = host.now();
      this.isTrusted = false;
      this._stop = false;
      this._stopNow = false;
    }
    preventDefault() {
      if (this.cancelable) this.defaultPrevented = true;
    }
    stopPropagation() {
      this._stop = true;
    }
    stopImmediatePropagation() {
      this._stop = this._stopNow = true;
    }
    composedPath() {
      const path = [];
      for (let n = this.target; n; n = n.parentNode) path.push(n);
      path.push(g);
      return path;
    }
  }
  Event.NONE = 0; Event.CAPTURING_PHASE = 1; Event.AT_TARGET = 2; Event.BUBBLING_PHASE = 3;
  class UIEvent extends Event {
    constructor(type, init) {
      super(type, init);
      this.view = g;
      this.detail = (init && init.detail) || 0;
    }
  }
  class MouseEvent extends UIEvent {
    constructor(type, init) {
      super(type, init);
      init = init || {};
      for (const k of ["clientX", "clientY", "screenX", "screenY", "pageX", "pageY", "offsetX", "offsetY", "button", "buttons"])
        this[k] = init[k] || 0;
      for (const k of ["shiftKey", "ctrlKey", "altKey", "metaKey"]) this[k] = !!init[k];
      this.relatedTarget = init.relatedTarget || null;
    }
    getModifierState(k) {
      return { Shift: this.shiftKey, Control: this.ctrlKey, Alt: this.altKey, Meta: this.metaKey }[k] || false;
    }
    get x() { return this.clientX; }
    get y() { return this.clientY; }
  }
  class PointerEvent extends MouseEvent {
    constructor(type, init) {
      super(type, init);
      init = init || {};
      this.pointerId = init.pointerId || 1;
      this.pointerType = init.pointerType || "mouse";
      this.isPrimary = init.isPrimary !== false;
      this.width = 1; this.height = 1; this.pressure = 0;
    }
  }
  class WheelEvent extends MouseEvent {
    constructor(type, init) {
      super(type, init);
      init = init || {};
      this.deltaX = init.deltaX || 0; this.deltaY = init.deltaY || 0; this.deltaZ = 0; this.deltaMode = 0;
    }
  }
  class KeyboardEvent extends UIEvent {
    constructor(type, init) {
      super(type, init);
      init = init || {};
      this.key = init.key || ""; this.code = init.code || ""; this.repeat = !!init.repeat;
      for (const k of ["shiftKey", "ctrlKey", "altKey", "metaKey"]) this[k] = !!init[k];
    }
    getModifierState(k) {
      return { Shift: this.shiftKey, Control: this.ctrlKey, Alt: this.altKey, Meta: this.metaKey }[k] || false;
    }
  }
  class FocusEvent extends UIEvent {
    constructor(type, init) {
      super(type, init);
      this.relatedTarget = (init && init.relatedTarget) || null;
    }
  }
  class InputEvent extends UIEvent {
    constructor(type, init) {
      super(type, init);
      this.data = (init && init.data) || null; this.inputType = (init && init.inputType) || "insertText";
    }
  }
  class CustomEvent extends Event {
    constructor(type, init) {
      super(type, init);
      this.detail = init && "detail" in init ? init.detail : null;
    }
  }
  class AnimationEvent extends Event {
    constructor(type, init = {}) {
      super(type, init);
      this.animationName = init.animationName || "";
      this.elapsedTime = init.elapsedTime || 0;
      this.pseudoElement = init.pseudoElement || "";
    }
  }
  class TransitionEvent extends Event {
    constructor(type, init = {}) {
      super(type, init);
      this.propertyName = init.propertyName || "";
      this.elapsedTime = init.elapsedTime || 0;
      this.pseudoElement = init.pseudoElement || "";
    }
  }

  class EventTarget {
    constructor() {
      this._listeners = null;
    }
    addEventListener(type, fn, options) {
      if (!fn) return;
      const capture = typeof options === "boolean" ? options : !!(options && options.capture);
      const once = !!(options && options.once);
      const signal = options && typeof options === "object" ? options.signal : null;
      if (signal && signal.aborted) return;
      const list = ((this._listeners ||= {})[type] ||= []);
      if (list.some((l) => l.fn === fn && l.capture === capture)) return;
      list.push({ fn, capture, once });
      if (signal) signal.addEventListener("abort", () => this.removeEventListener(type, fn, capture), { once: true });
      if (!listenedTypes.has(type)) {
        listenedTypes.add(type);
        host.listen(type);
      }
    }
    removeEventListener(type, fn, options) {
      const capture = typeof options === "boolean" ? options : !!(options && options.capture);
      const list = this._listeners && this._listeners[type];
      if (!list) return;
      const i = list.findIndex((l) => l.fn === fn && l.capture === capture);
      if (i >= 0) list.splice(i, 1);
    }
    _fire(event, phase) {
      const list = this._listeners && this._listeners[event.type];
      if (!list) return;
      event.currentTarget = this;
      event.eventPhase = phase;
      for (const l of list.slice()) {
        if (phase === 1 && !l.capture) continue;
        if (phase === 3 && l.capture) continue;
        if (l.once) this.removeEventListener(event.type, l.fn, l.capture);
        try {
          if (typeof l.fn === "function") l.fn.call(this, event);
          else if (l.fn && typeof l.fn.handleEvent === "function") l.fn.handleEvent(event);
        } catch (e) {
          reportError(e);
        }
        if (event._stopNow) break;
      }
    }
    dispatchEvent(event) {
      event.target = this;
      const path = [];
      for (let n = this.parentNode; n; n = n.parentNode) path.push(n);
      // A container rustx handed to React has no parent on this side: its
      // ancestors are rustx's nodes. The event still reaches the body, the
      // document and the window, as in a browser.
      const top = path.length ? path[path.length - 1] : this;
      if (top !== document && top !== g && adoptedRoots.has(top) && top !== document.body && top !== document.documentElement) {
        path.push(document.body, document.documentElement, document);
      }
      if (this !== g && path.length && path[path.length - 1] === document) path.push(g);
      for (let i = path.length - 1; i >= 0 && !event._stop; i--) path[i]._fire(event, 1);
      if (!event._stop) {
        this._fire(event, 2);
      }
      if (event.bubbles) for (let i = 0; i < path.length && !event._stop; i++) path[i]._fire(event, 3);
      // A script's event reaches the `.rsx` handlers on the way too (the
      // window's own events reach them from the host already).
      if (!event.isTrusted && typeof this._id === "number" && this.nodeType === 1 && !event._stop) {
        flush();
        host.fireRust(this._id, String(event.type), !!event.bubbles, JSON.stringify({
          key: event.key || "", x: event.clientX || 0, y: event.clientY || 0, button: event.button || 0,
          delta_x: event.deltaX || 0, delta_y: event.deltaY || 0,
          shift: !!event.shiftKey, control: !!event.ctrlKey, alt: !!event.altKey, meta: !!event.metaKey,
        }));
      }
      event.currentTarget = null;
      event.eventPhase = 0;
      return !event.defaultPrevented;
    }
  }

  let lastSize = [-1, -1], lastDark = null;
  class DOMException extends Error {
    constructor(message, name) { super(message || ""); this.name = name || "Error"; }
    get code() { return { IndexSizeError: 1, NotFoundError: 8, NotSupportedError: 9, InvalidStateError: 11, SyntaxError: 12, NotAllowedError: 0, AbortError: 20, DataCloneError: 25 }[this.name] || 0; }
  }
  // `Blob` and `File`: bytes in memory, read back as text or an ArrayBuffer.
  class Blob {
    constructor(parts, options) {
      const chunks = [];
      for (const p of parts || []) {
        if (p instanceof Blob) chunks.push(new Uint8Array(p._bytes));
        else if (p instanceof ArrayBuffer) chunks.push(new Uint8Array(p));
        else if (ArrayBuffer.isView(p)) chunks.push(new Uint8Array(p.buffer, p.byteOffset, p.byteLength));
        else chunks.push(new TextEncoder().encode(String(p)));
      }
      const all = new Uint8Array(chunks.reduce((n, c) => n + c.length, 0));
      let at = 0;
      for (const c of chunks) { all.set(c, at); at += c.length; }
      this._bytes = all.buffer;
      this.type = (options && options.type) || "";
    }
    get size() { return this._bytes.byteLength; }
    arrayBuffer() { return Promise.resolve(this._bytes.slice(0)); }
    text() { return Promise.resolve(new TextDecoder().decode(this._bytes)); }
    bytes() { return Promise.resolve(new Uint8Array(this._bytes.slice(0))); }
    slice(start, end, type) { return new Blob([this._bytes.slice(start || 0, end === undefined ? this.size : end)], { type: type || "" }); }
  }
  class File extends Blob {
    constructor(parts, name, options) { super(parts, options); this.name = String(name); this.lastModified = (options && options.lastModified) || Date.now(); }
  }
  // A file the person dropped on the window: its bytes are read from disk
  // when the page asks for them (host.readDropped, which serves no other
  // path).
  const MIME = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", svg: "image/svg+xml", txt: "text/plain", md: "text/markdown", html: "text/html", css: "text/css", js: "text/javascript", json: "application/json", pdf: "application/pdf", zip: "application/zip", mp3: "audio/mpeg", wav: "audio/wav", ogg: "audio/ogg", flac: "audio/flac", mp4: "video/mp4", webm: "video/webm", mkv: "video/x-matroska", csv: "text/csv" };
  class DroppedFile extends File {
    constructor(info) {
      super([], info.name, { type: MIME[(/\.([^.]+)$/.exec(info.name) || [])[1]?.toLowerCase()] || "", lastModified: info.modified });
      this._path = info.path; this._size = info.size; this._read = null;
    }
    get size() { return this._read ? this._read.byteLength : this._size; }
    get _bytes() {
      if (!this._read) {
        const b = this._path && host.readDropped(this._path);
        if (!b) throw new DOMException("the file could not be read", "NotReadableError");
        this._read = b;
      }
      return this._read;
    }
    set _bytes(v) {}
    arrayBuffer() { try { return Promise.resolve(this._bytes.slice(0)); } catch (e) { return Promise.reject(e); } }
    text() { try { return Promise.resolve(new TextDecoder().decode(this._bytes)); } catch (e) { return Promise.reject(e); } }
    bytes() { try { return Promise.resolve(new Uint8Array(this._bytes.slice(0))); } catch (e) { return Promise.reject(e); } }
  }
  class FileList {
    constructor(files) { files.forEach((f, i) => { this[i] = f; }); Object.defineProperty(this, "_files", { value: files }); }
    get length() { return this._files.length; }
    item(i) { return this._files[i] || null; }
    [Symbol.iterator]() { return this._files[Symbol.iterator](); }
  }
  // The HTML drag data store: read/write in dragstart, protected (types
  // only) in dragenter/dragover/dragleave, read-only in drop.
  class DataTransferItem {
    constructor(dt, kind, type, value) { this._dt = dt; this.kind = kind; this.type = type; this._value = value; }
    getAsString(cb) { if (this.kind === "string" && typeof cb === "function" && this._dt._mode !== "protected") queueMicrotask(() => cb(this._value)); }
    getAsFile() { return this.kind === "file" && this._dt._mode !== "protected" ? this._value : null; }
  }
  class DataTransferItemList {
    constructor(dt) { this._dt = dt; }
    get length() { return this._dt._items.length; }
    add(data, type) {
      if (this._dt._mode !== "readwrite") return null;
      if (data instanceof File) { const it = new DataTransferItem(this._dt, "file", data.type, data); this._dt._items.push(it); return it; }
      type = String(type).toLowerCase();
      if (this._dt._items.some((i) => i.kind === "string" && i.type === type)) throw new DOMException("an item of this type exists", "NotSupportedError");
      const it = new DataTransferItem(this._dt, "string", type, String(data));
      this._dt._items.push(it);
      return it;
    }
    remove(i) { if (this._dt._mode === "readwrite") this._dt._items.splice(i, 1); }
    clear() { if (this._dt._mode === "readwrite") this._dt._items.length = 0; }
    [Symbol.iterator]() { return this._dt._items[Symbol.iterator](); }
  }
  const EFFECTS = ["none", "copy", "copyLink", "copyMove", "link", "linkMove", "move", "all", "uninitialized"];
  const normalType = (t) => { t = String(t).toLowerCase(); return t === "text" ? "text/plain" : t === "url" ? "text/uri-list" : t; };
  class DataTransfer {
    constructor() {
      this._items = []; this._mode = "readwrite"; this._drop = "none"; this._allowed = "uninitialized";
      this.items = new DataTransferItemList(this);
    }
    get dropEffect() { return this._drop; }
    set dropEffect(v) { if (["none", "copy", "link", "move"].includes(v)) this._drop = v; }
    get effectAllowed() { return this._allowed; }
    set effectAllowed(v) { if (this._mode === "readwrite" && EFFECTS.includes(v)) this._allowed = v; }
    get types() {
      const t = this._items.filter((i) => i.kind === "string").map((i) => i.type);
      if (this._items.some((i) => i.kind === "file")) t.push("Files");
      return Object.freeze(t);
    }
    get files() { return new FileList(this._mode === "protected" ? [] : this._items.filter((i) => i.kind === "file").map((i) => i._value)); }
    getData(type) {
      if (this._mode === "protected") return "";
      type = normalType(type);
      const it = this._items.find((i) => i.kind === "string" && i.type === type);
      return it ? it._value : "";
    }
    setData(type, value) {
      if (this._mode !== "readwrite") return;
      type = normalType(type);
      const it = this._items.find((i) => i.kind === "string" && i.type === type);
      if (it) it._value = String(value); else this._items.push(new DataTransferItem(this, "string", type, String(value)));
    }
    clearData(type) {
      if (this._mode !== "readwrite") return;
      this._items = type === undefined ? this._items.filter((i) => i.kind === "file") : this._items.filter((i) => !(i.kind === "string" && i.type === normalType(type)));
    }
    // The picture under the pointer while dragging is the system's: an
    // in-window drag shows the pointer only.
    setDragImage() {}
  }
  class DragEvent extends MouseEvent {
    constructor(type, init) { super(type, init); this.dataTransfer = (init && init.dataTransfer) || null; }
  }
  // A DataTransfer from the record of a drag from another application.
  function dataTransferOf(d, kind) {
    const dt = new DataTransfer();
    for (const t of d.types) if (t !== "Files") dt._items.push(new DataTransferItem(dt, "string", t, d.strings[t] ?? ""));
    for (const f of d.files) dt._items.push(new DataTransferItem(dt, "file", "", new DroppedFile(f)));
    dt._allowed = d.effectAllowed; dt._drop = d.dropEffect;
    dt._mode = kind === "drop" ? "readonly" : "protected";
    return dt;
  }
  // `matchMedia`: width, height, orientation, resolution and
  // `prefers-color-scheme` / `prefers-reduced-motion` against the window,
  // re-evaluated when it is resized (`change` listeners hear it).
  const mediaLists = new Set();
  function mediaMatches(query) {
    const w = g.innerWidth || 0, h = g.innerHeight || 0;
    const one = (part) => {
      part = part.trim().toLowerCase();
      let negate = false;
      if (part.startsWith("not ")) { negate = true; part = part.slice(4); }
      part = part.replace(/^only\s+/, "");
      const tests = part.split(/\s+and\s+/).map((t) => t.trim()).filter(Boolean);
      const ok = tests.every((t) => {
        if (t === "all" || t === "screen") return true;
        if (t === "print" || t === "speech") return false;
        const m = /^\(\s*([a-z-]+)\s*(?::\s*([^)]+))?\)$/.exec(t);
        if (!m) return false;
        const [, feature, raw] = m;
        const value = (raw || "").trim();
        const px = () => { const n = parseFloat(value); return /em$/.test(value) ? n * 16 : n; };
        switch (feature) {
          case "min-width": return w >= px();
          case "max-width": return w <= px();
          case "min-height": return h >= px();
          case "max-height": return h <= px();
          case "width": return w === px();
          case "orientation": return value === (w >= h ? "landscape" : "portrait");
          case "prefers-color-scheme": return value === (host.prefersDark() ? "dark" : "light");
          case "prefers-reduced-motion": return value === "no-preference";
          case "prefers-contrast": return value === "no-preference";
          case "hover": case "any-hover": return value === "hover";
          case "pointer": case "any-pointer": return value === "fine";
          case "min-resolution": return (g.devicePixelRatio || 1) >= parseFloat(value);
          case "max-resolution": return (g.devicePixelRatio || 1) <= parseFloat(value);
          case "display-mode": return value === "standalone";
          case "color": return true;
          default: return false;
        }
      });
      return negate ? !ok : ok;
    };
    return query.split(",").some(one);
  }
  function mediaQueryList(query) {
    const list = {
      media: query,
      matches: mediaMatches(query),
      onchange: null,
      _listeners: [],
      addListener(fn) { if (fn) this._listeners.push(fn); mediaLists.add(this); },
      removeListener(fn) { this._listeners = this._listeners.filter((f) => f !== fn); },
      addEventListener(type, fn) { if (type === "change") this.addListener(fn); },
      removeEventListener(type, fn) { if (type === "change") this.removeListener(fn); },
      dispatchEvent() { return true; },
    };
    return list;
  }
  function recheckMedia() {
    for (const list of mediaLists) {
      const now = mediaMatches(list.media);
      if (now === list.matches) continue;
      list.matches = now;
      const ev = { type: "change", matches: now, media: list.media };
      for (const fn of list._listeners.slice()) { try { fn.call(list, ev); } catch (e) { reportError(e); } }
      if (typeof list.onchange === "function") { try { list.onchange(ev); } catch (e) { reportError(e); } }
    }
  }

  // `localStorage` (kept in the application's data folder by the host) and
  // `sessionStorage` (for the life of the window).
  function storage(persistent) {
    let data = null;
    const load = () => {
      if (data) return data;
      data = new Map();
      if (persistent) { try { for (const [k, v] of Object.entries(JSON.parse(host.storageLoad()))) data.set(k, String(v)); } catch (e) {} }
      return data;
    };
    const save = () => { if (persistent) host.storageSave(JSON.stringify(Object.fromEntries(load()))); };
    const api = {
      getItem(k) { const v = load().get(String(k)); return v === undefined ? null : v; },
      setItem(k, v) { load().set(String(k), String(v)); save(); },
      removeItem(k) { if (load().delete(String(k))) save(); },
      clear() { load().clear(); save(); },
      key(i) { return [...load().keys()][i] ?? null; },
      get length() { return load().size; },
    };
    // `localStorage.theme = "dark"` and `localStorage.theme` work as in a browser.
    return new Proxy(api, {
      get(t, k) { return k in t || typeof k === "symbol" ? t[k] : t.getItem(k); },
      set(t, k, v) { if (k in t) t[k] = v; else t.setItem(k, v); return true; },
      deleteProperty(t, k) { t.removeItem(k); return true; },
      has(t, k) { return k in t || load().has(String(k)); },
      ownKeys() { return [...load().keys()]; },
      getOwnPropertyDescriptor(t, k) { return load().has(String(k)) ? { value: load().get(String(k)), enumerable: true, configurable: true, writable: true } : undefined; },
    });
  }

  // `structuredClone`: plain data, Date, RegExp, Map, Set, ArrayBuffer and
  // typed arrays, cycles kept; a function or a DOM node throws, as in a browser.
  function cloneValue(v, seen) {
    if (v === null || typeof v !== "object") {
      if (typeof v === "function" || typeof v === "symbol") throw new DOMException("could not be cloned", "DataCloneError");
      return v;
    }
    if (seen.has(v)) return seen.get(v);
    if (v instanceof Node) throw new DOMException("could not be cloned", "DataCloneError");
    let out;
    if (v instanceof Date) out = new Date(v.getTime());
    else if (v instanceof RegExp) out = new RegExp(v.source, v.flags);
    else if (v instanceof ArrayBuffer) out = v.slice(0);
    else if (ArrayBuffer.isView(v)) out = new v.constructor(v);
    else if (v instanceof Map) { out = new Map(); seen.set(v, out); for (const [k, x] of v) out.set(cloneValue(k, seen), cloneValue(x, seen)); return out; }
    else if (v instanceof Set) { out = new Set(); seen.set(v, out); for (const x of v) out.add(cloneValue(x, seen)); return out; }
    else if (Array.isArray(v)) { out = []; seen.set(v, out); v.forEach((x, i) => { out[i] = cloneValue(x, seen); }); return out; }
    else { out = {}; seen.set(v, out); for (const k of Object.keys(v)) out[k] = cloneValue(v[k], seen); return out; }
    seen.set(v, out);
    return out;
  }

  // A `<script>` put in the document runs, as in a browser: its `src` read
  // from the application's files, or its text.
  function runScript(el) {
    el._ran = true;
    const src = el.getAttribute("src");
    const code = src ? host.load(src) : el.textContent;
    if (code === null || code === undefined) {
      el.dispatchEvent(new Event("error"));
      return;
    }
    try {
      host.run(code);
      el.dispatchEvent(new Event("load"));
    } catch (e) {
      reportError(e);
      el.dispatchEvent(new Event("error"));
    }
  }

  // `el.onclick = fn` and `"oninput" in document`: React tests the second
  // to know the input event exists, and takes an IE8 path when it does not.
  const HANDLER_EVENTS = ["abort", "animationend", "animationiteration", "animationstart", "auxclick", "beforeinput", "blur", "cancel", "change", "click", "close", "compositionend", "compositionstart", "compositionupdate", "contextmenu", "copy", "cut", "dblclick", "drag", "dragend", "dragenter", "dragleave", "dragover", "dragstart", "drop", "error", "focus", "focusin", "focusout", "gotpointercapture", "input", "invalid", "keydown", "keypress", "keyup", "load", "lostpointercapture", "mousedown", "mouseenter", "mouseleave", "mousemove", "mouseout", "mouseover", "mouseup", "paste", "pointercancel", "pointerdown", "pointerenter", "pointerleave", "pointermove", "pointerout", "pointerover", "pointerup", "reset", "resize", "scroll", "scrollend", "select", "selectionchange", "submit", "toggle", "touchcancel", "touchend", "touchmove", "touchstart", "transitionend", "wheel"];
  function defineHandlers(proto) {
    for (const type of HANDLER_EVENTS) {
      Object.defineProperty(proto, "on" + type, {
        configurable: true,
        enumerable: true,
        get() { return (this._handlers && this._handlers[type]) || null; },
        set(fn) {
          this._handlers = this._handlers || {};
          if (this._handlers[type]) this.removeEventListener(type, this._handlers[type]._wrapped);
          this._handlers[type] = typeof fn === "function" ? fn : null;
          if (this._handlers[type]) {
            const wrapped = (e) => fn.call(this, e);
            fn._wrapped = wrapped;
            this.addEventListener(type, wrapped);
          }
        },
      });
    }
  }
  defineHandlers(EventTarget.prototype);

  // Function declarations are hoisted: `consoleValue` is defined further down.
  function reportError(e) {
    host.log("error", consoleValue(e));
  }

  // ----------------------------------------------------------------- nodes
  class Node extends EventTarget {
    constructor(type, name, id) {
      super();
      this.nodeType = type;
      this.nodeName = name;
      this.parentNode = null;
      this.childNodes = [];
      this._id = id === undefined ? nextId++ : id;
      if (id === undefined && reaper) {
        weakById.set(this._id, new WeakRef(this));
        reaper.register(this, this._id);
      } else {
        byId.set(this._id, this);
      }
    }
    get ownerDocument() { return this === document ? null : document; }
    get parentElement() { return this.parentNode && this.parentNode.nodeType === 1 ? this.parentNode : null; }
    get firstChild() { return this.childNodes[0] || null; }
    get lastChild() { return this.childNodes[this.childNodes.length - 1] || null; }
    get nextSibling() {
      const p = this.parentNode;
      return p ? p.childNodes[p.childNodes.indexOf(this) + 1] || null : null;
    }
    get previousSibling() {
      const p = this.parentNode;
      return p ? p.childNodes[p.childNodes.indexOf(this) - 1] || null : null;
    }
    get isConnected() {
      let n = this;
      while (n.parentNode) n = n.parentNode;
      // A node the runtime made (React's container) is in the window.
      return n === document || !!n._adopted;
    }
    hasChildNodes() { return this.childNodes.length > 0; }
    contains(other) {
      for (let n = other; n; n = n.parentNode) if (n === this) return true;
      return false;
    }
    getRootNode() {
      let n = this;
      while (n.parentNode) n = n.parentNode;
      return n;
    }
    _detach(child) {
      const i = this.childNodes.indexOf(child);
      if (i >= 0) this.childNodes.splice(i, 1);
      child.parentNode = null;
    }
    appendChild(child) {
      return this.insertBefore(child, null);
    }
    insertBefore(child, before) {
      if (child.nodeType === 11) {
        for (const c of child.childNodes.slice()) this.insertBefore(c, before);
        return child;
      }
      if (child.parentNode) {
        const from = child.parentNode;
        if (observing.size) mutated("childList", from, { removed: [child], prev: child.previousSibling, next: child.nextSibling });
        from._detach(child);
      }
      if (observing.size) mutated("childList", this, { added: [child], prev: before && before.parentNode === this ? before.previousSibling : this.lastChild, next: before && before.parentNode === this ? before : null });
      if (before && before.parentNode === this) {
        this.childNodes.splice(this.childNodes.indexOf(before), 0, child);
        emit(["ib", this._id, child._id, before._id]);
      } else {
        this.childNodes.push(child);
        emit(["ap", this._id, child._id]);
      }
      child.parentNode = this;
      if (child.localName === "script" && !child._ran && child.isConnected) runScript(child);
      // A select or its options: the option on show is marked again.
      if (child.localName === "select") selects.add(child);
      else if (child.localName === "option" || child.localName === "optgroup" || this.localName === "option") {
        for (let p = this; p; p = p.parentNode) if (p.localName === "select") { selects.add(p); break; }
      }
      return child;
    }
    removeChild(child) {
      if (child.parentNode !== this) throw new Error("NotFoundError: not a child");
      if (observing.size) mutated("childList", this, { removed: [child], prev: child.previousSibling, next: child.nextSibling });
      this._detach(child);
      emit(["dt", child._id]); // detached, kept: it may be inserted again
      return child;
    }
    replaceChild(next, old) {
      this.insertBefore(next, old);
      return this.removeChild(old);
    }
    remove() {
      if (this.parentNode) this.parentNode.removeChild(this);
    }
    get textContent() {
      if (this.nodeType === 3 || this.nodeType === 8) return this.data;
      // The page's own html, head and body hold rustx's nodes and every
      // React island: their text is the document's, read from the host.
      if (this._page || this._rust) { flush(); return host.text(this._id); }
      return this.childNodes.map((c) => (c.nodeType === 8 ? "" : c.textContent)).join("");
    }
    set textContent(value) {
      if (this.nodeType === 3 || this.nodeType === 8) {
        this.data = value;
        return;
      }
      for (const c of this.childNodes.slice()) this.removeChild(c);
      const text = value == null ? "" : String(value);
      if (text) this.appendChild(document.createTextNode(text));
    }
    cloneNode(deep) {
      let copy;
      if (this.nodeType === 3) copy = document.createTextNode(this.data);
      else if (this.nodeType === 8) copy = document.createComment(this.data);
      else if (this.nodeType === 11) copy = document.createDocumentFragment();
      else {
        copy = document.createElementNS(this.namespaceURI, this.localName);
        for (const [k, v] of this._attrs) copy.setAttribute(k, v);
      }
      if (deep) for (const c of this.childNodes) copy.appendChild(c.cloneNode(true));
      return copy;
    }
    compareDocumentPosition(other) {
      if (other === this) return 0;
      const chain = (n) => { const up = []; for (; n; n = n.parentNode) up.unshift(n); return up; };
      const a = chain(this), b = chain(other);
      // Two trees: disconnected, in an order that stays the same.
      if (a[0] !== b[0]) return 1 | 32 | (this._id < other._id ? 4 : 2);
      let i = 0;
      while (i < a.length && i < b.length && a[i] === b[i]) i++;
      if (i === a.length) return 20; // contained by, following
      if (i === b.length) return 10; // contains, preceding
      const siblings = a[i - 1].childNodes;
      return siblings.indexOf(b[i]) > siblings.indexOf(a[i]) ? 4 : 2;
    }
  }
  Node.ELEMENT_NODE = 1; Node.TEXT_NODE = 3; Node.COMMENT_NODE = 8; Node.DOCUMENT_NODE = 9; Node.DOCUMENT_FRAGMENT_NODE = 11;
  Node.DOCUMENT_POSITION_CONTAINED_BY = 16; Node.DOCUMENT_POSITION_CONTAINS = 8; Node.DOCUMENT_POSITION_FOLLOWING = 4; Node.DOCUMENT_POSITION_PRECEDING = 2;

  class CharacterData extends Node {
    constructor(type, name, data) {
      super(type, name);
      this._data = String(data);
    }
    get data() { return this._data; }
    set data(v) {
      const old = this._data;
      this._data = String(v);
      if (observing.size) mutated("characterData", this, { old });
      if (this.nodeType === 3) emit(["td", this._id, this._data]);
    }
    get nodeValue() { return this._data; }
    set nodeValue(v) { this.data = v; }
    get length() { return this._data.length; }
    substringData(at, count) { return this._data.substr(at, count); }
    appendData(text) { this.data = this._data + text; }
    insertData(at, text) { this.replaceData(at, 0, text); }
    deleteData(at, count) { this.replaceData(at, count, ""); }
    replaceData(at, count, text) { this.data = this._data.slice(0, at) + String(text) + this._data.slice(at + count); }
  }
  class Text extends CharacterData {
    constructor(data) {
      super(3, "#text", data);
      emit(["tx", this._id, this._data]);
    }
    get wholeText() { return this._data; }
    splitText(at) {
      const rest = document.createTextNode(this._data.slice(at));
      this.data = this._data.slice(0, at);
      if (this.parentNode) this.parentNode.insertBefore(rest, this.nextSibling);
      return rest;
    }
  }
  class Comment extends CharacterData {
    constructor(data) {
      // Not drawn: an empty text node stands in for it in the window.
      super(8, "#comment", data);
      emit(["tx", this._id, ""]);
    }
  }
  class DocumentFragment extends Node {
    constructor() {
      super(11, "#document-fragment");
    }
    get children() { return this.childNodes.filter((c) => c.nodeType === 1); }
    querySelector(s) { return query(this, s, true)[0] || null; }
    querySelectorAll(s) { return query(this, s, false); }
  }
  // There is no shadow DOM here: the class exists so that `x instanceof ShadowRoot`
  // (floating-ui, Radix, focus-trap) answers false instead of throwing.
  class ShadowRoot extends DocumentFragment {}

  // A style attribute, read and written property by property.
  function cssName(p) {
    return p.startsWith("--") ? p : p.replace(/[A-Z]/g, (m) => "-" + m.toLowerCase()).replace(/^ms-/, "-ms-");
  }
  // Set while an animation writes its values: they are not the page's own.
  let animWriting = false;
  function makeStyle(el) {
    const map = new Map();
    // The page's own values, without what animations wrote over them.
    const own = new Map();
    const mine = (k, v) => { if (!animWriting) { if (v === undefined) own.delete(k); else own.set(k, v); } };
    const write = () => {
      const text = Array.from(map, ([k, v]) => k + ":" + v).join(";");
      if (text) el._setAttr("style", text, true);
      else el._removeAttr("style", true);
    };
    const target = {
      setProperty(name, value, priority) {
        if (value === null || value === undefined || value === "") { map.delete(name); mine(name); }
        else { map.set(name, String(value) + (priority ? " !important" : "")); mine(name, map.get(name)); }
        write();
      },
      removeProperty(name) {
        const old = map.get(name) || "";
        map.delete(name);
        mine(name);
        write();
        return old;
      },
      _own(name) { return own.get(name) || ""; },
      getPropertyValue(name) { return map.get(name) || ""; },
      get cssText() { return Array.from(map, ([k, v]) => k + ": " + v + ";").join(" "); },
      set cssText(text) {
        map.clear();
        for (const part of String(text).split(";")) {
          const i = part.indexOf(":");
          if (i > 0) map.set(part.slice(0, i).trim(), part.slice(i + 1).trim());
        }
        if (!animWriting) { own.clear(); for (const [k, v] of map) own.set(k, v); }
        write();
      },
      get length() { return map.size; },
      item(i) { return Array.from(map.keys())[i] || ""; },
      _parse(text) {
        map.clear();
        for (const part of String(text || "").split(";")) {
          const i = part.indexOf(":");
          if (i > 0) map.set(part.slice(0, i).trim(), part.slice(i + 1).trim());
        }
        if (!animWriting) { own.clear(); for (const [k, v] of map) own.set(k, v); }
      },
    };
    return new Proxy(target, {
      get(t, p) {
        if (p in t) return t[p];
        if (typeof p !== "string") return undefined;
        return map.get(cssName(p)) || "";
      },
      set(t, p, v) {
        if (p in t) {
          t[p] = v;
          return true;
        }
        t.setProperty(cssName(p), v);
        return true;
      },
    });
  }

  class DOMTokenList {
    constructor(el) { this._el = el; }
    _list() { return (this._el.getAttribute("class") || "").split(/\s+/).filter(Boolean); }
    _set(list) { this._el.setAttribute("class", list.join(" ")); }
    add(...names) { const l = this._list(); for (const n of names) if (!l.includes(n)) l.push(n); this._set(l); }
    remove(...names) { this._set(this._list().filter((n) => !names.includes(n))); }
    contains(n) { return this._list().includes(n); }
    toggle(n, force) {
      const has = this.contains(n);
      const want = force === undefined ? !has : !!force;
      if (want && !has) this.add(n);
      if (!want && has) this.remove(n);
      return want;
    }
    replace(a, b) { const l = this._list(); const i = l.indexOf(a); if (i < 0) return false; l[i] = b; this._set(l); return true; }
    item(i) { return this._list()[i] || null; }
    get length() { return this._list().length; }
    get value() { return this._el.getAttribute("class") || ""; }
    toString() { return this.value; }
    [Symbol.iterator]() { return this._list()[Symbol.iterator](); }
  }

  const SVG_NS = "http://www.w3.org/2000/svg";
  const HTML_NS = "http://www.w3.org/1999/xhtml";
  // Properties that are state, not attributes: written with `sp`.
  const LIVE = new Set(["value", "checked", "selected", "indeterminate"]);

  // A click on a file field that the page did not prevent opens the system's
  // file dialog (host.pickFiles, which waits for the answer); the choice
  // lands in `files` with `input` then `change`, as in a browser.
  // A click on a submit button submits its form: `submit` on the form, with
  // its `submitter`, which reaches React's and the `.rsx`'s handlers (B-069).
  function submitFor(node) {
    const button = node.closest && node.closest("button, input[type=submit]");
    if (!button || button.hasAttribute("disabled")) return;
    if (button.localName === "button" && (button.getAttribute("type") || "submit").toLowerCase() !== "submit") return;
    const owner = button.getAttribute("form");
    const form = owner ? document.getElementById(owner) : button.closest("form");
    if (!form) return;
    const event = new Event("submit", { bubbles: true, cancelable: true });
    event.submitter = button;
    form.dispatchEvent(event);
  }

  function pickFilesFor(el) {
    if (el.localName !== "input" || el.type !== "file" || el.disabled) return;
    let chosen;
    try { chosen = JSON.parse(host.pickFiles(el.multiple, el.accept)); } catch (_) { return; }
    if (!chosen.length) { el.dispatchEvent(new Event("cancel", { bubbles: false })); return; }
    el._files = new FileList(chosen.map((f) => new DroppedFile(f)));
    el.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  }
  class Element extends Node {
    constructor(name, ns, id) {
      const local = ns === SVG_NS ? name : String(name).toLowerCase();
      super(1, ns === SVG_NS ? local : local.toUpperCase(), id);
      this.localName = local;
      this.tagName = this.nodeName;
      this.namespaceURI = ns || HTML_NS;
      this._attrs = new Map();
      this._style = null;
      this._live = {};
      if (id === undefined) emit(["el", this._id, local]);
    }
    get children() { return this.childNodes.filter((c) => c.nodeType === 1); }
    get childElementCount() { return this.children.length; }
    get firstElementChild() { return this.children[0] || null; }
    get lastElementChild() { const c = this.children; return c[c.length - 1] || null; }
    get nextElementSibling() {
      for (let n = this.nextSibling; n; n = n.nextSibling) if (n.nodeType === 1) return n;
      return null;
    }
    get previousElementSibling() {
      for (let n = this.previousSibling; n; n = n.previousSibling) if (n.nodeType === 1) return n;
      return null;
    }
    _setAttr(name, value, fromStyle) {
      value = String(value);
      if (observing.size) mutated("attributes", this, { name, old: this._attrs.has(name) ? this._attrs.get(name) : null });
      this._attrs.set(name, value);
      if (name === "style" && !fromStyle && this._style) this._style._parse(value);
      emit(["sa", this._id, name, value]);
    }
    _removeAttr(name, fromStyle) {
      if (!this._attrs.has(name)) return;
      if (observing.size) mutated("attributes", this, { name, old: this._attrs.get(name) });
      this._attrs.delete(name);
      if (name === "style" && !fromStyle && this._style) this._style._parse("");
      emit(["ra", this._id, name]);
    }
    setAttribute(name, value) { this._setAttr(this.namespaceURI === SVG_NS ? String(name) : String(name).toLowerCase(), value); }
    setAttributeNS(_ns, name, value) { this._setAttr(String(name), value); }
    getAttribute(name) {
      const v = this._attrs.get(String(name).toLowerCase());
      if (v !== undefined) return v;
      if (this._attrs.has(name)) return this._attrs.get(name);
      return this._rust ? (flush(), host.attr(this._id, String(name)) ?? null) : null;
    }
    getAttributeNS(_ns, name) { return this.getAttribute(name); }
    hasAttribute(name) { return this.getAttribute(name) !== null; }
    removeAttribute(name) { this._removeAttr(String(name).toLowerCase()); this._removeAttr(String(name)); }
    removeAttributeNS(_ns, name) { this.removeAttribute(name); }
    toggleAttribute(name, force) {
      const want = force === undefined ? !this.hasAttribute(name) : !!force;
      if (want) this.setAttribute(name, ""); else this.removeAttribute(name);
      return want;
    }
    getAttributeNames() { return Array.from(this._attrs.keys()); }
    get attributes() {
      const list = Array.from(this._attrs, ([name, value]) => ({ name, value, localName: name }));
      list.getNamedItem = (n) => list.find((a) => a.name === n) || null;
      return list;
    }
    get id() { return this.getAttribute("id") || ""; }
    set id(v) { this.setAttribute("id", v); }
    get className() { return this.getAttribute("class") || ""; }
    set className(v) { this.setAttribute("class", v); }
    get classList() { return (this._classList ||= new DOMTokenList(this)); }
    get style() {
      if (!this._style) {
        this._style = makeStyle(this);
        this._style._parse(this.getAttribute("style"));
      } else if (this._rust && !this._attrs.has("style")) {
        // The `.rsx` rewrites it on every render: read as it is now.
        this._style._parse(this.getAttribute("style"));
      }
      return this._style;
    }
    get dataset() {
      const el = this;
      return new Proxy({}, {
        get: (_, p) => (typeof p === "string" ? el.getAttribute("data-" + cssName(p)) ?? undefined : undefined),
        set: (_, p, v) => { el.setAttribute("data-" + cssName(p), v); return true; },
        deleteProperty: (_, p) => { el.removeAttribute("data-" + cssName(p)); return true; },
      });
    }
    get innerHTML() { return this.childNodes.map(serialize).join(""); }
    set innerHTML(html) {
      for (const c of this.childNodes.slice()) this.removeChild(c);
      parseHTML(String(html), this);
    }
    get outerHTML() { return serialize(this); }
    get innerText() { return this.textContent; }
    set innerText(v) { this.textContent = v; }
    // Live state of form controls.
    _getLive(name, fallback) { return name in this._live ? this._live[name] : fallback; }
    _setLive(name, value) {
      this._live[name] = value;
      // A script's write is never an answer to an older keystroke (that
      // check is for the runtime's renders): it always lands.
      emit(["sp", this._id, name, value, Number.MAX_SAFE_INTEGER]);
    }
    get value() {
      if (this._rust && !("value" in this._live)) { flush(); return host.fieldValue(this._id) ?? (this.getAttribute("value") || ""); }
      return this._getLive("value", this.getAttribute("value") || "");
    }
    set value(v) { this._setLive("value", v == null ? "" : String(v)); }
    get checked() { return this._getLive("checked", this.hasAttribute("checked")); }
    set checked(v) { this._setLive("checked", !!v); }
    get selected() { return this._getLive("selected", this.hasAttribute("selected")); }
    set selected(v) { this._setLive("selected", !!v); }
    get disabled() { return this.hasAttribute("disabled"); }
    set disabled(v) { this.toggleAttribute("disabled", !!v); }
    get type() { return this.getAttribute("type") || (this.localName === "button" ? "submit" : "text"); }
    set type(v) { this.setAttribute("type", v); }
    get name() { return this.getAttribute("name") || ""; }
    set name(v) { this.setAttribute("name", v); }
    get href() { return this.getAttribute("href") || ""; }
    set href(v) { this.setAttribute("href", v); }
    get src() { return this.getAttribute("src") || ""; }
    set src(v) { this.setAttribute("src", v); }
    get tabIndex() { const t = this.getAttribute("tabindex"); return t === null ? (/^(a|button|input|select|textarea)$/.test(this.localName) ? 0 : -1) : Number(t); }
    set tabIndex(v) { this.setAttribute("tabindex", v); }
    get isContentEditable() { return !!editingHost(this); }
    get contentEditable() { const v = this.getAttribute("contenteditable"); return v === null ? "inherit" : v === "" ? "true" : v; }
    set contentEditable(v) { if (v === "inherit") this.removeAttribute("contenteditable"); else this.setAttribute("contenteditable", v); }
    get hidden() { return this.hasAttribute("hidden"); }
    set hidden(v) { this.toggleAttribute("hidden", !!v); }
    get title() { return this.getAttribute("title") || ""; }
    set title(v) { this.setAttribute("title", v); }
    get placeholder() { return this.getAttribute("placeholder") || ""; }
    set placeholder(v) { this.setAttribute("placeholder", v); }
    // A range or number field's bounds, as a browser reflects them.
    get min() { return this.getAttribute("min") || ""; }
    set min(v) { this.setAttribute("min", v); }
    get max() { return this.getAttribute("max") || ""; }
    set max(v) { this.setAttribute("max", v); }
    get step() { return this.getAttribute("step") || ""; }
    set step(v) { this.setAttribute("step", v); }
    get valueAsNumber() { const v = this.value; return v === "" ? NaN : Number(v); }
    set valueAsNumber(n) { this.value = String(n); }
    get required() { return this.hasAttribute("required"); }
    set required(v) { this.toggleAttribute("required", !!v); }
    get readOnly() { return this.hasAttribute("readonly"); }
    set readOnly(v) { this.toggleAttribute("readonly", !!v); }
    get maxLength() { const m = this.getAttribute("maxlength"); return m === null ? -1 : Number(m); }
    set maxLength(v) { this.setAttribute("maxlength", String(v)); }
    get htmlFor() { return this.getAttribute("for") || ""; }
    set htmlFor(v) { this.setAttribute("for", v); }
    get selectionStart() { return this.value.length; }
    get selectionEnd() { return this.value.length; }
    setSelectionRange() {}
    select() {}
    // Geometry, from the window's layout.
    getBoundingClientRect() {
      flush();
      const [x, y, width, height] = JSON.parse(host.rect(this._id));
      return new DOMRect(x, y, width, height);
    }
    getClientRects() { const r = this.getBoundingClientRect(); return r.width || r.height ? [r] : []; }
    // CSSOM View: against the offsetParent, untransformed (Blitz's offset_rect).
    _offset() { flush(); return host.offset(this._id); }
    get offsetWidth() { return this._offset()[2]; }
    get offsetHeight() { return this._offset()[3]; }
    get offsetLeft() { return this._offset()[0]; }
    get offsetTop() { return this._offset()[1]; }
    get offsetParent() { const id = this._offset()[4]; return id < 0 ? null : adopt(id); }
    // Scrolling, from Blitz: [left, top, scrollWidth, scrollHeight, clientWidth, clientHeight].
    _metrics() { flush(); return JSON.parse(host.metrics(this._id)); }
    get clientWidth() { return this._metrics()[4]; }
    get clientHeight() { return this._metrics()[5]; }
    get scrollWidth() { return this._metrics()[2]; }
    get scrollHeight() { return this._metrics()[3]; }
    get clientTop() { return 0; }
    get clientLeft() { return 0; }
    get scrollLeft() { return this._metrics()[0]; }
    set scrollLeft(v) { flush(); host.scroll(this._id, +v || 0, this.scrollTop, false, false); }
    get scrollTop() { return this._metrics()[1]; }
    set scrollTop(v) { flush(); host.scroll(this._id, this.scrollLeft, +v || 0, false, false); }
    scrollIntoView(arg) {
      flush();
      const o = typeof arg === "object" && arg ? arg : { block: arg === false ? "end" : "start" };
      host.scrollIntoView(this._id, o.block || "start", o.inline || "nearest", o.behavior === "smooth");
    }
    scrollTo(a, b) { scrollCall(this._id, a, b, false); }
    scroll(a, b) { scrollCall(this._id, a, b, false); }
    scrollBy(a, b) { scrollCall(this._id, a, b, true); }
    focus() {
      flush();
      host.focus(this._id);
      setActive(this);
    }
    blur() {
      flush();
      host.blur(this._id);
      if (document._active === this) setActive(null);
    }
    click() {
      if (this.disabled) return;
      if (this.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }))) pickFilesFor(this);
    }
    // <input type=file>: what the person chose in the system's dialog.
    get files() { return this.localName === "input" && this.type === "file" ? (this._files ||= new FileList([])) : null; }
    set files(list) { if (list instanceof FileList) this._files = list; }
    get accept() { return this.getAttribute("accept") || ""; }
    set accept(v) { this.setAttribute("accept", v); }
    get multiple() { return this.hasAttribute("multiple"); }
    set multiple(v) { this.toggleAttribute("multiple", !!v); }
    matches(selector) { return matches(this, selector); }
    closest(selector) {
      for (let n = this; n && n.nodeType === 1; n = n.parentNode) if (matches(n, selector)) return n;
      return null;
    }
    querySelector(s) { return query(this, s, true)[0] || null; }
    querySelectorAll(s) { return query(this, s, false); }
    getElementsByTagName(t) { return query(this, t, false); }
    getElementsByClassName(c) { return query(this, "." + c.trim().split(/\s+/).join("."), false); }
    insertAdjacentElement(where, el) {
      if (where === "beforeend") return this.appendChild(el);
      if (where === "afterbegin") return this.insertBefore(el, this.firstChild);
      if (where === "beforebegin") return this.parentNode && this.parentNode.insertBefore(el, this);
      if (where === "afterend") return this.parentNode && this.parentNode.insertBefore(el, this.nextSibling);
    }
    append(...nodes) { for (const n of nodes) this.appendChild(typeof n === "string" ? document.createTextNode(n) : n); }
    prepend(...nodes) { const first = this.firstChild; for (const n of nodes) this.insertBefore(typeof n === "string" ? document.createTextNode(n) : n, first); }
    replaceChildren(...nodes) { for (const c of this.childNodes.slice()) this.removeChild(c); this.append(...nodes); }
    setPointerCapture() {}
    releasePointerCapture() {}
    hasPointerCapture() { return false; }
    animate(keyframes, options) { return animateElement(this, keyframes, options); }
    getAnimations() { return animationsOf(this); }
    attachShadow() { return this; }
  }
  class HTMLElement extends Element {}
  class SVGElement extends Element {
    getBBox() { const r = this.getBoundingClientRect(); return { x: 0, y: 0, width: r.width, height: r.height }; }
  }
  // Every SVG node is one SVGElement here; the narrower interfaces libraries test
  // (`instanceof SVGGraphicsElement` to call getBBox) answer for all of them.
  const SVGGraphicsElement = class SVGGraphicsElement extends SVGElement { static [Symbol.hasInstance](v) { return v instanceof SVGElement; } };
  const SVGSVGElement = class SVGSVGElement extends SVGElement { static [Symbol.hasInstance](v) { return v instanceof SVGElement && v.localName === "svg"; } };
  const htmlClasses = {};
  for (const name of ["Div", "Span", "Button", "Input", "TextArea", "Select", "Option", "Anchor", "Image", "Label", "Form", "UList", "LI", "Paragraph", "Heading", "Canvas", "Body", "Head", "Html", "Style", "Script", "Template", "Dialog", "Table", "IFrame", "Video", "Audio", "Media", "Unknown"]) {
    htmlClasses[name] = class extends HTMLElement {};
    Object.defineProperty(htmlClasses[name], "name", { value: "HTML" + name + "Element" });
  }
  // <video> and <audio>: played by GStreamer (src/media.rs, feature
  // `media`), the frames shown in the element. Without the feature a source
  // fails with MEDIA_ERR_SRC_NOT_SUPPORTED, as a browser that cannot decode.
  const mediaElements = new Set();
  class MediaError {
    constructor(code, message) { this.code = code; this.message = message; }
  }
  Object.assign(MediaError, { MEDIA_ERR_ABORTED: 1, MEDIA_ERR_NETWORK: 2, MEDIA_ERR_DECODE: 3, MEDIA_ERR_SRC_NOT_SUPPORTED: 4 });
  class TimeRanges {
    constructor(ranges) { this._r = ranges; }
    get length() { return this._r.length; }
    start(i) { if (!this._r[i]) throw new DOMException("no such range", "IndexSizeError"); return this._r[i][0]; }
    end(i) { if (!this._r[i]) throw new DOMException("no such range", "IndexSizeError"); return this._r[i][1]; }
  }
  const M = () => host.media;
  htmlClasses.Media = class extends HTMLElement {
    _m() {
      if (!this.__m) this.__m = { loaded: null, paused: true, ended: false, seeking: false, ready: 0, network: 0, duration: NaN, time: 0, volume: 1, muted: this.hasAttribute("muted"), rate: 1, defaultRate: 1, error: null, lastUpdate: 0, playing: false, size: [0, 0], pendingPlay: [] };
      return this.__m;
    }
    _mediaEvent(type) { this.dispatchEvent(new Event(type)); }
    setAttribute(name, value) {
      super.setAttribute(name, value);
      if (name === "src") { mediaElements.add(this); host.wake(0); }
      if (name === "muted" && this.__m === undefined) this._m();
    }
    get src() { const v = this.getAttribute("src"); return v ? new URL(v, "rustx://app/").href.replace(/^rustx:\/\/app\/__rustx/, "/__rustx") : ""; }
    set src(v) { this.setAttribute("src", v); }
    get currentSrc() { return this._m().loaded || ""; }
    get autoplay() { return this.hasAttribute("autoplay"); }
    set autoplay(v) { this.toggleAttribute("autoplay", !!v); }
    get loop() { return this.hasAttribute("loop"); }
    set loop(v) { this.toggleAttribute("loop", !!v); }
    get controls() { return this.hasAttribute("controls"); }
    set controls(v) { this.toggleAttribute("controls", !!v); }
    get preload() { return this.getAttribute("preload") || "auto"; }
    set preload(v) { this.setAttribute("preload", v); }
    get defaultMuted() { return this.hasAttribute("muted"); }
    set defaultMuted(v) { this.toggleAttribute("muted", !!v); }
    get paused() { return this._m().paused; }
    get ended() { return this._m().ended; }
    get seeking() { return this._m().seeking; }
    get readyState() { return this._m().ready; }
    get networkState() { return this._m().network; }
    get error() { return this._m().error; }
    get duration() { return this._m().duration; }
    get videoWidth() { return this._m().size[0]; }
    get videoHeight() { return this._m().size[1]; }
    get currentTime() {
      const m = this._m();
      if (m.loaded && M() && !m.seeking) { const st = M().state(this._id); if (st.length) m.time = st[0]; }
      return m.time;
    }
    set currentTime(t) {
      const m = this._m();
      t = Number(t);
      if (!Number.isFinite(t)) throw new TypeError("currentTime must be a finite number");
      m.time = Math.max(0, Number.isNaN(m.duration) ? t : Math.min(t, m.duration));
      if (!m.loaded || !M()) return;
      m.seeking = true; m.ended = false;
      this._mediaEvent("seeking");
      try { M().seek(this._id, m.time); } catch (e) { m.seeking = false; }
    }
    fastSeek(t) { this.currentTime = t; }
    get volume() { return this._m().volume; }
    set volume(v) {
      v = Number(v);
      if (!(v >= 0 && v <= 1)) throw new DOMException("volume must be between 0 and 1", "IndexSizeError");
      this._m().volume = v; this._applyVolume(); this._mediaEvent("volumechange");
    }
    get muted() { return this._m().muted; }
    set muted(v) { this._m().muted = !!v; this._applyVolume(); this._mediaEvent("volumechange"); }
    _applyVolume() { const m = this._m(); if (m.loaded && M()) try { M().volume(this._id, m.volume, m.muted); } catch (_) {} }
    get playbackRate() { return this._m().rate; }
    set playbackRate(r) {
      r = Number(r);
      if (!Number.isFinite(r)) throw new TypeError("playbackRate must be a finite number");
      if (r === 0) throw new DOMException("a playback rate of 0 is not supported", "NotSupportedError");
      this._m().rate = r;
      if (this._m().loaded && M()) try { M().rate(this._id, r); } catch (e) { throw new DOMException(String(e.message || e), "NotSupportedError"); }
      this._mediaEvent("ratechange");
    }
    get defaultPlaybackRate() { return this._m().defaultRate; }
    set defaultPlaybackRate(r) { this._m().defaultRate = Number(r); this._mediaEvent("ratechange"); }
    get buffered() { const d = this._m().duration; return new TimeRanges(this._m().ready >= 2 && Number.isFinite(d) ? [[0, d]] : []); }
    get seekable() { return this.buffered; }
    get played() { return new TimeRanges([]); }
    canPlayType(type) { return M() ? M().canPlay(String(type)) : ""; }
    _failed(code, message) {
      const m = this._m();
      m.error = new MediaError(code, message); m.network = 3; m.loaded = null;
      for (const p of m.pendingPlay.splice(0)) p.reject(new DOMException(message, "NotSupportedError"));
      this._mediaEvent("error");
    }
    load() {
      const m = this._m();
      flush();
      if (m.loaded && M()) M().close(this._id);
      m.loaded = null; m.error = null; m.ready = 0; m.duration = NaN; m.time = 0; m.ended = false; m.seeking = false; m.size = [0, 0];
      const wasPlaying = !m.paused;
      m.paused = true;
      for (const p of m.pendingPlay.splice(0)) p.reject(new DOMException("the load was interrupted by a new load", "AbortError"));
      if (wasPlaying) { this._mediaEvent("pause"); }
      const src = this.getAttribute("src");
      m.wanted = src;
      if (!src) { m.network = 3; this._mediaEvent("emptied"); return; }
      m.network = 2;
      this._mediaEvent("loadstart");
      mediaElements.add(this);
      if (!M()) return this._failed(4, "this program was built without media playback (rustx-native feature `media`)");
      try { M().open(this._id, src); } catch (e) { return this._failed(4, String(e.message || e)); }
      m.loaded = src;
      this._applyVolume();
      if (m.rate !== 1) try { M().rate(this._id, m.rate); } catch (_) {}
      host.wake(0);
    }
    play() {
      const m = this._m();
      if (m.error && m.error.code === 4) return Promise.reject(new DOMException(m.error.message, "NotSupportedError"));
      if (!m.loaded) this.load();
      if (m.error) return Promise.reject(new DOMException(m.error.message, "NotSupportedError"));
      const promise = new Promise((resolve, reject) => m.pendingPlay.push({ resolve, reject }));
      if (m.ended && !this.loop) { m.ended = false; m.time = 0; }
      try { M().play(this._id); } catch (e) { this._failed(3, String(e.message || e)); return promise; }
      if (m.paused) { m.paused = false; this._mediaEvent("play"); }
      if (m.ready >= 3) this._playing();
      return promise;
    }
    _playing() {
      const m = this._m();
      m.playing = true;
      this._mediaEvent("playing");
      for (const p of m.pendingPlay.splice(0)) p.resolve();
    }
    pause() {
      const m = this._m();
      if (m.loaded && M()) try { M().pause(this._id); } catch (_) {}
      for (const p of m.pendingPlay.splice(0)) p.reject(new DOMException("play() was interrupted by pause()", "AbortError"));
      if (!m.paused) { m.paused = true; m.playing = false; this._mediaEvent("timeupdate"); this._mediaEvent("pause"); }
    }
    // What GStreamer said since the last frame (`mediaTick`).
    _event(kind, detail) {
      const m = this._m();
      if (kind === "duration") {
        m.duration = Number(detail);
        if (m.ready >= 1) this._mediaEvent("durationchange");
      } else if (kind === "settled") {
        // The first preroll: the decoder has negotiated the picture and
        // holds the first frame.
        if (m.ready === 0) {
          const st = M().state(this._id);
          m.size = [st[2] || 0, st[3] || 0];
          if (Number.isNaN(m.duration) && st.length && Number.isFinite(st[1])) m.duration = st[1];
          if (!Number.isNaN(m.duration)) this._mediaEvent("durationchange");
          m.ready = 1; this._mediaEvent("loadedmetadata");
          m.ready = 2; this._mediaEvent("loadeddata");
          m.ready = 4; m.network = 1; this._mediaEvent("canplay"); this._mediaEvent("canplaythrough");
          if (!m.paused) this._playing();
          else if (this.autoplay) this.play().catch(() => {});
        } else if (m.seeking) { m.seeking = false; this._mediaEvent("timeupdate"); this._mediaEvent("seeked"); }
      } else if (kind === "ended") {
        if (this.loop) { M().seek(this._id, 0); return; }
        m.ended = true; m.time = m.duration;
        this._mediaEvent("timeupdate");
        if (!m.paused) { m.paused = true; m.playing = false; this._mediaEvent("pause"); }
        this._mediaEvent("ended");
      } else if (kind === "error") {
        this._failed(/not.*(found|exist)|could not (open|read)/i.test(detail) ? 2 : /decod|codec|plugin/i.test(detail) ? 3 : 4, detail);
      }
    }
    // Each frame: a changed `src` reloads, and a playing element says
    // where it is (`timeupdate`, about four times a second).
    _tick(now) {
      const m = this._m();
      if ((this.getAttribute("src") || null) !== (m.wanted ?? null)) return this.load();
      if (m.playing && !m.paused && now - m.lastUpdate >= 250) {
        m.lastUpdate = now;
        const st = M().state(this._id);
        if (st.length) { m.time = st[0]; if (st[2]) m.size = [st[2], st[3]]; }
        this._mediaEvent("timeupdate");
      }
    }
  };
  Object.assign(htmlClasses.Media, { NETWORK_EMPTY: 0, NETWORK_IDLE: 1, NETWORK_LOADING: 2, NETWORK_NO_SOURCE: 3, HAVE_NOTHING: 0, HAVE_METADATA: 1, HAVE_CURRENT_DATA: 2, HAVE_FUTURE_DATA: 3, HAVE_ENOUGH_DATA: 4 });
  htmlClasses.Video = class extends htmlClasses.Media {
    get poster() { return this.getAttribute("poster") || ""; }
    set poster(v) { this.setAttribute("poster", v); }
    get playsInline() { return this.hasAttribute("playsinline"); }
    set playsInline(v) { this.toggleAttribute("playsinline", !!v); }
    getVideoPlaybackQuality() { return { creationTime: performance.now(), droppedVideoFrames: 0, totalVideoFrames: 0 }; }
  };
  htmlClasses.Audio = class extends htmlClasses.Media {};
  function mediaTick(now) {
    if (!mediaElements.size) return;
    if (M()) {
      for (const [id, kind, detail] of M().poll()) {
        const el = nodeById(Number(id));
        if (el && el._m) el._event(kind, detail);
      }
      M().present();
    }
    for (const el of mediaElements) {
      if (!el.isConnected && el._m().loaded) { M() && M().close(el._id); el._m().loaded = null; mediaElements.delete(el); continue; }
      el._tick(now);
    }
    if ([...mediaElements].some((el) => el._m().loaded)) host.wake(16);
  }

  // <select> and <option> as React reads and writes them: `options`,
  // `selectedIndex`, `value`, `selected`, `defaultSelected`.
  htmlClasses.Option = class extends HTMLElement {
    get value() { return this.hasAttribute("value") ? this.getAttribute("value") : this.text; }
    set value(v) { this.setAttribute("value", v); }
    get text() { return this.textContent.replace(/\s+/g, " ").trim(); }
    set text(v) { this.textContent = v; }
    get label() { return this.getAttribute("label") || this.text; }
    get defaultSelected() { return this.hasAttribute("selected"); }
    set defaultSelected(v) { this.toggleAttribute("selected", !!v); }
    get select() { let p = this.parentNode; while (p && p.localName !== "select") p = p.parentNode; return p; }
    get index() { const s = this.select; return s ? s.options.indexOf(this) : 0; }
    get selected() {
      if ("selected" in this._live) return this._live.selected;
      const s = this.select;
      if (s && !s.multiple) return s._chosen() === this;
      return this.defaultSelected;
    }
    set selected(v) {
      const s = this.select;
      if (v && s && !s.multiple) for (const o of s.options) if (o !== this && o.selected) o._setLive("selected", false);
      this._setLive("selected", !!v);
      if (s) selects.add(s);
    }
  };
  htmlClasses.Select = class extends HTMLElement {
    // Blitz draws no <select>: the option on show is the one marked
    // `data-rustx-shown` (the native user-agent sheet, src/ua.rs, shows that
    // one alone), and a click opens a list (`openSelect`).
    _mark() {
      const chosen = this.multiple ? null : this._chosen();
      if (chosen === this._shown) return;
      if (this._shown && this._shown.select === this) this._shown.removeAttribute("data-rustx-shown");
      if (chosen) chosen.setAttribute("data-rustx-shown", "");
      this._shown = chosen;
    }
    get options() {
      const list = [];
      const walk = (n) => { for (const c of n.childNodes) { if (c.localName === "option") list.push(c); else if (c.localName === "optgroup") walk(c); } };
      walk(this);
      list.item = (i) => list[i] || null;
      list.namedItem = (name) => list.find((o) => o.id === name || o.getAttribute("name") === name) || null;
      return list;
    }
    get length() { return this.options.length; }
    get multiple() { return this.hasAttribute("multiple"); }
    set multiple(v) { this.toggleAttribute("multiple", !!v); }
    get type() { return this.multiple ? "select-multiple" : "select-one"; }
    // The selected option of a single select: the last one marked, or the
    // first that is not disabled.
    _chosen() {
      const options = this.options;
      let chosen = null;
      for (const o of options) if (("selected" in o._live ? o._live.selected : o.defaultSelected)) chosen = o;
      return chosen || options.find((o) => !o.disabled) || null;
    }
    get selectedOptions() { return this.options.filter((o) => o.selected); }
    get selectedIndex() { return this.options.findIndex((o) => o.selected); }
    set selectedIndex(i) { this.options.forEach((o, n) => { o.selected = n === Number(i); }); }
    get value() { const o = this.options.find((o) => o.selected); return o ? o.value : ""; }
    set value(v) {
      v = v == null ? "" : String(v);
      let found = false;
      for (const o of this.options) { const hit = !found && o.value === v; if (hit) found = true; o._setLive("selected", hit); }
      selects.add(this);
    }
  };
  // A canvas with no context yet: `null`, as a browser without WebGL (or
  // without 2D) answers, which every library checks for.
  htmlClasses.Canvas = class extends HTMLElement {
    get width() { return Number(this.getAttribute("width") || 300); }
    set width(v) { this.setAttribute("width", String(v)); }
    get height() { return Number(this.getAttribute("height") || 150); }
    set height(v) { this.setAttribute("height", String(v)); }
    // "2d" is drawn natively (src/canvas.rs); WebGL is not there, and
    // `null` is what a browser without it answers.
    getContext(type, attrs) {
      if (type === "2d") {
        if (this._gl) return null;
        return this._ctx || (this._ctx = new CanvasRenderingContext2D(this));
      }
      const version = type === "webgl2" ? 2 : type === "webgl" || type === "experimental-webgl" ? 1 : 0;
      if (!version || this._ctx || !g.__rustx_webgl) return null;
      if (this._gl) return this._gl._version === version ? this._gl : null;
      flush();
      this._gl = g.__rustx_webgl.create(this, version, attrs, webglHelpers);
      return this._gl;
    }
    // PNG, whatever type is asked (a browser falls back to PNG too).
    _png() {
      if (this._ctx) { flush(); this._ctx._flush(); }
      if (!this.width || !this.height) return null;
      return new Blob([new Uint8Array(host.canvasPng(this._id === undefined ? -1 : this._id, this.width, this.height))], { type: "image/png" });
    }
    toDataURL() { const b = this._png(); return b ? dataURLOf(b) : "data:,"; }
    toBlob(cb) { const b = this._png(); if (cb) setTimeout(() => cb(b), 0); }
    setAttribute(name, value) {
      super.setAttribute(name, value);
      // Setting a size clears the canvas, as in a browser.
      if ((name === "width" || name === "height") && this._ctx) this._ctx._reset();
      if ((name === "width" || name === "height") && this._gl) g.__rustx_webgl.resize(this._gl);
    }
  };

  // The 2D context: state here, pixels in Rust. Paths are kept in canvas
  // pixels (the transform applied as they are built), arcs as curves.
  const canvases = new Set();
  const COMPOSITES = new Set(["source-over", "source-in", "source-out", "source-atop", "destination-over", "destination-in", "destination-out", "destination-atop", "lighter", "copy", "xor", "multiply", "screen", "overlay", "darken", "lighten", "color-dodge", "color-burn", "hard-light", "soft-light", "difference", "exclusion", "hue", "saturation", "color", "luminosity"]);
  class CanvasRenderingContext2D {
    constructor(canvas) { this.canvas = canvas; this._reset(); }
    _reset() {
      this._ops = [];
      this._sources = [];
      this._stack = [];
      this._s = { m: [1, 0, 0, 1, 0, 0], fill: "#000", stroke: "#000", lineWidth: 1, lineCap: "butt", lineJoin: "miter", miterLimit: 10, alpha: 1, font: "10px sans-serif", textAlign: "start", textBaseline: "alphabetic", clips: 0, dash: [], comp: "source-over", sBlur: 0, sColor: "rgba(0, 0, 0, 0)", sX: 0, sY: 0 };
      this._fxSaid = "source-over|0|rgba(0, 0, 0, 0)|0|0";
      this._path = [];
      this._dirty();
    }
    _dirty() { canvases.add(this); host.wake(0); }
    _pt(x, y) { const m = this._s.m; return [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]; }
    _scale() { const m = this._s.m; return Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2])) || 1; }
    _paint(p) {
      if (p && p._grad) {
        const g = p._grad;
        const a = this._pt(g[1], g[2]), b = this._pt(g[g[0] === "lin" ? 3 : 4], g[g[0] === "lin" ? 4 : 5]);
        if (g[0] === "con") { const m = this._s.m, c = this._pt(g[1], g[2]); return ["con", c[0], c[1], g[3] + Math.atan2(m[1], m[0]), p._stops]; }
        return g[0] === "lin" ? ["lin", a[0], a[1], b[0], b[1], p._stops] : ["rad", a[0], a[1], g[3] * this._scale(), b[0], b[1], g[6] * this._scale(), p._stops];
      }
      if (p && p._pat) {
        if (!this._sources) this._sources = [];
        this._sources.push(p._pat);
        const m = this._s.m, q = p._m;
        const t = [m[0] * q[0] + m[2] * q[1], m[1] * q[0] + m[3] * q[1], m[0] * q[2] + m[2] * q[3], m[1] * q[2] + m[3] * q[3], m[0] * q[4] + m[2] * q[5] + m[4], m[1] * q[4] + m[3] * q[5] + m[5]];
        return ["pat", this._sources.length - 1, p._rep, t];
      }
      return typeof p === "string" ? p : "#000";
    }
    // State.
    get fillStyle() { return this._s.fill; } set fillStyle(v) { this._s.fill = v; }
    get strokeStyle() { return this._s.stroke; } set strokeStyle(v) { this._s.stroke = v; }
    get lineWidth() { return this._s.lineWidth; } set lineWidth(v) { if (v > 0) this._s.lineWidth = +v; }
    get lineCap() { return this._s.lineCap; } set lineCap(v) { this._s.lineCap = v; }
    get lineJoin() { return this._s.lineJoin; } set lineJoin(v) { this._s.lineJoin = v; }
    get miterLimit() { return this._s.miterLimit; } set miterLimit(v) { this._s.miterLimit = +v; }
    get globalAlpha() { return this._s.alpha; } set globalAlpha(v) { if (v >= 0 && v <= 1) this._s.alpha = +v; }
    get font() { return this._s.font; } set font(v) { this._s.font = v; }
    get textAlign() { return this._s.textAlign; } set textAlign(v) { this._s.textAlign = v; }
    get textBaseline() { return this._s.textBaseline; } set textBaseline(v) { this._s.textBaseline = v; }
    // Compositing and shadows: said to the host as an ["fx", …] command
    // before the next drawing that has them different from the last.
    get globalCompositeOperation() { return this._s.comp; }
    set globalCompositeOperation(v) { if (COMPOSITES.has(v)) this._s.comp = v; }
    get shadowBlur() { return this._s.sBlur; } set shadowBlur(v) { if (v >= 0 && isFinite(v)) this._s.sBlur = +v; }
    get shadowColor() { return this._s.sColor; } set shadowColor(v) { this._s.sColor = String(v); }
    get shadowOffsetX() { return this._s.sX; } set shadowOffsetX(v) { if (isFinite(v)) this._s.sX = +v; }
    get shadowOffsetY() { return this._s.sY; } set shadowOffsetY(v) { if (isFinite(v)) this._s.sY = +v; }
    _fx() {
      const s = this._s, key = `${s.comp}|${s.sBlur}|${s.sColor}|${s.sX}|${s.sY}`;
      if (key !== this._fxSaid) { this._ops.push(["fx", s.comp, s.sBlur, s.sColor, s.sX, s.sY]); this._fxSaid = key; }
    }
    imageSmoothingEnabled = true;
    setLineDash(d) { this._s.dash = Array.isArray(d) ? d.slice() : []; }
    getLineDash() { return this._s.dash.slice(); }
    save() { this._stack.push({ ...this._s, m: this._s.m.slice(), clips: 0 }); }
    restore() {
      const prev = this._stack.pop();
      if (!prev) return;
      for (let i = 0; i < this._s.clips; i++) this._ops.push(["unclip"]);
      this._s = prev;
    }
    // Transform.
    setTransform(a, b, c, d, e, f) { if (typeof a === "object" && a) ({ a, b, c, d, e, f } = a); this._s.m = [a, b, c, d, e, f].map(Number); }
    resetTransform() { this._s.m = [1, 0, 0, 1, 0, 0]; }
    getTransform() { const [a, b, c, d, e, f] = this._s.m; return { a, b, c, d, e, f }; }
    transform(a, b, c, d, e, f) {
      const m = this._s.m;
      this._s.m = [m[0] * a + m[2] * b, m[1] * a + m[3] * b, m[0] * c + m[2] * d, m[1] * c + m[3] * d, m[0] * e + m[2] * f + m[4], m[1] * e + m[3] * f + m[5]];
    }
    translate(x, y) { this.transform(1, 0, 0, 1, x, y); }
    scale(x, y) { this.transform(x, 0, 0, y, 0, 0); }
    rotate(r) { const c = Math.cos(r), s = Math.sin(r); this.transform(c, s, -s, c, 0, 0); }
    // Paths.
    beginPath() { this._path = []; }
    moveTo(x, y) { this._path.push("M", ...this._pt(x, y)); this._start = [x, y]; this._last = [x, y]; }
    lineTo(x, y) { if (!this._last) return this.moveTo(x, y); this._path.push("L", ...this._pt(x, y)); this._last = [x, y]; }
    closePath() { if (this._path.length) { this._path.push("Z"); this._last = this._start; } }
    quadraticCurveTo(cx, cy, x, y) { if (!this._last) this.moveTo(cx, cy); this._path.push("Q", ...this._pt(cx, cy), ...this._pt(x, y)); this._last = [x, y]; }
    bezierCurveTo(a, b, c, d, x, y) { if (!this._last) this.moveTo(a, b); this._path.push("C", ...this._pt(a, b), ...this._pt(c, d), ...this._pt(x, y)); this._last = [x, y]; }
    rect(x, y, w, h) { this.moveTo(x, y); this.lineTo(x + w, y); this.lineTo(x + w, y + h); this.lineTo(x, y + h); this.closePath(); this.moveTo(x, y); }
    roundRect(x, y, w, h, r = 0) {
      r = Math.min(Math.abs(Array.isArray(r) ? r[0] || 0 : r), Math.abs(w) / 2, Math.abs(h) / 2);
      this.moveTo(x + r, y); this.arcTo(x + w, y, x + w, y + h, r); this.arcTo(x + w, y + h, x, y + h, r);
      this.arcTo(x, y + h, x, y, r); this.arcTo(x, y, x + w, y, r); this.closePath();
    }
    ellipse(x, y, rx, ry, rot, a0, a1, ccw) {
      // Curves of at most a quarter turn, each a cubic.
      let sweep = a1 - a0;
      if (!ccw && sweep < 0) sweep = (sweep % (2 * Math.PI)) + 2 * Math.PI;
      if (ccw && sweep > 0) sweep = (sweep % (2 * Math.PI)) - 2 * Math.PI;
      if (Math.abs(a1 - a0) >= 2 * Math.PI) sweep = ccw ? -2 * Math.PI : 2 * Math.PI;
      const cr = Math.cos(rot || 0), sr = Math.sin(rot || 0);
      const at = (t) => { const px = rx * Math.cos(t), py = ry * Math.sin(t); return [x + px * cr - py * sr, y + px * sr + py * cr]; };
      const d = (t) => { const px = -rx * Math.sin(t), py = ry * Math.cos(t); return [px * cr - py * sr, px * sr + py * cr]; };
      const first = at(a0);
      if (this._last) this.lineTo(first[0], first[1]); else this.moveTo(first[0], first[1]);
      const n = Math.max(1, Math.ceil(Math.abs(sweep) / (Math.PI / 2)));
      const step = sweep / n, k = (4 / 3) * Math.tan(step / 4);
      for (let i = 0; i < n; i++) {
        const t0 = a0 + i * step, t1 = t0 + step;
        const p0 = at(t0), p1 = at(t1), d0 = d(t0), d1 = d(t1);
        this.bezierCurveTo(p0[0] + k * d0[0], p0[1] + k * d0[1], p1[0] - k * d1[0], p1[1] - k * d1[1], p1[0], p1[1]);
      }
    }
    arc(x, y, r, a0, a1, ccw) { this.ellipse(x, y, r, r, 0, a0, a1, ccw); }
    arcTo(x1, y1, x2, y2, r) {
      if (!this._last) this.moveTo(x1, y1);
      const [x0, y0] = this._last;
      const v1 = [x0 - x1, y0 - y1], v2 = [x2 - x1, y2 - y1];
      const l1 = Math.hypot(...v1), l2 = Math.hypot(...v2);
      const angle = Math.acos(Math.max(-1, Math.min(1, (v1[0] * v2[0] + v1[1] * v2[1]) / (l1 * l2 || 1))));
      if (!r || !l1 || !l2 || angle === 0 || angle === Math.PI) return this.lineTo(x1, y1);
      const t = r / Math.tan(angle / 2);
      const p1 = [x1 + (v1[0] / l1) * t, y1 + (v1[1] / l1) * t], p2 = [x1 + (v2[0] / l2) * t, y1 + (v2[1] / l2) * t];
      const cross = v1[0] * v2[1] - v1[1] * v2[0];
      const n1 = cross > 0 ? [v1[1] / l1, -v1[0] / l1] : [-v1[1] / l1, v1[0] / l1];
      const c = [p1[0] + n1[0] * r, p1[1] + n1[1] * r];
      this.lineTo(p1[0], p1[1]);
      this.ellipse(c[0], c[1], r, r, 0, Math.atan2(p1[1] - c[1], p1[0] - c[0]), Math.atan2(p2[1] - c[1], p2[0] - c[0]), cross > 0);
    }
    // Drawing.
    fill(a, b) {
      const path = a && a._path ? a._path : this._path;
      const rule = typeof a === "string" ? a : b || "nonzero";
      this._fx(); this._ops.push(["fill", this._paint(this._s.fill), this._s.alpha, rule, path.slice()]); this._dirty();
    }
    stroke(p) {
      const path = p && p._path ? p._path : this._path;
      this._fx(); this._ops.push(["stroke", this._paint(this._s.stroke), this._s.alpha, this._s.lineWidth * this._scale(), this._s.lineCap, this._s.lineJoin, this._s.miterLimit, path.slice()]); this._dirty();
    }
    clip(a, b) {
      const path = a && a._path ? a._path : this._path;
      this._ops.push(["clip", typeof a === "string" ? a : b || "nonzero", path.slice()]); this._s.clips++;
    }
    _rectPath(x, y, w, h) { const p = [x, y, x + w, y, x + w, y + h, x, y + h].map((v, i, all) => (i % 2 ? null : this._pt(all[i], all[i + 1]))).filter(Boolean); return ["M", ...p[0], "L", ...p[1], "L", ...p[2], "L", ...p[3], "Z"]; }
    fillRect(x, y, w, h) { this._fx(); this._ops.push(["fill", this._paint(this._s.fill), this._s.alpha, "nonzero", this._rectPath(x, y, w, h)]); this._dirty(); }
    strokeRect(x, y, w, h) { this._fx(); this._ops.push(["stroke", this._paint(this._s.stroke), this._s.alpha, this._s.lineWidth * this._scale(), this._s.lineCap, this._s.lineJoin, this._s.miterLimit, this._rectPath(x, y, w, h)]); this._dirty(); }
    clearRect(x, y, w, h) {
      const m = this._s.m;
      // The whole canvas cleared: what was drawn before is gone for good.
      if (m[1] === 0 && m[2] === 0 && this._s.clips === 0) {
        const [x0, y0] = this._pt(x, y), [x1, y1] = this._pt(x + w, y + h);
        if (Math.min(x0, x1) <= 0 && Math.min(y0, y1) <= 0 && Math.max(x0, x1) >= this.canvas.width && Math.max(y0, y1) >= this.canvas.height) {
          this._ops = []; this._sources = []; this._fxSaid = "source-over|0|rgba(0, 0, 0, 0)|0|0"; this._dirty(); return;
        }
      }
      this._ops.push(["clear", this._rectPath(x, y, w, h)]); this._dirty();
    }
    // The path is kept in canvas pixels, and so is the point: curves cut in
    // 16 straight pieces, then the winding rule.
    isPointInPath(a, b, c, d) {
      const [path, x, y, rule] = a && a._path ? [a._path, b, c, d] : [this._path, a, b, c];
      let wind = 0, cross = 0;
      for (const [x0, y0, x1, y1] of canvasSegments(path)) {
        if ((y0 <= y) !== (y1 <= y)) {
          const at = x0 + ((y - y0) * (x1 - x0)) / (y1 - y0);
          if (at > x) { cross++; wind += y1 > y0 ? 1 : -1; }
        }
      }
      return rule === "evenodd" ? cross % 2 === 1 : wind !== 0;
    }
    isPointInStroke(a, b, c) {
      const [path, x, y] = a && a._path ? [a._path, b, c] : [this._path, a, b];
      const half = (this._s.lineWidth * this._scale()) / 2;
      for (const [x0, y0, x1, y1] of canvasSegments(path)) {
        const dx = x1 - x0, dy = y1 - y0, len = dx * dx + dy * dy;
        const t = len ? Math.max(0, Math.min(1, ((x - x0) * dx + (y - y0) * dy) / len)) : 0;
        if (Math.hypot(x - (x0 + t * dx), y - (y0 + t * dy)) <= half) return true;
      }
      return false;
    }
    // Gradients and patterns.
    createLinearGradient(x0, y0, x1, y1) { return canvasGradient(["lin", x0, y0, x1, y1]); }
    createRadialGradient(x0, y0, r0, x1, y1, r1) { return canvasGradient(["rad", x0, y0, r0, x1, y1, r1]); }
    createConicGradient(a, x, y) { return canvasGradient(["con", x, y, a]); }
    // The picture as it is now, as a browser takes it; drawn repeated in
    // the user space of the fill or stroke that uses it.
    createPattern(image, repetition) {
      const src = this._source(image);
      if (!src) return null;
      const rep = repetition === null || repetition === "" || repetition === undefined ? "repeat" : String(repetition);
      if (!["repeat", "repeat-x", "repeat-y", "no-repeat"].includes(rep)) throw Object.assign(new Error(`createPattern: "${rep}" is not a repetition`), { name: "SyntaxError" });
      const ref = src.ref && src.ref.data ? src.ref : (image._id !== undefined ? { w: src.w, h: src.h, data: host.canvasRead(image._id, 0, 0, src.w, src.h) } : src.ref);
      return { _pat: ref, _rep: rep, _m: [1, 0, 0, 1, 0, 0], setTransform(m) { if (m) this._m = [m.a ?? 1, m.b ?? 0, m.c ?? 0, m.d ?? 1, m.e ?? 0, m.f ?? 0]; } };
    }
    // Text: laid out and drawn by the host (src/text.rs) in the context's
    // font, align, baseline and transform.
    measureText(text) {
      const [width, ascent, descent] = host.measureText(this._s.font, String(text));
      const left = this._s.textAlign === "center" ? width / 2 : this._s.textAlign === "right" || this._s.textAlign === "end" ? width : 0;
      return { width, actualBoundingBoxLeft: left, actualBoundingBoxRight: width - left, actualBoundingBoxAscent: ascent, actualBoundingBoxDescent: descent, fontBoundingBoxAscent: ascent, fontBoundingBoxDescent: descent, emHeightAscent: ascent, emHeightDescent: descent, alphabeticBaseline: 0 };
    }
    _text(mode, text, x, y, maxWidth) {
      const s = this._s;
      this._fx();
      this._ops.push(["text", this._paint(mode === "fill" ? s.fill : s.stroke), s.alpha, mode, s.lineWidth, String(text), Number(x), Number(y), s.font, s.textAlign, s.textBaseline, s.m.slice(), maxWidth === undefined ? 0 : Number(maxWidth)]);
      this._dirty();
    }
    fillText(text, x, y, maxWidth) { this._text("fill", text, x, y, maxWidth); }
    strokeText(text, x, y, maxWidth) { this._text("stroke", text, x, y, maxWidth); }
    // Pictures. A source is an <img>, a canvas, an ImageBitmap or ImageData;
    // its pixels are read by the host when the canvas is painted.
    _source(image) {
      if (image instanceof ImageData) return { ref: { w: image.width, h: image.height, data: image.data.buffer.slice(image.data.byteOffset, image.data.byteOffset + image.width * image.height * 4) }, w: image.width, h: image.height };
      if (image && image._bitmap) return this._source(image._bitmap);
      if (image && image._id !== undefined) {
        flush();
        if (image._ctx) image._ctx._flush();
        const size = image instanceof htmlClasses.Canvas ? [image.width, image.height] : host.imageSize(image._id);
        if (!size.length) return null;
        return { ref: image._id, w: size[0], h: size[1] };
      }
      return null;
    }
    _image(src, alpha, copy, m, sx, sy, sw, sh, dx, dy, dw, dh) {
      if (!this._sources) this._sources = [];
      this._sources.push(src.ref);
      if (!copy) this._fx();
      this._ops.push(["image", this._sources.length - 1, alpha, !!this.imageSmoothingEnabled, copy, m, sx, sy, sw, sh, dx, dy, dw, dh]);
      this._dirty();
    }
    drawImage(image, ...a) {
      const src = this._source(image);
      if (!src) return;
      let sx = 0, sy = 0, sw = src.w, sh = src.h, dx, dy, dw = src.w, dh = src.h;
      if (a.length === 2) [dx, dy] = a;
      else if (a.length === 4) [dx, dy, dw, dh] = a;
      else if (a.length === 8) [sx, sy, sw, sh, dx, dy, dw, dh] = a;
      else throw new TypeError("drawImage: 3, 5 or 9 arguments");
      this._image(src, this._s.alpha, false, this._s.m.slice(), +sx, +sy, +sw, +sh, +dx, +dy, +dw, +dh);
    }
    createImageData(w, h) {
      if (w instanceof ImageData) return new ImageData(w.width, w.height);
      return new ImageData(Math.abs(w | 0), Math.abs(h | 0));
    }
    getImageData(x, y, w, h) {
      flush();
      this._flush();
      const c = this.canvas;
      const buf = c._id === undefined ? new ArrayBuffer(w * h * 4) : host.canvasRead(c._id, x, y, w, h);
      return new ImageData(new Uint8ClampedArray(buf), w, h);
    }
    // Replaces the pixels, ignoring the transform, alpha and compositing.
    putImageData(data, dx, dy, sx = 0, sy = 0, sw = data.width, sh = data.height) {
      const src = this._source(data);
      this._image(src, 1, true, [1, 0, 0, 1, 0, 0], +sx, +sy, +sw, +sh, +dx + +sx, +dy + +sy, +sw, +sh);
    }
    _flush() {
      const c = this.canvas;
      if (c._id === undefined) return;
      host.canvas(c._id, c.width, c.height, JSON.stringify(this._ops), this._sources || []);
      // A canvas drawn every frame (a video, a chart) would keep every
      // command it was ever given: past a few hundred, its own pixels
      // become the one command to start from. Not inside a clip, whose
      // matching unclip is still to come.
      if (this._ops.length > 256 && this._s.clips === 0 && this._stack.every((st) => st.clips === 0)) {
        this._ops = [];
        this._sources = [];
        this._fxSaid = "source-over|0|rgba(0, 0, 0, 0)|0|0";
        this._image({ ref: c._id }, 1, true, [1, 0, 0, 1, 0, 0], 0, 0, c.width, c.height, 0, 0, c.width, c.height);
        canvases.delete(this);
      }
    }
  }
  class ImageData {
    constructor(a, b, c) {
      if (a instanceof Uint8ClampedArray) { this.data = a; this.width = b >>> 0; this.height = c === undefined ? a.length / 4 / this.width : c >>> 0; }
      else { this.width = a >>> 0; this.height = b >>> 0; this.data = new Uint8ClampedArray(this.width * this.height * 4); }
      this.colorSpace = "srgb";
    }
  }
  class ImageBitmap {
    constructor(bitmap, w, h) { this._bitmap = bitmap; this.width = w; this.height = h; }
    close() { this._bitmap = null; }
  }
  // A copy of the pixels at the time of the call, as a browser takes it.
  // A Blob is decoded first, through an <img> of its bytes; an options
  // object (premultiplyAlpha, colorSpaceConversion...) is accepted and,
  // but for imageOrientation "flipY", not applied.
  function createImageBitmap(image, sx, sy, sw, sh, options) {
    if (typeof sx === "object" && sx !== null) { options = sx; sx = sy = sw = sh = undefined; }
    if (image instanceof Blob) {
      return new Promise((resolve, reject) => {
        const img = document.createElement("img");
        img.addEventListener("load", () => createImageBitmap(img, sx, sy, sw, sh, options).then(resolve, reject), { once: true });
        img.addEventListener("error", () => reject(Object.assign(new Error("createImageBitmap: the blob is not an image this window decodes"), { name: "InvalidStateError" })), { once: true });
        img.src = dataURLOf(image);
      });
    }
    try {
      const probe = CanvasRenderingContext2D.prototype._source.call(CanvasRenderingContext2D.prototype, image);
      if (!probe) return Promise.reject(Object.assign(new Error("createImageBitmap: the source has no pixels yet"), { name: "InvalidStateError" }));
      const w = sw ?? probe.w, h = sh ?? probe.h;
      const data = image instanceof ImageData ? image : null;
      let pixels;
      if (data && sx === undefined) pixels = new ImageData(new Uint8ClampedArray(data.data), data.width, data.height);
      else if (image._id !== undefined) pixels = new ImageData(new Uint8ClampedArray(host.canvasRead(image._id, sx || 0, sy || 0, w, h)), w, h);
      else pixels = new ImageData(new Uint8ClampedArray(data.data), data.width, data.height);
      if (options && options.imageOrientation === "flipY") {
        const row = w * 4, d = pixels.data, tmp = new Uint8ClampedArray(row);
        for (let top = 0, bottom = h - 1; top < bottom; top++, bottom--) {
          tmp.set(d.subarray(top * row, top * row + row));
          d.copyWithin(top * row, bottom * row, bottom * row + row);
          d.set(tmp, bottom * row);
        }
      }
      return Promise.resolve(new ImageBitmap(pixels, w, h));
    } catch (e) { return Promise.reject(e); }
  }
  // A path's pieces as straight segments, every subpath closed.
  function canvasSegments(p) {
    const out = []; let sx = 0, sy = 0, x = 0, y = 0, i = 0;
    const close = () => { if (x !== sx || y !== sy) out.push([x, y, sx, sy]); };
    const curve = (pts) => {
      for (let k = 1; k <= 16; k++) {
        const t = k / 16, u = 1 - t;
        const [nx, ny] = pts.length === 4
          ? [u * u * x + 2 * u * t * pts[0] + t * t * pts[2], u * u * y + 2 * u * t * pts[1] + t * t * pts[3]]
          : [u * u * u * x + 3 * u * u * t * pts[0] + 3 * u * t * t * pts[2] + t * t * t * pts[4], u * u * u * y + 3 * u * u * t * pts[1] + 3 * u * t * t * pts[3] + t * t * t * pts[5]];
        out.push([x0c, y0c, nx, ny]); x0c = nx; y0c = ny;
      }
    };
    let x0c = 0, y0c = 0;
    while (i < p.length) {
      const k = p[i];
      if (k === "M") { close(); sx = x = p[i + 1]; sy = y = p[i + 2]; i += 3; }
      else if (k === "L") { out.push([x, y, p[i + 1], p[i + 2]]); x = p[i + 1]; y = p[i + 2]; i += 3; }
      else if (k === "Q") { x0c = x; y0c = y; curve(p.slice(i + 1, i + 5)); x = p[i + 3]; y = p[i + 4]; i += 5; }
      else if (k === "C") { x0c = x; y0c = y; curve(p.slice(i + 1, i + 7)); x = p[i + 5]; y = p[i + 6]; i += 7; }
      else if (k === "Z") { close(); x = sx; y = sy; i += 1; }
      else i += 1;
    }
    close();
    return out;
  }
  function canvasGradient(spec) {
    return { _grad: spec, _stops: [], addColorStop(offset, color) { this._stops.push([Number(offset), String(color)]); } };
  }
  class Path2D {
    constructor(from) { this._path = from && from._path ? from._path.slice() : []; }
  }
  // Path2D's building calls, with no transform of its own.
  for (const name of ["moveTo", "lineTo", "closePath", "quadraticCurveTo", "bezierCurveTo", "rect", "roundRect", "ellipse", "arc", "arcTo"]) {
    Path2D.prototype[name] = function (...args) {
      const proxy = Object.create(CanvasRenderingContext2D.prototype);
      proxy._s = { m: [1, 0, 0, 1, 0, 0] }; proxy._path = this._path; proxy._last = this._last; proxy._start = this._start;
      CanvasRenderingContext2D.prototype[name].apply(proxy, args);
      this._last = proxy._last; this._start = proxy._start;
    };
  }
  Path2D.prototype.addPath = function (p) { if (p && p._path) this._path.push(...p._path); };
  // <img>: its pixels are decoded by the window; `load` is sent here once
  // they are there, as a page waits for before drawing it into a canvas.
  const pendingImages = new Map();
  htmlClasses.Image = class extends HTMLElement {
    get src() { return this.getAttribute("src") || ""; }
    set src(v) { this.setAttribute("src", v); }
    get alt() { return this.getAttribute("alt") || ""; }
    set alt(v) { this.setAttribute("alt", v); }
    get crossOrigin() { return this.getAttribute("crossorigin"); }
    set crossOrigin(v) { v == null ? this.removeAttribute("crossorigin") : this.setAttribute("crossorigin", v); }
    get decoding() { return this.getAttribute("decoding") || "auto"; }
    set decoding(v) { this.setAttribute("decoding", v); }
    get loading() { return this.getAttribute("loading") || "eager"; }
    set loading(v) { this.setAttribute("loading", v); }
    get width() { return Number(this.getAttribute("width")) || this.naturalWidth; }
    set width(v) { this.setAttribute("width", String(v)); }
    get height() { return Number(this.getAttribute("height")) || this.naturalHeight; }
    set height(v) { this.setAttribute("height", String(v)); }
    _size() { if (this._id === undefined) return []; flush(); return host.imageSize(this._id); }
    get naturalWidth() { return this._size()[0] || 0; }
    get naturalHeight() { return this._size()[1] || 0; }
    get complete() { return !this.src || this._size().length > 0 || this._failed === this.src; }
    get currentSrc() { return this.src; }
    decode() {
      if (this._size().length) return Promise.resolve();
      return new Promise((resolve, reject) => {
        const done = () => { this.removeEventListener("error", fail); resolve(); };
        const fail = () => { this.removeEventListener("load", done); reject(Object.assign(new Error("the image could not be decoded"), { name: "EncodingError" })); };
        this.addEventListener("load", done, { once: true });
        this.addEventListener("error", fail, { once: true });
      });
    }
    setAttribute(name, value) {
      super.setAttribute(name, value);
      if (name === "src") {
        this._failed = null;
        // The window reads files and data: URLs, not the page's blobs.
        const blob = blobURLs.get(String(value));
        if (blob) emit(["sa", this._id, "src", dataURLOf(blob)]);
        if (value) { pendingImages.set(this, host.now()); host.wake(0); }
      }
    }
  };
  // How long a picture of the application's own files may take to decode
  // before it is reported as failed.
  const IMAGE_TIMEOUT_MS = 10000;
  function checkImages(now) {
    for (const [img, since] of pendingImages) {
      if (img._size().length) {
        pendingImages.delete(img);
        img.dispatchEvent(new Event("load"));
      } else if (now - since > IMAGE_TIMEOUT_MS) {
        pendingImages.delete(img);
        img._failed = img.src;
        img.dispatchEvent(new Event("error"));
      }
    }
  }
  // What webgl.js needs from here: the pending DOM written out, and the
  // pixels of a picture (an <img>, a canvas, ImageData, ImageBitmap).
  const webglHelpers = {
    flush: () => flush(),
    source(image) {
      if (image && image._gl && g.__rustx_webgl) g.__rustx_webgl.present();
      const src = CanvasRenderingContext2D.prototype._source.call(CanvasRenderingContext2D.prototype, image);
      return src;
    },
  };
  function flushCanvases() {
    for (const ctx of canvases) ctx._flush();
    canvases.clear();
    if (g.__rustx_webgl) g.__rustx_webgl.present();
  }
  for (const name of ["Option", "Select", "Canvas", "Media", "Video", "Audio"]) Object.defineProperty(htmlClasses[name], "name", { value: "HTML" + name + "Element" });
  // In a browser `value` and `checked` are the form controls' own accessors:
  // React and Radix set a value through
  // `Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set`.
  for (const [cls, names] of [[htmlClasses.Input, ["value", "checked", "defaultValue", "defaultChecked", "selectionStart", "selectionEnd"]], [htmlClasses.TextArea, ["value", "defaultValue", "selectionStart", "selectionEnd"]]]) {
    for (const name of names) {
      let proto = Element.prototype, d;
      while (proto && !(d = Object.getOwnPropertyDescriptor(proto, name))) proto = Object.getPrototypeOf(proto);
      if (d) Object.defineProperty(cls.prototype, name, d);
    }
  }

  // In a browser `nodeType`, `parentNode` and `localName` are accessors of
  // `Node.prototype` and `Element.prototype`, and Radix's aria-hidden reads
  // them there (`Object.getOwnPropertyDescriptor(Node.prototype,
  // "parentNode").get`) to step over shadow roots. Here they are the node's
  // own data: an accessor that reads it, and a setter that makes it own on
  // the first write, keep both kinds of reader working at the same speed.
  for (const [proto, name] of [[Node.prototype, "nodeType"], [Node.prototype, "parentNode"], [Element.prototype, "localName"]]) {
    Object.defineProperty(proto, name, {
      configurable: true,
      get() {
        const own = Object.getOwnPropertyDescriptor(this, name);
        return own ? own.value : name === "parentNode" ? null : undefined;
      },
      set(value) {
        Object.defineProperty(this, name, { value, writable: true, configurable: true, enumerable: true });
      },
    });
  }

  const TAG_CLASS = { div: "Div", span: "Span", button: "Button", input: "Input", textarea: "TextArea", select: "Select", option: "Option", a: "Anchor", img: "Image", label: "Label", form: "Form", ul: "UList", li: "LI", p: "Paragraph", h1: "Heading", h2: "Heading", h3: "Heading", h4: "Heading", h5: "Heading", h6: "Heading", canvas: "Canvas", body: "Body", head: "Head", html: "Html", style: "Style", script: "Script", template: "Template", dialog: "Dialog", table: "Table", iframe: "IFrame", video: "Video", audio: "Audio" };

  function makeElement(tag, ns, id) {
    if (ns === SVG_NS) return new SVGElement(tag, ns, id);
    const cls = htmlClasses[TAG_CLASS[String(tag).toLowerCase()] || "Unknown"];
    return new cls(tag, HTML_NS, id);
  }

  // ------------------------------------------------------------- selectors
  // Selectors Level 4 as pages and libraries write them: type, universal,
  // #id, .class, attributes (=, ~=, |=, ^=, $=, *=, with i/s flags), the
  // descendant, child (>), next-sibling (+) and subsequent-sibling (~)
  // combinators, comma lists, CSS escapes (Tailwind's `.hover\:bg-x`), and
  // the structural and logical pseudo-classes (:not, :is, :where, :has,
  // :nth-child(an+b of S), :first/last/only-child and -of-type, :empty,
  // :root, :scope, :checked, :disabled, :focus, :focus-within ...).
  // Parsed once per selector text.
  const parsedSelectors = new Map();
  function selectorError(text) {
    return new DOMException(`'${text}' is not a valid selector`, "SyntaxError");
  }
  // Splits `text` at top-level occurrences of `sep` (outside quotes,
  // brackets and parentheses).
  function splitTop(text, sep) {
    const out = [];
    let depth = 0, quote = null, start = 0;
    for (let i = 0; i < text.length; i++) {
      const c = text[i];
      if (c === "\\") { i++; continue; }
      if (quote) { if (c === quote) quote = null; continue; }
      if (c === '"' || c === "'") quote = c;
      else if (c === "(" || c === "[") depth++;
      else if (c === ")" || c === "]") depth--;
      else if (c === sep && depth === 0) { out.push(text.slice(start, i)); start = i + 1; }
    }
    out.push(text.slice(start));
    return out;
  }
  function unescapeIdent(s) {
    return s.replace(/\\([0-9a-fA-F]{1,6}\s?|[\s\S])/g, (_, e) => (/^[0-9a-fA-F]/.test(e) && e.trim().length > 0 && /^[0-9a-fA-F]+\s?$/.test(e) ? String.fromCodePoint(parseInt(e, 16)) : e));
  }
  const IDENT = String.raw`(?:\\[0-9a-fA-F]{1,6}\s?|\\[\s\S]|[\w\u00a0-\uffff-])+`;
  const TOKEN = new RegExp(
    String.raw`\s*([>+~])\s*|(\s+)|(\*|${IDENT})|#(${IDENT})|\.(${IDENT})|\[\s*(${IDENT})\s*(?:([~|^$*]?=)\s*(?:"((?:\\.|[^"\\])*)"|'((?:\\.|[^'\\])*)'|(${IDENT}))\s*([iIsS])?\s*)?\]|(::?)(${IDENT})(\()?`,
    "y"
  );
  // The text inside the parentheses that start at `from` (just after "(").
  function inParens(text, from) {
    let depth = 1, quote = null;
    for (let i = from; i < text.length; i++) {
      const c = text[i];
      if (c === "\\") { i++; continue; }
      if (quote) { if (c === quote) quote = null; continue; }
      if (c === '"' || c === "'") quote = c;
      else if (c === "(") depth++;
      else if (c === ")" && --depth === 0) return [text.slice(from, i), i + 1];
    }
    throw selectorError(text);
  }
  // A complex selector: compounds right to left, each with the combinator
  // that links it to the one before.
  function parseComplex(text) {
    const steps = [];
    const fresh = () => ({ tag: null, ids: [], classes: [], attrs: [], pseudos: [], never: false });
    let compound = fresh(), pending = null, empty = true, at = 0;
    const src = text.trim();
    while (at < src.length) {
      TOKEN.lastIndex = at;
      const m = TOKEN.exec(src);
      if (!m || m.index !== at) throw selectorError(text);
      at = TOKEN.lastIndex;
      if (m[1] || m[2]) {
        // A combinator (or whitespace) after a compound closes it.
        if (empty) throw selectorError(text);
        if (pending === null) { steps.push({ compound, combinator: null }); compound = fresh(); }
        if (m[1] || pending === null) pending = m[1] || " ";
        steps[steps.length - 1].combinator = pending;
        continue;
      }
      pending = null;
      if (m[3] !== undefined) compound.tag = m[3] === "*" ? null : unescapeIdent(m[3]).toLowerCase();
      else if (m[4] !== undefined) compound.ids.push(unescapeIdent(m[4]));
      else if (m[5] !== undefined) compound.classes.push(unescapeIdent(m[5]));
      else if (m[6] !== undefined) {
        const value = m[8] ?? m[9] ?? m[10];
        compound.attrs.push({ name: unescapeIdent(m[6]).toLowerCase(), op: m[7] || null, value: value === undefined ? null : unescapeIdent(value), insensitive: /i/i.test(m[11] || "") });
      } else if (m[12]) {
        const name = unescapeIdent(m[13]).toLowerCase();
        let arg = null;
        if (m[14]) { const [inside, next] = inParens(src, at); arg = inside; at = next; }
        if (m[12] === "::" || ["before", "after", "first-line", "first-letter"].includes(name)) compound.never = true;
        else compound.pseudos.push(pseudoOf(name, arg, text));
      }
      empty = false;
    }
    if (empty || pending !== null) throw selectorError(text);
    steps.push({ compound, combinator: null });
    return steps;
  }
  function parseList(text) {
    let list = parsedSelectors.get(text);
    if (list) return list;
    list = splitTop(String(text), ",").map(parseComplex);
    if (parsedSelectors.size > 2000) parsedSelectors.clear();
    parsedSelectors.set(text, list);
    return list;
  }
  // `an+b` (odd, even, 3, -n+2, 2n+1 ...) and an optional `of S`.
  function parseNth(arg, text) {
    const [formula, of] = arg.split(/\s+of\s+/i);
    const f = formula.replace(/\s+/g, "").toLowerCase();
    let a = 0, b = 0;
    if (f === "odd") { a = 2; b = 1; }
    else if (f === "even") { a = 2; b = 0; }
    else {
      const m = /^([+-]?\d*)n([+-]\d+)?$|^([+-]?\d+)$/.exec(f);
      if (!m) throw selectorError(text);
      if (m[3] !== undefined) b = Number(m[3]);
      else { a = m[1] === "" || m[1] === "+" ? 1 : m[1] === "-" ? -1 : Number(m[1]); b = Number(m[2] || 0); }
    }
    return { a, b, of: of ? parseList(of) : null };
  }
  function nthMatches({ a, b }, index) {
    return a === 0 ? index === b : (index - b) / a >= 0 && (index - b) % a === 0;
  }
  function pseudoOf(name, arg, text) {
    switch (name) {
      case "not": case "is": case "where": case "matches": case "-webkit-any": case "any":
        return { name: name === "not" ? "not" : "is", list: parseList(arg || "") };
      case "has":
        return { name, list: splitTop(arg || "", ",").map((one) => ({ text: one.trim() })) };
      case "nth-child": case "nth-last-child": case "nth-of-type": case "nth-last-of-type":
        return { name, nth: parseNth(arg || "", text) };
      case "lang": case "dir":
        return { name, arg: (arg || "").trim().replace(/^["']|["']$/g, "") };
      default:
        return { name, arg };
    }
  }
  function elementChildren(n) { return n ? n.childNodes.filter((c) => c.nodeType === 1) : []; }
  function attrMatches(el, { name, op, value, insensitive }) {
    let v = el.getAttribute(name);
    if (v === null) return false;
    if (!op) return true;
    let want = value;
    if (insensitive) { v = v.toLowerCase(); want = want.toLowerCase(); }
    switch (op) {
      case "=": return v === want;
      case "~=": return want !== "" && v.split(/\s+/).includes(want);
      case "|=": return v === want || v.startsWith(want + "-");
      case "^=": return want !== "" && v.startsWith(want);
      case "$=": return want !== "" && v.endsWith(want);
      case "*=": return want !== "" && v.includes(want);
    }
    return false;
  }
  function pseudoMatches(el, p, scope) {
    const parent = el.parentNode;
    const siblings = () => elementChildren(parent);
    switch (p.name) {
      case "not": return !p.list.some((steps) => matchSteps(el, steps, 0, scope));
      case "is": return p.list.some((steps) => matchSteps(el, steps, 0, scope));
      case "has": return p.list.some(({ text }) => {
        const relative = /^[>+~]/.test(text) ? text : "  " + text;
        const op = relative.trim()[0];
        if (op === "+") { const next = siblings()[siblings().indexOf(el) + 1]; return !!next && matches(next, relative.trim().slice(1)); }
        if (op === "~") return siblings().slice(siblings().indexOf(el) + 1).some((s) => matches(s, relative.trim().slice(1)) || !!queryIn(s, relative.trim().slice(1), true, false).length);
        if (op === ">") return elementChildren(el).some((c) => matches(c, relative.trim().slice(1)));
        return queryIn(el, text, true, false).length > 0;
      });
      case "first-child": return siblings()[0] === el;
      case "last-child": { const s = siblings(); return s[s.length - 1] === el; }
      case "only-child": return siblings().length === 1;
      case "first-of-type": return siblings().find((s) => s.localName === el.localName) === el;
      case "last-of-type": { const s = siblings().filter((x) => x.localName === el.localName); return s[s.length - 1] === el; }
      case "only-of-type": return siblings().filter((x) => x.localName === el.localName).length === 1;
      case "nth-child": case "nth-last-child": {
        let s = siblings();
        if (p.nth.of) s = s.filter((x) => p.nth.of.some((steps) => matchSteps(x, steps, 0, scope)));
        const i = s.indexOf(el);
        if (i < 0) return false;
        return nthMatches(p.nth, p.name === "nth-child" ? i + 1 : s.length - i);
      }
      case "nth-of-type": case "nth-last-of-type": {
        const s = siblings().filter((x) => x.localName === el.localName);
        const i = s.indexOf(el);
        return nthMatches(p.nth, p.name === "nth-of-type" ? i + 1 : s.length - i);
      }
      case "empty": return !el.childNodes.some((c) => c.nodeType === 1 || (c.nodeType === 3 && c.data.length));
      case "root": return el === document.documentElement;
      case "scope": return scope ? el === scope : el === document.documentElement;
      case "checked": return !!el.checked || (el.localName === "option" && !!el.selected);
      case "disabled": return el.hasAttribute("disabled") || el.getAttribute("aria-disabled") === "true" && false;
      case "enabled": return /^(button|input|select|textarea|option|fieldset)$/.test(el.localName) && !el.hasAttribute("disabled");
      case "required": return el.hasAttribute("required");
      case "optional": return /^(input|select|textarea)$/.test(el.localName) && !el.hasAttribute("required");
      case "read-only": return el.hasAttribute("readonly") || !/^(input|textarea)$/.test(el.localName) && el.getAttribute("contenteditable") !== "true";
      case "read-write": return !el.hasAttribute("readonly") && (/^(input|textarea)$/.test(el.localName) || el.getAttribute("contenteditable") === "true");
      case "placeholder-shown": return el.hasAttribute("placeholder") && !el.value;
      case "focus": case "focus-visible": return document._active === el;
      case "focus-within": for (let n = document._active; n; n = n.parentNode) if (n === el) return true; return false;
      case "link": case "any-link": return (el.localName === "a" || el.localName === "area") && el.hasAttribute("href");
      case "defined": return true;
      case "indeterminate": return !!el.indeterminate;
      case "lang": { for (let n = el; n && n.nodeType === 1; n = n.parentNode) { const l = n.getAttribute("lang"); if (l !== null) return l === p.arg || l.startsWith(p.arg + "-"); } return false; }
      case "dir": { for (let n = el; n && n.nodeType === 1; n = n.parentNode) { const d = n.getAttribute("dir"); if (d) return d === p.arg; } return p.arg === "ltr"; }
      // A pointer state the DOM side does not track (hover, active, visited,
      // target, open ...): not matched.
      default: return false;
    }
  }
  function compoundMatches(el, c, scope) {
    if (el.nodeType !== 1 || c.never) return false;
    if (c.tag && el.localName.toLowerCase() !== c.tag) return false;
    for (const id of c.ids) if (el.getAttribute("id") !== id) return false;
    if (c.classes.length) {
      const cl = (el.getAttribute("class") || "").split(/\s+/);
      for (const x of c.classes) if (!cl.includes(x)) return false;
    }
    for (const a of c.attrs) if (!attrMatches(el, a)) return false;
    for (const p of c.pseudos) if (!pseudoMatches(el, p, scope)) return false;
    return true;
  }
  // steps: left to right, each with the combinator to the next. `i` counts
  // from the right (0 = the subject).
  function matchSteps(el, steps, i, scope) {
    const at = steps.length - 1 - i;
    if (!compoundMatches(el, steps[at].compound, scope)) return false;
    if (at === 0) return true;
    const comb = steps[at - 1].combinator;
    if (comb === ">") return !!el.parentNode && el.parentNode.nodeType === 1 && matchSteps(el.parentNode, steps, i + 1, scope);
    if (comb === " ") {
      for (let n = el.parentNode; n && n.nodeType === 1; n = n.parentNode) if (matchSteps(n, steps, i + 1, scope)) return true;
      return false;
    }
    const sibs = elementChildren(el.parentNode);
    const k = sibs.indexOf(el);
    if (comb === "+") return k > 0 && matchSteps(sibs[k - 1], steps, i + 1, scope);
    if (comb === "~") { for (let j = k - 1; j >= 0; j--) if (matchSteps(sibs[j], steps, i + 1, scope)) return true; return false; }
    return false;
  }
  function matches(el, selector, scope) {
    return parseList(String(selector)).some((steps) => matchSteps(el, steps, 0, scope));
  }
  function query(root, selector, first) {
    if (root === document) {
      const out = [];
      for (const r of documentRoots(root)) {
        const part = queryIn(r, selector, first, r !== root);
        out.push(...part);
        if (first && out.length) return out.slice(0, 1);
      }
      // The page's `.rsx` made nodes this side has never seen: the
      // document as Blitz holds it answers for them, in tree order.
      const all = fromHost(-1, selector);
      if (!all) return out;
      for (const el of out) if (!all.includes(el)) all.push(el);
      return first ? all.slice(0, 1) : all;
    }
    return queryIn(root, selector, first, false);
  }
  // Matches in Blitz's document (under the node `scope`, or everywhere for
  // -1), as elements; null when Stylo cannot read the selector.
  function fromHost(scope, selector) {
    flush();
    let ids = null;
    try { ids = host.queryAll(scope, String(selector)); } catch (_) { return null; }
    return ids ? ids.map((id) => rustNode(id)) : null;
  }
  // A node the `.rsx` made, seen from here: its attributes, text, value and
  // family are read from the document.
  // A text node the `.rsx` made, seen from here (no node is created).
  function rustText(id, data) {
    // The same object each time, with the document's current text.
    const known = nodeById(id);
    if (known !== undefined) { known._data = String(data); return known; }
    const text = new Node(3, "#text", id);
    Object.setPrototypeOf(text, Text.prototype);
    text._data = String(data);
    return text;
  }
  function rustNode(id) {
    { const known = nodeById(id); if (known !== undefined) return known; }
    const el = adopt(id);
    el._rust = true;
    // Its children are the document's: the `.rsx` puts them there, not
    // this side.
    Object.defineProperty(el, "childNodes", {
      configurable: true,
      get() {
        flush();
        let family = [];
        try { family = JSON.parse(host.familyOf(el._id)); } catch (_) {}
        return family.map((entry) => {
          const child = typeof entry === "number" ? (nodeById(entry) || rustNode(entry)) : rustText(entry[0], entry[1]);
          if (!child.parentNode) child.parentNode = el;
          return child;
        });
      },
      set(_) {},
    });
    return el;
  }
  function queryIn(root, selector, first, self) {
    const out = [];
    if (self && root.nodeType === 1 && matches(root, selector)) {
      out.push(root);
      if (first) return out;
    }
    const walk = (n) => {
      for (const c of n.childNodes) {
        if (c.nodeType === 1) {
          if (matches(c, selector)) {
            out.push(c);
            if (first) return true;
          }
          if (walk(c)) return true;
        }
      }
      return false;
    };
    walk(root);
    return out;
  }
  // Enough HTML for `innerHTML`: tags, quoted or bare attributes, entities,
  // void elements, comments; an unclosed tag closes with its parent.
  const VOID = new Set(["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"]);
  const ENTITIES = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: "\u00a0", copy: "\u00a9", hellip: "\u2026", mdash: "\u2014", ndash: "\u2013" };
  function decode(text) {
    return text.replace(/&(#x[0-9a-f]+|#\d+|\w+);/gi, (m, e) =>
      e[0] === "#" ? String.fromCodePoint(e[1] === "x" || e[1] === "X" ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10)) : ENTITIES[e] ?? m
    );
  }
  function parseHTML(html, root) {
    const stack = [root];
    const re = /<!--[\s\S]*?-->|<\/\s*([\w:-]+)\s*>|<([\w:-]+)((?:\s+[^\s"'>\/=]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+))?)*)\s*(\/?)>|([^<]+|<)/g;
    let m;
    while ((m = re.exec(html))) {
      const top = stack[stack.length - 1];
      if (m[1]) {
        const name = m[1].toLowerCase();
        for (let i = stack.length - 1; i > 0; i--) if (stack[i].localName.toLowerCase() === name) { stack.length = i; break; }
      } else if (m[2]) {
        const tag = m[2];
        const inSvg = tag.toLowerCase() === "svg" || (top.namespaceURI === SVG_NS && top.localName !== "foreignObject");
        const el = inSvg ? document.createElementNS(SVG_NS, tag) : document.createElement(tag);
        const attrRe = /([^\s"'>\/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g;
        let a;
        while ((a = attrRe.exec(m[3] || ""))) el.setAttribute(a[1], decode(a[2] ?? a[3] ?? a[4] ?? ""));
        top.appendChild(el);
        if (!m[4] && !VOID.has(tag.toLowerCase())) stack.push(el);
      } else if (m[5]) {
        top.appendChild(document.createTextNode(decode(m[5])));
      }
    }
  }

  function serialize(n) {
    if (n.nodeType === 3) return n.data.replace(/&/g, "&amp;").replace(/</g, "&lt;");
    if (n.nodeType !== 1) return "";
    // A node the `.rsx` made keeps its attributes in the document.
    const pairs = n._rust && n._attrs.size === 0
      ? (host.attrNames(n._id) || []).map((k) => [k, String(host.attr(n._id, k) ?? "")])
      : Array.from(n._attrs);
    const attrs = pairs.map(([k, v]) => " " + k + '="' + v.replace(/"/g, "&quot;") + '"').join("");
    return "<" + n.localName + attrs + ">" + n.childNodes.map(serialize).join("") + "</" + n.localName + ">";
  }

  // --------------------------------------------------------------- document
  class Document extends Node {
    get timeline() { return timeline; }
    getAnimations() { return animationsOf(null); }
    constructor() {
      super(9, "#document", 0);
      this._active = null;
      this.readyState = "complete";
      this.visibilityState = "visible";
      this.hidden = false;
      this.cookie = "";
      this.title = "";
      this.fonts = { ready: Promise.resolve(), add() {}, check() { return true; }, load() { return Promise.resolve([]); } };
    }
    createElement(tag) { return makeElement(tag, HTML_NS); }
    createElementNS(ns, tag) { return makeElement(tag, ns === SVG_NS ? SVG_NS : HTML_NS); }
    createTextNode(data) { return new Text(data); }
    createComment(data) { return new Comment(data); }
    createDocumentFragment() { return new DocumentFragment(); }
    createEvent() { return new Event(""); }
    createRange() { return new Range(); }
    caretPositionFromPoint(x, y) {
      const at = pointAt(x, y);
      return at && { offsetNode: at[0], offset: at[1], getClientRect: () => new Range()._at(at[0], at[1]).getBoundingClientRect() };
    }
    caretRangeFromPoint(x, y) {
      const at = pointAt(x, y);
      return at && new Range()._at(at[0], at[1]);
    }
    createTreeWalker(root, whatToShow, filter) { return new TreeWalker(root, whatToShow, filter); }
    createNodeIterator(root, whatToShow, filter) { return new NodeIterator(root, whatToShow, filter); }
    // By the id itself, not a selector: React's and Radix's ids (`:r1:`)
    // are not valid in one.
    getElementById(id) {
      id = String(id);
      let found = null;
      const walk = (n) => {
        for (const c of n.childNodes) {
          if (c.nodeType !== 1) continue;
          if (c.getAttribute("id") === id) { found = c; return true; }
          if (walk(c)) return true;
        }
        return false;
      };
      for (const r of documentRoots(this)) {
        if (r !== this && r.nodeType === 1 && r.getAttribute("id") === id) return r;
        if (walk(r)) break;
      }
      return found;
    }
    querySelector(s) { return query(this, s, true)[0] || null; }
    querySelectorAll(s) { return query(this, s, false); }
    getElementsByTagName(t) { return query(this, t, false); }
    getElementsByClassName(c) { return query(this, "." + c, false); }
    get activeElement() { return this._active || this.body; }
    get defaultView() { return g; }
    get scrollingElement() { return this.documentElement; }
    getSelection() { return selection; }
    elementFromPoint(x, y) { return elementsAt(x, y)[0] || null; }
    elementsFromPoint(x, y) { return elementsAt(x, y); }
    hasFocus() { return true; }
    execCommand() { return false; }
    queryCommandSupported() { return false; }
  }
  const document = new Document();
  // The page's own html/head/body: real Blitz nodes the host names by tag.
  document.documentElement = adopt(host.find("html"), "html");
  document.head = adopt(host.find("head"), "head");
  document.body = adopt(host.find("body"), "body");
  for (const page of [document.documentElement, document.head, document.body]) page._page = true;
  document.childNodes.push(document.documentElement);
  document.documentElement.parentNode = document;
  for (const part of [document.head, document.body]) {
    document.documentElement.childNodes.push(part);
    part.parentNode = document.documentElement;
  }

  // A node the rustx runtime made (a container React gets), seen from here.
  function adopt(id, tag) {
    { const known = nodeById(id); if (known !== undefined) return known; }
    const el = makeElement(tag || host.tag(id) || "div", HTML_NS, id);
    el._adopted = true;
    adoptedRoots.add(el);
    // A <video> the application wrote: loaded at the next frame.
    if (el instanceof htmlClasses.Media) { mediaElements.add(el); host.wake(0); }
    return el;
  }
  // Containers the runtime handed to React have no parent here (their
  // ancestors are the runtime's), so a search from the document visits them
  // as well: `document.getElementById` must find what React rendered.
  function documentRoots(doc) {
    const roots = [doc];
    for (const el of adoptedRoots) {
      // A node the `.rsx` made is found in Blitz's document (`fromHost`),
      // where it is only while it is on screen: searched from here, one
      // the page had read once stayed findable after it was taken away.
      if (el._rust) continue;
      let top = el;
      while (top.parentNode) top = top.parentNode;
      if (top !== doc && !roots.includes(top)) roots.push(top);
    }
    return roots;
  }

  function setActive(el) {
    const old = document._active;
    if (old === el) return;
    document._active = el;
    if (old) {
      old.dispatchEvent(new FocusEvent("blur", { relatedTarget: el }));
      old.dispatchEvent(new FocusEvent("focusout", { bubbles: true, relatedTarget: el }));
    }
    if (el) {
      el.dispatchEvent(new FocusEvent("focus", { relatedTarget: old }));
      el.dispatchEvent(new FocusEvent("focusin", { bubbles: true, relatedTarget: old }));
    }
  }

  // Sizes observed are read again after each frame's layout; a change calls
  // back, as a browser does between layout and paint.
  const resizeObservers = new Set();
  class ResizeObserver {
    constructor(cb) {
      this.cb = cb;
      this.targets = new Map();
    }
    observe(el) {
      this.targets.set(el, null);
      resizeObservers.add(this);
      host.wake(0);
    }
    // An observer watching nothing is not kept by the window: a browser
    // collects it, and its callback with what it holds. Radix's `useSize`
    // unobserves and never disconnects.
    unobserve(el) {
      this.targets.delete(el);
      if (!this.targets.size) resizeObservers.delete(this);
    }
    disconnect() {
      this.targets.clear();
      resizeObservers.delete(this);
    }
    _check() {
      const entries = [];
      for (const [el, last] of this.targets) {
        if (!el.isConnected) continue;
        const r = boxOf(el);
        if (last && last.width === r.width && last.height === r.height) continue;
        this.targets.set(el, { width: r.width, height: r.height });
        const box = [{ inlineSize: r.width, blockSize: r.height }];
        entries.push({ target: el, contentRect: r, borderBoxSize: box, contentBoxSize: box, devicePixelContentBoxSize: box });
      }
      if (entries.length) {
        try { this.cb(entries, this); } catch (e) { reportError(e); }
      }
    }
  }
  // Visibility against the window, read after each frame's layout like sizes.
  const intersectionObservers = new Set();
  class IntersectionObserver {
    constructor(cb, options) {
      this.cb = cb;
      this.targets = new Map();
      const t = options && options.threshold;
      this.thresholds = Array.isArray(t) ? t : [t || 0];
      this.root = (options && options.root) || null;
      this.rootMargin = (options && options.rootMargin) || "0px";
    }
    observe(el) {
      this.targets.set(el, null);
      intersectionObservers.add(this);
      host.wake(0);
    }
    unobserve(el) {
      this.targets.delete(el);
      if (!this.targets.size) intersectionObservers.delete(this);
    }
    disconnect() {
      this.targets.clear();
      intersectionObservers.delete(this);
    }
    takeRecords() {
      return [];
    }
    _check() {
      const entries = [];
      const [vw, vh] = host.viewport();
      // `root` may be an element, the document, or nothing (the window).
      const rootBounds = this.root && typeof this.root.getBoundingClientRect === "function" ? boxOf(this.root) : { x: 0, y: 0, left: 0, top: 0, width: vw, height: vh, right: vw, bottom: vh };
      for (const [el, last] of this.targets) {
        if (!el.isConnected) continue;
        const r = boxOf(el);
        const w = Math.max(0, Math.min(r.right, rootBounds.right) - Math.max(r.left, rootBounds.left));
        const h = Math.max(0, Math.min(r.bottom, rootBounds.bottom) - Math.max(r.top, rootBounds.top));
        const area = r.width * r.height;
        const ratio = area > 0 ? (w * h) / area : w > 0 || h > 0 ? 1 : 0;
        const isIntersecting = ratio > 0 || (area === 0 && r.left <= rootBounds.right && r.top <= rootBounds.bottom && r.right >= rootBounds.left && r.bottom >= rootBounds.top);
        const band = this.thresholds.filter((t) => ratio >= t).length;
        if (last && last.band === band && last.isIntersecting === isIntersecting) continue;
        this.targets.set(el, { band, isIntersecting });
        const intersectionRect = { x: Math.max(r.left, rootBounds.left), y: Math.max(r.top, rootBounds.top), width: w, height: h };
        entries.push({ target: el, isIntersecting, intersectionRatio: ratio, boundingClientRect: r, intersectionRect, rootBounds, time: performance.now() });
      }
      if (entries.length) {
        try { this.cb(entries, this); } catch (e) { reportError(e); }
      }
    }
  }
  // Every observed box is measured with one layout (host.rects), not one
  // each: observers run every frame an animation or a change asks for.
  let measured = null;
  function checkResizes() {
    if (!resizeObservers.size && !intersectionObservers.size) return;
    flush();
    const els = [];
    for (const o of resizeObservers) for (const el of o.targets.keys()) if (el.isConnected && el._id !== undefined) els.push(el);
    for (const o of intersectionObservers) {
      if (o.root && o.root._id !== undefined) els.push(o.root);
      for (const el of o.targets.keys()) if (el.isConnected && el._id !== undefined) els.push(el);
    }
    const flat = els.length ? host.rects(els.map((el) => el._id)) : [];
    measured = new Map();
    els.forEach((el, i) => measured.set(el, new DOMRect(flat[i * 4], flat[i * 4 + 1], flat[i * 4 + 2], flat[i * 4 + 3])));
    try {
      for (const o of Array.from(resizeObservers)) o._check();
      for (const o of Array.from(intersectionObservers)) o._check();
    } finally {
      measured = null;
    }
  }
  const boxOf = (el) => (measured && measured.get(el)) || el.getBoundingClientRect();

  // `fetch` of the application's own files and of `data:` URLs; anything on
  // the network goes through a Rust command instead.
  // `el.scrollTo(x, y)` or `el.scrollTo({ left, top, behavior })`; id -1 is the viewport.
  function scrollCall(id, a, b, by) {
    flush();
    let x, y, smooth = false;
    if (typeof a === "object" && a) {
      const m = by ? [0, 0] : JSON.parse(host.metrics(id));
      x = a.left != null ? +a.left : m[0];
      y = a.top != null ? +a.top : m[1];
      smooth = a.behavior === "smooth";
    } else { x = +a || 0; y = +b || 0; }
    host.scroll(id, x, y, by, smooth);
  }

  // What a browser's console shows: `%s`/`%d`/`%o` filled in, an error with
  // its name, message and stack (QuickJS's stack has no message line).
  function consoleValue(x) {
    if (x instanceof Error) return `${x.name}: ${x.message}${x.stack ? "\n" + x.stack : ""}`;
    if (typeof x === "string") return x;
    if (x && typeof x === "object") {
      try { return JSON.stringify(x, (k, v) => (typeof v === "function" ? `[Function ${v.name || ""}]` : v && v._id !== undefined && v.nodeName ? `<${v.nodeName.toLowerCase()}>` : v)); } catch (_) { return String(x); }
    }
    return String(x);
  }
  function consoleText(args) {
    const a = args.slice();
    let out = "";
    if (typeof a[0] === "string" && /%[sdifoOc]/.test(a[0])) {
      out = a.shift().replace(/%[sdifoOc]/g, (m) => (a.length ? (m === "%c" ? (a.shift(), "") : consoleValue(a.shift())) : m));
    } else if (a.length) {
      out = consoleValue(a.shift());
    }
    for (const x of a) out += " " + consoleValue(x);
    return out;
  }

  class Headers {
    constructor(init) {
      this.map = new Map();
      if (init) for (const [k, v] of init instanceof Headers ? init.map : Array.isArray(init) ? init : Object.entries(init)) this.map.set(String(k).toLowerCase(), String(v));
    }
    get(k) { return this.map.get(String(k).toLowerCase()) ?? null; }
    has(k) { return this.map.has(String(k).toLowerCase()); }
    set(k, v) { this.map.set(String(k).toLowerCase(), String(v)); }
    append(k, v) { this.set(k, this.has(k) ? this.get(k) + ", " + v : v); }
    delete(k) { this.map.delete(String(k).toLowerCase()); }
    forEach(f) { this.map.forEach((v, k) => f(v, k, this)); }
    entries() { return this.map.entries(); }
    keys() { return this.map.keys(); }
    values() { return this.map.values(); }
    [Symbol.iterator]() { return this.map.entries(); }
  }
  class Response {
    constructor(body, init) {
      init = init || {};
      this._body = body instanceof ArrayBuffer ? body : new TextEncoder().encode(body == null ? "" : String(body)).buffer;
      this.status = init.status ?? 200;
      this.statusText = init.statusText ?? "";
      this.ok = this.status >= 200 && this.status < 300;
      this.headers = new Headers(init.headers);
      this.url = init.url || "";
      this.type = "basic";
      this.redirected = false;
      this.bodyUsed = false;
    }
    _take() {
      if (this.bodyUsed) return Promise.reject(new TypeError("body already used"));
      this.bodyUsed = true;
      return Promise.resolve(this._body);
    }
    arrayBuffer() { return this._take(); }
    text() { return this._take().then((b) => new TextDecoder().decode(b)); }
    json() { return this.text().then(JSON.parse); }
    blob() { return this._take().then((b) => new Blob([b], { type: this.headers.get("content-type") || "" })); }
    clone() { return new Response(this._body.slice(0), { status: this.status, statusText: this.statusText, headers: this.headers, url: this.url }); }
  }
  // What three.js's FileLoader and other loaders build before they fetch.
  class Request {
    constructor(input, init) {
      init = init || {};
      const from = input instanceof Request ? input : null;
      this.url = from ? from.url : String(input);
      this.method = String(init.method || (from && from.method) || "GET").toUpperCase();
      this.headers = new Headers(init.headers || (from && from.headers));
      this.credentials = init.credentials || (from && from.credentials) || "same-origin";
      this.mode = init.mode || "cors";
      this.cache = init.cache || "default";
      this.signal = init.signal || (from && from.signal) || null;
    }
    clone() { return new Request(this); }
  }
  function fetch(input, init) {
    const url = String(input && input.url ? input.url : input);
    const method = ((init && init.method) || (input instanceof Request && input.method) || "GET").toUpperCase();
    if (method !== "GET" && method !== "HEAD") return Promise.reject(new TypeError("fetch: only GET in the native window; use a Rust command"));
    // A blob the page named (URL.createObjectURL): its own bytes.
    if (url.startsWith("blob:")) {
      const blob = blobURLs.get(url);
      if (!blob) return Promise.reject(new TypeError("fetch: " + url + ": no such blob (revoked?)"));
      return Promise.resolve(new Response(method === "HEAD" ? new ArrayBuffer(0) : blob._bytes.slice(0), { status: 200, headers: { "content-type": blob.type || "" }, url }));
    }
    const got = host.fetch(url);
    if (got.status === 0) return Promise.reject(new TypeError("fetch: " + url + ": no network in the native window; use a Rust command"));
    return Promise.resolve(new Response(method === "HEAD" ? new ArrayBuffer(0) : got.body, { status: got.status, headers: { "content-type": got.mime }, url }));
  }

  // ------------------------------------------------------ traversal (DOM §6)
  const NodeFilter = {
    FILTER_ACCEPT: 1, FILTER_REJECT: 2, FILTER_SKIP: 3,
    SHOW_ALL: 0xffffffff, SHOW_ELEMENT: 0x1, SHOW_ATTRIBUTE: 0x2, SHOW_TEXT: 0x4, SHOW_CDATA_SECTION: 0x8,
    SHOW_PROCESSING_INSTRUCTION: 0x40, SHOW_COMMENT: 0x80, SHOW_DOCUMENT: 0x100, SHOW_DOCUMENT_TYPE: 0x200, SHOW_DOCUMENT_FRAGMENT: 0x400,
  };
  function acceptNode(walker, node) {
    if (!((1 << (node.nodeType - 1)) & walker.whatToShow)) return NodeFilter.FILTER_SKIP;
    const f = walker.filter;
    if (!f) return NodeFilter.FILTER_ACCEPT;
    return typeof f === "function" ? f(node) : f.acceptNode(node);
  }
  class TreeWalker {
    constructor(root, whatToShow, filter) {
      this.root = root;
      this.whatToShow = whatToShow === undefined ? NodeFilter.SHOW_ALL : whatToShow >>> 0;
      this.filter = filter || null;
      this.currentNode = root;
    }
    parentNode() {
      let n = this.currentNode;
      while (n && n !== this.root) {
        n = n.parentNode;
        if (n && acceptNode(this, n) === NodeFilter.FILTER_ACCEPT) return (this.currentNode = n);
      }
      return null;
    }
    _children(first) {
      let n = first ? this.currentNode.firstChild : this.currentNode.lastChild;
      while (n) {
        const r = acceptNode(this, n);
        if (r === NodeFilter.FILTER_ACCEPT) return (this.currentNode = n);
        if (r === NodeFilter.FILTER_SKIP) {
          const c = first ? n.firstChild : n.lastChild;
          if (c) { n = c; continue; }
        }
        while (n) {
          const sib = first ? n.nextSibling : n.previousSibling;
          if (sib) { n = sib; break; }
          const p = n.parentNode;
          if (!p || p === this.root || p === this.currentNode) return null;
          n = p;
        }
      }
      return null;
    }
    firstChild() { return this._children(true); }
    lastChild() { return this._children(false); }
    _siblings(next) {
      let node = this.currentNode;
      if (node === this.root) return null;
      for (;;) {
        let sib = next ? node.nextSibling : node.previousSibling;
        while (sib) {
          node = sib;
          const r = acceptNode(this, node);
          if (r === NodeFilter.FILTER_ACCEPT) return (this.currentNode = node);
          sib = next ? node.firstChild : node.lastChild;
          if (r === NodeFilter.FILTER_REJECT || !sib) sib = next ? node.nextSibling : node.previousSibling;
        }
        node = node.parentNode;
        if (!node || node === this.root) return null;
        if (acceptNode(this, node) === NodeFilter.FILTER_ACCEPT) return null;
      }
    }
    nextSibling() { return this._siblings(true); }
    previousSibling() { return this._siblings(false); }
    nextNode() {
      let node = this.currentNode;
      let r = NodeFilter.FILTER_ACCEPT;
      for (;;) {
        while (r !== NodeFilter.FILTER_REJECT && node.firstChild) {
          node = node.firstChild;
          r = acceptNode(this, node);
          if (r === NodeFilter.FILTER_ACCEPT) return (this.currentNode = node);
        }
        let sib = null, tmp = node;
        while (tmp) {
          if (tmp === this.root) return null;
          sib = tmp.nextSibling;
          if (sib) break;
          tmp = tmp.parentNode;
        }
        if (!sib) return null;
        node = sib;
        r = acceptNode(this, node);
        if (r === NodeFilter.FILTER_ACCEPT) return (this.currentNode = node);
      }
    }
    previousNode() {
      let node = this.currentNode;
      while (node !== this.root) {
        let sib = node.previousSibling;
        while (sib) {
          node = sib;
          let r = acceptNode(this, node);
          while (r !== NodeFilter.FILTER_REJECT && node.lastChild) {
            node = node.lastChild;
            r = acceptNode(this, node);
          }
          if (r === NodeFilter.FILTER_ACCEPT) return (this.currentNode = node);
          sib = node.previousSibling;
        }
        if (node === this.root || !node.parentNode) return null;
        node = node.parentNode;
        if (acceptNode(this, node) === NodeFilter.FILTER_ACCEPT) return (this.currentNode = node);
      }
      return null;
    }
  }
  class NodeIterator {
    constructor(root, whatToShow, filter) {
      this._walker = new TreeWalker(root, whatToShow, filter);
      this.root = root;
      this.referenceNode = root;
      this._started = false;
    }
    get whatToShow() { return this._walker.whatToShow; }
    get filter() { return this._walker.filter; }
    nextNode() {
      if (!this._started) {
        this._started = true;
        if (acceptNode(this._walker, this.root) === NodeFilter.FILTER_ACCEPT) return (this.referenceNode = this.root);
      }
      const n = this._walker.nextNode();
      if (n) this.referenceNode = n;
      return n;
    }
    previousNode() {
      const n = this._walker.previousNode();
      if (n) this.referenceNode = n;
      return n;
    }
    detach() {}
  }

  // -------------------------------------------- mutations, ranges, editing
  // MutationObserver: what the page's own DOM calls did, delivered after
  // the script that did it, as a browser delivers it. ProseMirror reads
  // the text typed into a `contenteditable` from these records.
  class MutationObserver {
    constructor(callback) { this._callback = callback; this._targets = []; this._records = []; }
    observe(target, init = {}) {
      const options = {
        childList: !!init.childList,
        attributes: init.attributes ?? (!!init.attributeOldValue || !!init.attributeFilter),
        characterData: init.characterData ?? !!init.characterDataOldValue,
        subtree: !!init.subtree,
        attributeOldValue: !!init.attributeOldValue,
        characterDataOldValue: !!init.characterDataOldValue,
        attributeFilter: init.attributeFilter ? Array.from(init.attributeFilter) : null,
      };
      this._targets = this._targets.filter(([t]) => t !== target);
      this._targets.push([target, options]);
      observing.add(this);
    }
    disconnect() { this._targets = []; this._records = []; observing.delete(this); }
    takeRecords() { const records = this._records; this._records = []; return records; }
  }
  let deliveryQueued = false;
  function deliverMutations() {
    deliveryQueued = false;
    for (const observer of Array.from(observing)) {
      const records = observer.takeRecords();
      if (records.length) try { observer._callback(records, observer); } catch (e) { reportError(e); }
    }
  }
  function mutated(type, target, { added = [], removed = [], prev = null, next = null, name = null, old = null }) {
    // The caret drawn on the page is the window's, not the document's.
    if (target._internal || added[0]?._internal || removed[0]?._internal) return;
    for (const observer of observing) {
      for (const [watched, o] of observer._targets) {
        if (watched !== target && !(o.subtree && watched.contains(target))) continue;
        if (type === "childList" ? !o.childList : type === "attributes" ? !o.attributes || (o.attributeFilter && !o.attributeFilter.includes(name)) : !o.characterData) continue;
        const keepOld = type === "attributes" ? o.attributeOldValue : type === "characterData" ? o.characterDataOldValue : false;
        observer._records.push({ type, target, addedNodes: added, removedNodes: removed, previousSibling: prev, nextSibling: next, attributeName: name, attributeNamespace: null, oldValue: keepOld ? old : null });
        if (!deliveryQueued) { deliveryQueued = true; Promise.resolve().then(deliverMutations); }
        break;
      }
    }
  }

  // A boundary point: a node and an offset in it (UTF-16 units in text, a
  // child index in an element).
  const isData = (n) => n.nodeType === 3 || n.nodeType === 8;
  const indexIn = (n) => (n.parentNode ? n.parentNode.childNodes.indexOf(n) : 0);
  const lengthOf = (n) => (isData(n) ? n._data.length : n.childNodes.length);
  // -1, 0 or 1: where (a, ao) is against (b, bo) in the document.
  function comparePoints(a, ao, b, bo) {
    if (a === b) return ao === bo ? 0 : ao < bo ? -1 : 1;
    for (let c = b; c.parentNode; c = c.parentNode) if (c.parentNode === a) return indexIn(c) < ao ? 1 : -1;
    for (let c = a; c.parentNode; c = c.parentNode) if (c.parentNode === b) return indexIn(c) < bo ? -1 : 1;
    return a.compareDocumentPosition(b) & 4 ? -1 : 1;
  }
  // The caret's box at a point, `[x, y, height]`, read from the layout.
  function caretBox(node, offset) {
    if (!node) return null;
    flush();
    if (node.nodeType === 3) {
      const box = host.caretRect(node._id, offset);
      if (box.length) return box;
    } else if (node.nodeType === 1) {
      const after = node.childNodes[offset], before = node.childNodes[offset - 1];
      if (after && after.nodeType === 3) return caretBox(after, 0);
      if (before && before.nodeType === 3) return caretBox(before, before._data.length);
      if (after && after.nodeType === 1 && after.localName !== "br") return caretBox(after, 0);
      if (before && before.nodeType === 1 && before.localName !== "br") return caretBox(before, lengthOf(before));
      const box = host.caretRect(node._id, 0);
      if (box.length) return box;
    }
    const element = node.nodeType === 1 ? node : node.parentNode;
    if (!element || !element.getBoundingClientRect) return null;
    const r = element.getBoundingClientRect();
    return [r.left, r.top, Math.min(r.height, 20) || 16];
  }
  // The text position under a point, as the page's nodes.
  function pointAt(x, y) {
    flush();
    const at = host.caretAt(x, y);
    const node = at.length && nodeById(at[0]);
    return node ? [node, at[1]] : null;
  }

  class Range {
    constructor() { this.startContainer = this.endContainer = document; this.startOffset = this.endOffset = 0; }
    _at(node, offset) { this.startContainer = this.endContainer = node; this.startOffset = this.endOffset = offset; return this; }
    get collapsed() { return this.startContainer === this.endContainer && this.startOffset === this.endOffset; }
    get commonAncestorContainer() {
      let n = this.startContainer;
      while (n && !n.contains(this.endContainer)) n = n.parentNode;
      return n || document;
    }
    setStart(node, offset) {
      this.startContainer = node; this.startOffset = offset;
      if (comparePoints(node, offset, this.endContainer, this.endOffset) > 0 || this.endContainer === document) this.collapse(true);
    }
    setEnd(node, offset) {
      this.endContainer = node; this.endOffset = offset;
      if (comparePoints(this.startContainer, this.startOffset, node, offset) > 0 || this.startContainer === document) this.collapse(false);
    }
    setStartBefore(n) { this.setStart(n.parentNode, indexIn(n)); }
    setStartAfter(n) { this.setStart(n.parentNode, indexIn(n) + 1); }
    setEndBefore(n) { this.setEnd(n.parentNode, indexIn(n)); }
    setEndAfter(n) { this.setEnd(n.parentNode, indexIn(n) + 1); }
    selectNode(n) { this.setStartBefore(n); this.setEnd(n.parentNode, indexIn(n) + 1); }
    selectNodeContents(n) { this._at(n, 0); this.endOffset = lengthOf(n); }
    collapse(toStart) {
      if (toStart) { this.endContainer = this.startContainer; this.endOffset = this.startOffset; }
      else { this.startContainer = this.endContainer; this.startOffset = this.endOffset; }
    }
    cloneRange() {
      const r = new Range();
      r.startContainer = this.startContainer; r.startOffset = this.startOffset;
      r.endContainer = this.endContainer; r.endOffset = this.endOffset;
      return r;
    }
    compareBoundaryPoints(how, other) {
      const [a, ao] = how === 0 || how === 3 ? [this.startContainer, this.startOffset] : [this.endContainer, this.endOffset];
      const [b, bo] = how === 0 || how === 1 ? [other.startContainer, other.startOffset] : [other.endContainer, other.endOffset];
      return comparePoints(a, ao, b, bo);
    }
    comparePoint(node, offset) {
      if (comparePoints(node, offset, this.startContainer, this.startOffset) < 0) return -1;
      return comparePoints(node, offset, this.endContainer, this.endOffset) > 0 ? 1 : 0;
    }
    isPointInRange(node, offset) { return this.comparePoint(node, offset) === 0; }
    intersectsNode(n) {
      const parent = n.parentNode;
      if (!parent) return true;
      const i = indexIn(n);
      return comparePoints(parent, i, this.endContainer, this.endOffset) < 0 && comparePoints(parent, i + 1, this.startContainer, this.startOffset) > 0;
    }
    // The text nodes the range covers, with the part of each it covers.
    _texts() {
      const out = [];
      const walk = (n) => {
        if (n.nodeType === 3) {
          const from = n === this.startContainer ? this.startOffset : 0;
          const to = n === this.endContainer ? this.endOffset : n._data.length;
          if (comparePoints(n, to, this.startContainer, this.startOffset) >= 0 && comparePoints(n, from, this.endContainer, this.endOffset) <= 0 && from <= to) out.push([n, from, to]);
          return;
        }
        for (const c of n.childNodes) walk(c);
      };
      walk(this.commonAncestorContainer);
      return out;
    }
    toString() { return this._texts().map(([n, from, to]) => n._data.slice(from, to)).join(""); }
    deleteContents() {
      if (this.collapsed) return;
      const { startContainer: sc, startOffset: so, endContainer: ec, endOffset: eo } = this;
      if (sc === ec && isData(sc)) { sc.deleteData(so, eo - so); this.collapse(true); return; }
      // Whole nodes between the ends go; the ends keep their outer part.
      const doomed = [];
      const walk = (n) => {
        for (const c of n.childNodes.slice()) {
          if (this.intersectsNode(c) && !c.contains(sc) && !c.contains(ec)) doomed.push(c);
          else if (this.intersectsNode(c)) walk(c);
        }
      };
      walk(this.commonAncestorContainer);
      if (isData(sc)) sc.deleteData(so, sc._data.length - so);
      if (isData(ec)) ec.deleteData(0, eo);
      for (const n of doomed) n.remove();
      this.collapse(true);
    }
    insertNode(n) {
      const { startContainer: sc, startOffset: so } = this;
      if (sc.nodeType === 3) {
        const rest = sc.splitText(so);
        sc.parentNode.insertBefore(n, rest);
      } else sc.insertBefore(n, sc.childNodes[so] || null);
    }
    getClientRects() {
      if (this.collapsed) {
        const box = caretBox(this.startContainer, this.startOffset);
        return box ? [new DOMRect(box[0], box[1], 0, box[2])] : [];
      }
      // One box from the start to the end, line by line read from the ends.
      const a = caretBox(this.startContainer, this.startOffset), b = caretBox(this.endContainer, this.endOffset);
      if (!a || !b) return [];
      if (Math.abs(a[1] - b[1]) < 1) return [new DOMRect(Math.min(a[0], b[0]), a[1], Math.abs(b[0] - a[0]), a[2])];
      const root = this.commonAncestorContainer.nodeType === 1 ? this.commonAncestorContainer : this.commonAncestorContainer.parentNode;
      const box = root.getBoundingClientRect();
      return [new DOMRect(a[0], a[1], box.right - a[0], a[2]), new DOMRect(box.left, b[1], b[0] - box.left, b[2])];
    }
    getBoundingClientRect() {
      const rects = this.getClientRects();
      if (!rects.length) return new DOMRect(0, 0, 0, 0);
      const left = Math.min(...rects.map((r) => r.left)), top = Math.min(...rects.map((r) => r.top));
      return new DOMRect(left, top, Math.max(...rects.map((r) => r.right)) - left, Math.max(...rects.map((r) => r.bottom)) - top);
    }
    detach() {}
  }
  Range.START_TO_START = 0; Range.START_TO_END = 1; Range.END_TO_END = 2; Range.END_TO_START = 3;

  // The nearest element that makes its content editable, or null.
  function editingHost(n) {
    for (; n; n = n.parentNode) {
      if (n.nodeType !== 1) continue;
      const v = n.getAttribute("contenteditable");
      if (v === "false") return null;
      if (v !== null) return n;
    }
    return null;
  }

  class Selection {
    constructor() { this._a = null; this._ao = 0; this._f = null; this._fo = 0; }
    get anchorNode() { return this._a; }
    get anchorOffset() { return this._ao; }
    get focusNode() { return this._f; }
    get focusOffset() { return this._fo; }
    get rangeCount() { return this._a ? 1 : 0; }
    get isCollapsed() { return this._a === this._f && this._ao === this._fo; }
    get type() { return !this._a ? "None" : this.isCollapsed ? "Caret" : "Range"; }
    get direction() { return !this._a || this.isCollapsed ? "none" : comparePoints(this._a, this._ao, this._f, this._fo) < 0 ? "forward" : "backward"; }
    getRangeAt(index) {
      if (!this._a || index !== 0) throw new DOMException("IndexSizeError: no range at " + index);
      const r = new Range()._at(this._a, this._ao);
      if (comparePoints(this._a, this._ao, this._f, this._fo) <= 0) { r.endContainer = this._f; r.endOffset = this._fo; }
      else { r.startContainer = this._f; r.startOffset = this._fo; }
      return r;
    }
    addRange(r) { this._set(r.startContainer, r.startOffset, r.endContainer, r.endOffset); }
    removeRange() { this.removeAllRanges(); }
    removeAllRanges() { this._set(null, 0, null, 0); }
    empty() { this.removeAllRanges(); }
    collapse(node, offset = 0) { if (node) this._set(node, offset, node, offset); else this.removeAllRanges(); }
    setPosition(node, offset = 0) { this.collapse(node, offset); }
    collapseToStart() { const r = this.getRangeAt(0); this.collapse(r.startContainer, r.startOffset); }
    collapseToEnd() { const r = this.getRangeAt(0); this.collapse(r.endContainer, r.endOffset); }
    extend(node, offset = 0) {
      if (!this._a) throw new DOMException("InvalidStateError: no selection to extend");
      this._set(this._a, this._ao, node, offset);
    }
    setBaseAndExtent(a, ao, f, fo) { this._set(a, ao, f, fo); }
    selectAllChildren(n) { this._set(n, 0, n, n.childNodes.length); }
    containsNode(n, partly) {
      if (!this._a) return false;
      const r = this.getRangeAt(0);
      if (partly) return r.intersectsNode(n);
      return n.parentNode && comparePoints(n.parentNode, indexIn(n), r.startContainer, r.startOffset) >= 0 && comparePoints(n.parentNode, indexIn(n) + 1, r.endContainer, r.endOffset) <= 0;
    }
    deleteFromDocument() { if (this._a) { const r = this.getRangeAt(0); r.deleteContents(); this.collapse(r.startContainer, r.startOffset); } }
    toString() { return this._a ? this.getRangeAt(0).toString() : ""; }
    // `modify("move" | "extend", "forward" | "backward", granularity)`.
    modify(alter, direction, granularity) {
      if (!this._f) return;
      const to = moved(this._f, this._fo, direction === "forward" || direction === "right", granularity);
      if (!to) return;
      if (alter === "extend") this._set(this._a, this._ao, to[0], to[1]);
      else this.collapse(to[0], to[1]);
    }
    _set(a, ao, f, fo) {
      if (a === this._a && ao === this._ao && f === this._f && fo === this._fo) return;
      this._a = a; this._ao = ao; this._f = f; this._fo = fo;
      selectionMoved();
    }
  }
  const selection = new Selection();

  // After the selection moved: `selectionchange` once, then the caret and
  // the highlight drawn where it now is.
  let changeQueued = false;
  function selectionMoved() {
    caretDirty = true;
    if (changeQueued) return;
    changeQueued = true;
    addTimer(() => { changeQueued = false; document.dispatchEvent(new Event("selectionchange")); }, 0, [], false);
  }

  // The text nodes of an editing host, in order.
  function textsOf(root) {
    const out = [];
    const walk = (n) => { for (const c of n.childNodes) { if (c.nodeType === 3) out.push(c); else if (c.nodeType === 1) walk(c); } };
    walk(root);
    return out;
  }
  // The block a text node belongs to: moving out of it is a step of its own.
  function blockOf(n) {
    for (let p = n.parentNode; p; p = p.parentNode) if (p.nodeType === 1 && /^(p|div|li|h[1-6]|pre|blockquote|td|th|dd|dt|section|article|ul|ol)$/.test(p.localName)) return p;
    return null;
  }
  // A text position a step away: a character, a word, a line, a line's end.
  function moved(node, offset, forward, granularity) {
    const root = editingHost(node);
    if (!root) return null;
    if (granularity === "line" || granularity === "lineboundary") {
      const box = caretBox(node, offset);
      if (!box) return null;
      const r = root.getBoundingClientRect();
      const [x, y] = granularity === "line"
        ? [box[0] + 1, forward ? box[1] + box[2] * 1.5 : box[1] - box[2] * 0.5]
        : [forward ? r.right - 1 : r.left + 1, box[1] + box[2] / 2];
      const at = pointAt(x, y);
      if (at && root.contains(at[0])) return at;
      const texts = textsOf(root);
      if (!texts.length) return null;
      return forward ? [texts[texts.length - 1], texts[texts.length - 1]._data.length] : [texts[0], 0];
    }
    // From an element position to the text position it stands for.
    if (node.nodeType !== 3) {
      const texts = textsOf(root);
      const after = texts.find((t) => comparePoints(t, 0, node, offset) >= 0);
      if (after) [node, offset] = [after, 0];
      else if (texts.length) [node, offset] = [texts[texts.length - 1], texts[texts.length - 1]._data.length];
      else return null;
    }
    const data = node._data;
    if (granularity === "word") {
      const re = forward ? /^\W*\w+/ : /\w+\W*$/;
      const m = forward ? data.slice(offset).match(re) : data.slice(0, offset).match(re);
      if (m) return [node, forward ? offset + m[0].length : offset - m[0].length];
    } else if (forward ? offset < data.length : offset > 0) {
      // A surrogate pair is one character.
      const pair = forward ? /[\uD800-\uDBFF]/.test(data[offset] || "") : /[\uDC00-\uDFFF]/.test(data[offset - 1] || "");
      return [node, offset + (forward ? 1 : -1) * (pair ? 2 : 1)];
    }
    // Into the next text node: at its edge in the same block, a step in
    // when it is the next block's.
    const texts = textsOf(root);
    let i = texts.indexOf(node);
    for (i += forward ? 1 : -1; i >= 0 && i < texts.length; i += forward ? 1 : -1) {
      const t = texts[i];
      const same = blockOf(t) === blockOf(node);
      if (forward) {
        if (same && t._data.length) return [t, 1];
        if (!same) return [t, 0];
      } else {
        if (same && t._data.length) return [t, t._data.length - 1];
        if (!same) return [t, t._data.length];
      }
    }
    return null;
  }

  // A text node to type into at a position: the one there, or a new one.
  function textAt(node, offset) {
    if (node.nodeType === 3) return [node, offset];
    const after = node.childNodes[offset], before = node.childNodes[offset - 1];
    if (before && before.nodeType === 3) return [before, before._data.length];
    if (after && after.nodeType === 3) return [after, 0];
    const text = document.createTextNode("");
    node.insertBefore(text, after || null);
    return [text, 0];
  }

  // What a key does in an editing host when the page did not prevent it:
  // `beforeinput`, the change, then `input`, as a browser does.
  function edit(root, inputType, data) {
    const before = new InputEvent("beforeinput", { bubbles: true, cancelable: true, inputType, data });
    if (!root.dispatchEvent(before)) return;
    let range = selection.rangeCount ? selection.getRangeAt(0) : null;
    if (!range || !root.contains(range.startContainer)) return;
    const removed = !range.collapsed;
    if (removed) {
      range.deleteContents();
      selection.collapse(range.startContainer, range.startOffset);
    }
    if (inputType === "insertText") {
      const [text, at] = textAt(selection._f, selection._fo);
      text.insertData(at, data);
      selection.collapse(text, at + data.length);
    } else if (inputType === "insertLineBreak" || inputType === "insertParagraph") {
      const [text, at] = textAt(selection._f, selection._fo);
      const br = document.createElement("br");
      const rest = text.splitText(at);
      rest.parentNode.insertBefore(br, rest);
      selection.collapse(rest, 0);
    } else if (!removed && (inputType === "deleteContentBackward" || inputType === "deleteContentForward")) {
      const forward = inputType === "deleteContentForward";
      const [from, fromAt] = [selection._f, selection._fo];
      const to = moved(from, fromAt, forward, "character");
      if (!to) return;
      const r = new Range()._at(from, fromAt);
      if (forward) r.setEnd(to[0], to[1]); else { r.setStart(to[0], to[1]); }
      r.deleteContents();
      selection.collapse(r.startContainer, r.startOffset);
    }
    root.dispatchEvent(new InputEvent("input", { bubbles: true, inputType, data }));
  }
  function editByKey(e) {
    const root = selection._f && editingHost(selection._f);
    if (!root) return;
    const k = e.key, mod = e.ctrlKey || e.metaKey;
    const alter = e.shiftKey ? "extend" : "move";
    if (k === "ArrowLeft" || k === "ArrowRight") return selection.modify(alter, k === "ArrowRight" ? "forward" : "backward", mod || e.altKey ? "word" : "character");
    if (k === "ArrowUp" || k === "ArrowDown") return selection.modify(alter, k === "ArrowDown" ? "forward" : "backward", "line");
    if (k === "Home" || k === "End") return selection.modify(alter, k === "End" ? "forward" : "backward", "lineboundary");
    if (mod && (k === "a" || k === "A")) return selection.selectAllChildren(root);
    if (mod && (k === "c" || k === "x")) {
      host.setClipboardText(selection.toString());
      if (k === "x") edit(root, "deleteByCut", null);
      return;
    }
    if (mod && k === "v") {
      const text = host.clipboardText();
      if (text) edit(root, "insertFromPaste", text);
      return;
    }
    if (mod || e.altKey) return;
    if (k === "Backspace") return edit(root, "deleteContentBackward", null);
    if (k === "Delete") return edit(root, "deleteContentForward", null);
    if (k === "Enter") return edit(root, e.shiftKey ? "insertLineBreak" : "insertParagraph", null);
    if ([...k].length === 1) edit(root, "insertText", k);
  }
  // The default action of a window event in an editing host.
  let dragging = false;
  function editByPointer(node, type, r) {
    if (type === "mouseup") {
      if (!dragging) return;
      dragging = false;
      // A drag selected text the way the window draws it: read it back.
      const drawn = host.textSelection();
      const a = drawn.length && nodeById(drawn[0]), f = drawn.length && nodeById(drawn[2]);
      if (a && f && editingHost(f) && (a !== f || drawn[1] !== drawn[3])) selection._set(a, drawn[1], f, drawn[3]);
      return;
    }
    const root = editingHost(node);
    if (!root || r.button !== 0) return;
    if (document._active !== root && !root.contains(document._active)) root.focus();
    const at = pointAt(r.x, r.y);
    const [to, offset] = at && root.contains(at[0]) ? at : [root, root.childNodes.length];
    if (r.shift && selection._a) selection.extend(to, offset);
    else selection.collapse(to, offset);
    dragging = true;
  }

  // The caret: a thin box over the page, where the selection's focus is,
  // in the editing host's colour. The window's, so no observer sees it.
  let caretDirty = false, caretEl = null, caretAt = "";
  function paintCaret() {
    caretDirty = false;
    const root = selection._f && editingHost(selection._f);
    const focused = root && (document._active === root || root.contains(document._active));
    // The highlight of a selection that is more than a caret.
    if (focused && !selection.isCollapsed) host.select(selection._a._id, selection._ao, selection._f._id, selection._fo);
    else if (focused) host.select();
    const box = focused && selection.isCollapsed ? caretBox(selection._f, selection._fo) : null;
    const style = box ? `position:fixed;left:${box[0]}px;top:${box[1]}px;width:1.5px;height:${box[2]}px;background:${host.computed(root._id, "color") || "black"};pointer-events:none;z-index:2147483647` : "display:none";
    if (style === caretAt) return;
    caretAt = style;
    if (!caretEl) {
      caretEl = document.createElement("div");
      caretEl._internal = true;
      caretEl.setAttribute("data-rustx-caret", "");
    }
    caretEl.setAttribute("style", style);
    if (box && caretEl.parentNode !== document.body) document.body.appendChild(caretEl);
  }

  // ----------------------------------------------------------------- window
  let timerId = 1;
  const timers = new Map();
  let frames = [];

  // ------------------------------------------------------ Web Animations
  // `element.animate()`, as libraries use it (motion, React Spring's
  // WAAPI path, View Transitions polyfills): keyframes in both shapes, the
  // timing options, `Animation` with its promises and events. Values are
  // interpolated here and written to the element's inline style each
  // frame; numbers with units, colours, and transform and filter lists
  // whose functions match. What cannot be interpolated flips half way, as
  // CSS does for discrete properties.
  const NUM = /-?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?/gi;
  function bezier(x1, y1, x2, y2) {
    const at = (a, b, t) => ((1 - 3 * b + 3 * a) * t + (3 * b - 6 * a)) * t * t + 3 * a * t;
    const slope = (a, b, t) => 3 * (1 - 3 * b + 3 * a) * t * t + 2 * (3 * b - 6 * a) * t + 3 * a;
    return (x) => {
      if (x <= 0 || x >= 1) return x <= 0 ? 0 : 1;
      let t = x;
      for (let i = 0; i < 8; i++) {
        const d = at(x1, x2, t) - x;
        const s = slope(x1, x2, t);
        if (Math.abs(d) < 1e-6 || Math.abs(s) < 1e-6) break;
        t -= d / s;
      }
      if (t < 0 || t > 1) {
        let lo = 0, hi = 1;
        t = x;
        for (let i = 0; i < 30; i++) {
          if (at(x1, x2, t) < x) lo = t; else hi = t;
          t = (lo + hi) / 2;
        }
      }
      return at(y1, y2, t);
    };
  }
  const EASINGS = {
    linear: (x) => x,
    ease: bezier(0.25, 0.1, 0.25, 1),
    "ease-in": bezier(0.42, 0, 1, 1),
    "ease-out": bezier(0, 0, 0.58, 1),
    "ease-in-out": bezier(0.42, 0, 0.58, 1),
    "step-start": (x) => (x > 0 ? 1 : 0),
    "step-end": (x) => (x >= 1 ? 1 : 0),
  };
  function easing(text) {
    const s = String(text || "linear").trim();
    if (EASINGS[s]) return EASINGS[s];
    let m = /^cubic-bezier\(([^)]*)\)$/.exec(s);
    if (m) {
      const [a, b, c, d] = m[1].split(",").map(Number);
      return bezier(a, b, c, d);
    }
    m = /^steps\(\s*(\d+)\s*(?:,\s*([a-z-]+))?\s*\)$/.exec(s);
    if (m) {
      const n = Math.max(1, Number(m[1]));
      const pos = m[2] || "end";
      return (x) => {
        let k = Math.floor(x * n);
        if (pos === "start" || pos === "jump-start" || pos === "jump-both") k += 1;
        const steps = pos === "jump-both" ? n + 1 : pos === "jump-none" ? n - 1 : n;
        if (x >= 1) return 1;
        return Math.min(1, Math.max(0, k / Math.max(1, steps)));
      };
    }
    m = /^linear\((.*)\)$/.exec(s);
    if (m) {
      // linear(0, 0.25 30%, 1): points, their places given or spread evenly.
      const pts = m[1].split(",").map((p) => {
        const parts = p.trim().split(/\s+/);
        return { v: Number(parts[0]), at: parts[1] !== undefined ? parseFloat(parts[1]) / 100 : null };
      });
      if (!pts.length) return EASINGS.linear;
      if (pts[0].at === null) pts[0].at = 0;
      if (pts[pts.length - 1].at === null) pts[pts.length - 1].at = 1;
      for (let i = 1; i < pts.length; i++) {
        if (pts[i].at !== null) continue;
        let j = i;
        while (pts[j].at === null) j++;
        const from = pts[i - 1].at, step = (pts[j].at - from) / (j - i + 1);
        for (let k = i; k < j; k++) pts[k].at = from + step * (k - i + 1);
      }
      return (x) => {
        if (x <= pts[0].at) return pts[0].v;
        for (let i = 1; i < pts.length; i++) {
          if (x <= pts[i].at) {
            const a = pts[i - 1], b = pts[i];
            return b.at === a.at ? b.v : a.v + ((b.v - a.v) * (x - a.at)) / (b.at - a.at);
          }
        }
        return pts[pts.length - 1].v;
      };
    }
    return EASINGS.linear;
  }
  function parseColor(s) {
    let m = /^#([0-9a-f]{3,8})$/i.exec(s);
    if (m) {
      let h = m[1];
      if (h.length <= 4) h = h.split("").map((c) => c + c).join("");
      const n = (i) => parseInt(h.slice(i, i + 2), 16);
      return [n(0), n(2), n(4), h.length === 8 ? n(6) / 255 : 1];
    }
    m = /^rgba?\(([^)]*)\)$/i.exec(s);
    if (m) {
      const v = m[1].split(/[\s,/]+/).filter(Boolean).map((p) => (p.endsWith("%") ? parseFloat(p) / 100 : Number(p)));
      return [v[0], v[1], v[2], v[3] === undefined ? 1 : v[3]];
    }
    if (s === "transparent") return [0, 0, 0, 0];
    return null;
  }
  function normalize(v) {
    let s = String(v).trim();
    s = s.replace(/#[0-9a-f]{3,8}\b|rgba?\([^)]*\)|\btransparent\b/gi, (c) => {
      const rgba = parseColor(c);
      return rgba ? `rgba(${rgba[0]}, ${rgba[1]}, ${rgba[2]}, ${rgba[3]})` : c;
    });
    return s;
  }
  // `none` against a list of functions: the same functions at rest.
  function identityOf(list) {
    return list.replace(/([a-z-]+)\(([^)]*)\)/gi, (whole, name, args) => {
      const one = /^(scale|brightness|contrast|saturate|opacity)/i.test(name);
      if (/^(drop-shadow|matrix)/i.test(name)) return whole;
      return name + "(" + args.replace(NUM, one ? "1" : "0") + ")";
    });
  }
  function mix(a, b, t) {
    if (t <= 0) return a;
    if (t >= 1) return b;
    let A = normalize(a), B = normalize(b);
    if (A === "none" && /\(/.test(B)) A = identityOf(B);
    if (B === "none" && /\(/.test(A)) B = identityOf(A);
    // A bare 0 against a length: the same length's unit.
    A = A.replace(/(^|[\s(,])0(?=$|[\s),])/g, (m0, p) => p + "0" + ((B.match(/-?[\d.]+([a-z%]+)/i) || [])[1] || ""));
    B = B.replace(/(^|[\s(,])0(?=$|[\s),])/g, (m0, p) => p + "0" + ((A.match(/-?[\d.]+([a-z%]+)/i) || [])[1] || ""));
    if (A.replace(NUM, "#") !== B.replace(NUM, "#")) return t < 0.5 ? a : b;
    const nb = B.match(NUM) || [];
    let i = 0;
    return A.replace(NUM, (n) => {
      const x = Number(n), y = Number(nb[i++]);
      const v = x + (y - x) * t;
      return String(Math.round(v * 10000) / 10000);
    });
  }
  const SKIP = new Set(["offset", "easing", "composite"]);
  function keyframesOf(input) {
    if (!input) return [];
    if (Array.isArray(input)) return input.map((k) => Object.assign({}, k));
    // Property-indexed: { opacity: [0, 1], offset: [0, 1], easing: "ease" }.
    const props = Object.keys(input).filter((p) => !SKIP.has(p));
    const n = Math.max(1, ...props.map((p) => (Array.isArray(input[p]) ? input[p].length : 1)));
    const out = [];
    for (let i = 0; i < n; i++) out.push({});
    for (const p of Object.keys(input)) {
      const vals = Array.isArray(input[p]) ? input[p] : [input[p]];
      if (p === "easing" && !Array.isArray(input[p])) {
        for (const k of out) k.easing = input[p];
        continue;
      }
      if (vals.length === 1 && !SKIP.has(p)) {
        out[n - 1][p] = vals[0];
        continue;
      }
      vals.forEach((v, i) => { if (out[i] && v !== undefined && v !== null) out[i][p] = v; });
    }
    return out;
  }
  let animations = new Set();
  let pumping = false;
  function pump() {
    if (pumping || !animations.size) return;
    pumping = true;
    frames.push(() => {
      pumping = false;
      const now = host.now();
      for (const a of Array.from(animations)) a._frame(now);
      pump();
    });
    host.wake(16);
  }
  const timeline = { get currentTime() { return host.now(); }, getCurrentTime() { return host.now(); } };
  class KeyframeEffect {
    constructor(target, keyframes, options) {
      this.target = target;
      this.pseudoElement = null;
      this.composite = "replace";
      this._frames = keyframesOf(keyframes);
      this.updateTiming(typeof options === "number" ? { duration: options } : options || {});
    }
    getKeyframes() { return this._frames.map((k) => Object.assign({}, k)); }
    setKeyframes(k) { this._frames = keyframesOf(k); this._tracks = null; }
    getTiming() { return Object.assign({}, this._timing); }
    updateTiming(o) {
      const t = Object.assign({ delay: 0, endDelay: 0, fill: "auto", iterationStart: 0, iterations: 1, duration: "auto", direction: "normal", easing: "linear" }, this._timing || {}, o || {});
      this._timing = t;
      this._ease = easing(t.easing);
    }
    get _duration() { const d = Number(this._timing.duration); return Number.isFinite(d) ? Math.max(0, d) : 0; }
    get _active() { const it = Number(this._timing.iterations); return this._duration * (Number.isFinite(it) ? Math.max(0, it) : Infinity); }
    get _end() { return Math.max(0, Number(this._timing.delay) || 0) + this._active + (Number(this._timing.endDelay) || 0); }
    getComputedTiming() {
      return Object.assign(this.getTiming(), { duration: this._duration, activeDuration: this._active, endTime: this._end });
    }
    // Per property: its keyframes, with the element's value standing in
    // for a missing first or last one.
    _tracksFor() {
      if (this._tracks) return this._tracks;
      const n = this._frames.length;
      const frames = this._frames.map((k, i) => ({
        k,
        offset: k.offset !== undefined && k.offset !== null ? Number(k.offset) : n === 1 ? 1 : i / (n - 1),
        ease: easing(k.easing),
      }));
      const tracks = {};
      for (const f of frames) {
        for (const p of Object.keys(f.k)) {
          if (SKIP.has(p)) continue;
          (tracks[cssName(p)] = tracks[cssName(p)] || []).push({ offset: f.offset, value: String(f.k[p]), ease: f.ease });
        }
      }
      const el = this.target;
      for (const name of Object.keys(tracks)) {
        const list = tracks[name];
        const base = () => {
          const inline = el && el.style ? el.style.getPropertyValue(name) : "";
          if (inline) return inline;
          try { return g.getComputedStyle(el).getPropertyValue(name) || ""; } catch (e) { return ""; }
        };
        if (list[0].offset > 0) list.unshift({ offset: 0, value: base(), ease: EASINGS.linear });
        if (list[list.length - 1].offset < 1) list.push({ offset: 1, value: base(), ease: EASINGS.linear });
      }
      return (this._tracks = tracks);
    }
    // The values at `local` ms of the animation's time, or null for none.
    _sample(local) {
      const t = this._timing;
      const delay = Number(t.delay) || 0;
      const fill = t.fill === "auto" ? "none" : t.fill;
      const active = this._active;
      const dur = this._duration;
      const iters = Number(t.iterations);
      let at = local - delay;
      let progress, iteration;
      if (at < 0) {
        if (fill !== "backwards" && fill !== "both") return null;
        at = 0;
      }
      if (at >= active) {
        if (fill !== "forwards" && fill !== "both") return null;
        const finite = Number.isFinite(iters) ? iters : 1;
        progress = finite % 1 || 1;
        iteration = Math.max(0, Math.ceil(finite) - 1);
        if (finite === 0) { progress = 0; iteration = 0; }
      } else if (dur === 0) {
        progress = 1;
        iteration = 0;
      } else {
        iteration = Math.floor(at / dur);
        progress = (at - iteration * dur) / dur;
      }
      const dir = t.direction;
      const odd = iteration % 2 === 1;
      if (dir === "reverse" || (dir === "alternate" && odd) || (dir === "alternate-reverse" && !odd)) progress = 1 - progress;
      const p = this._ease(progress);
      const out = {};
      const tracks = this._tracksFor();
      for (const name of Object.keys(tracks)) {
        const list = tracks[name];
        let i = 1;
        while (i < list.length - 1 && p > list[i].offset) i++;
        const a = list[i - 1], b = list[i];
        const span = b.offset - a.offset;
        const local01 = span > 0 ? (p - a.offset) / span : 1;
        out[name] = mix(a.value, b.value, a.ease(local01));
      }
      return out;
    }
  }
  class Animation {
    constructor(effect, tl) {
      this.effect = effect || null;
      this.timeline = tl || timeline;
      this.id = "";
      this.playbackRate = 1;
      this._start = null;
      this._hold = 0;
      this._state = "idle";
      this._written = {};
      this.onfinish = null;
      this.oncancel = null;
      this.onremove = null;
      this._listeners = { finish: [], cancel: [], remove: [] };
      this._promises();
      this.ready = Promise.resolve(this);
    }
    _promises() {
      this.finished = new Promise((ok, no) => { this._ok = ok; this._no = no; });
      this.finished.catch(() => {});
    }
    // Setting the start time plays an animation, as the spec's "set the
    // start time" does: motion makes one with `new Animation()` and starts
    // it this way, on the frame it chose, rather than with play().
    get startTime() { return this._state === "idle" ? null : this._start; }
    set startTime(t) {
      if (t === null || t === undefined) {
        if (this._state === "running") { this._hold = this.currentTime; this._state = "paused"; animations.delete(this); }
        this._start = null;
        return;
      }
      const wasIdle = this._state === "idle" || this._state === "finished";
      if (wasIdle) this._promises();
      this._start = Number(t);
      this._state = "running";
      animations.add(this);
      this._frame(host.now());
      pump();
    }
    get playState() { return this._state; }
    get pending() { return false; }
    get replaceState() { return "active"; }
    get currentTime() {
      if (this._state === "idle") return null;
      if (this._state === "paused" || this._start === null) return this._hold;
      return (host.now() - this._start) * this.playbackRate;
    }
    set currentTime(ms) {
      ms = Number(ms) || 0;
      this._hold = ms;
      if (this._state === "running") this._start = host.now() - ms / (this.playbackRate || 1);
      if (this._state === "idle" || this._state === "finished") this._state = "paused";
      this._frame(host.now());
    }
    play() {
      const end = this.effect ? this.effect._end : 0;
      let at = this._state === "idle" || this._state === "finished" ? (this.playbackRate < 0 ? end : 0) : this.currentTime;
      if (this._state === "finished" || this._state === "idle") this._promises();
      this._state = "running";
      this._start = host.now() - at / (this.playbackRate || 1);
      animations.add(this);
      this._frame(host.now());
      pump();
    }
    pause() {
      if (this._state === "idle") this._hold = 0;
      else this._hold = this.currentTime;
      this._state = "paused";
      animations.delete(this);
      this._frame(host.now());
    }
    reverse() { this.playbackRate = -this.playbackRate; const at = this.currentTime; this._state = "paused"; this._hold = at === null ? 0 : at; this.play(); }
    updatePlaybackRate(r) { const at = this.currentTime; this.playbackRate = Number(r); if (this._state === "running") this._start = host.now() - (at || 0) / (this.playbackRate || 1); }
    finish() {
      const end = this.effect ? this.effect._end : 0;
      this._hold = this.playbackRate < 0 ? 0 : end;
      this._start = host.now() - this._hold / (this.playbackRate || 1);
      this._state = "running";
      this._frame(host.now());
    }
    cancel() {
      if (this._state === "idle") return;
      this._state = "idle";
      animations.delete(this);
      this._restore();
      this._no(Object.assign(new Error("The animation was cancelled"), { name: "AbortError" }));
      this._promises();
      this._fire("cancel");
    }
    commitStyles() {
      const el = this.effect && this.effect.target;
      if (!el || !el.style) return;
      // The values now in effect become the page's own.
      for (const name of Object.keys(this._written)) el.style.setProperty(name, this._written[name]);
    }
    persist() {}
    addEventListener(type, fn) { (this._listeners[type] = this._listeners[type] || []).push(fn); }
    removeEventListener(type, fn) { const l = this._listeners[type]; if (l) { const i = l.indexOf(fn); if (i >= 0) l.splice(i, 1); } }
    dispatchEvent() { return true; }
    _fire(type) {
      const e = { type, target: this, currentTime: this.currentTime, timelineTime: host.now() };
      Promise.resolve().then(() => {
        const h = this["on" + type];
        if (typeof h === "function") { try { h.call(this, e); } catch (err) { reportError(err); } }
        for (const fn of (this._listeners[type] || []).slice()) { try { fn.call(this, e); } catch (err) { reportError(err); } }
      });
    }
    // Put back what the element had, where this animation's value is still
    // the one there (a value written since, as `onfinish` handlers do, stays).
    _restore() {
      const el = this.effect && this.effect.target;
      if (!el || !el.style) return;
      for (const name of Object.keys(this._written)) {
        // Another animation of the same property, still in effect, keeps it.
        if (animationsOf(el).some((a) => a !== this && name in a._written)) continue;
        const own = el.style._own ? el.style._own(name) : "";
        animWriting = true;
        try {
          if (own) el.style.setProperty(name, own);
          else el.style.removeProperty(name);
        } finally { animWriting = false; }
      }
      this._written = {};
    }
    _apply(values) {
      const el = this.effect && this.effect.target;
      if (!el || !el.style) return;
      if (!values) { this._restore(); return; }
      animWriting = true;
      try {
        for (const name of Object.keys(values)) {
          if (el.style.getPropertyValue(name) !== values[name]) el.style.setProperty(name, values[name]);
          this._written[name] = values[name];
        }
      } finally { animWriting = false; }
    }
    _frame(now) {
      if (!this.effect || this._state === "idle") return;
      const local = this._state === "running" ? (now - this._start) * this.playbackRate : this._hold;
      const end = this.effect._end;
      this._apply(this.effect._sample(Math.max(0, Math.min(local, end === Infinity ? local : end))));
      if (this._state === "running" && ((this.playbackRate >= 0 && local >= end) || (this.playbackRate < 0 && local <= 0))) {
        this._state = "finished";
        this._hold = this.playbackRate < 0 ? 0 : end;
        animations.delete(this);
        this._ok(this);
        this._fire("finish");
      }
    }
  }
  function animateElement(el, keyframes, options) {
    const opts = typeof options === "number" ? { duration: options } : Object.assign({}, options || {});
    const a = new Animation(new KeyframeEffect(el, keyframes, opts));
    if (opts.id) a.id = opts.id;
    a.play();
    return a;
  }
  function animationsOf(root) {
    return Array.from(animations).filter((a) => {
      const t = a.effect && a.effect.target;
      return t && (root === null || t === root);
    });
  }
  function addTimer(fn, ms, args, repeat) {
    const id = timerId++;
    ms = Math.max(0, Number(ms) || 0);
    timers.set(id, { fn, at: host.now() + ms, ms, args, repeat });
    host.wake(ms);
    return id;
  }
  // The elements under a point, the topmost first (Blitz's hit test).
  function elementsAt(x, y) {
    flush();
    const out = [];
    for (const id of host.hit(Number(x), Number(y))) {
      const el = nodeById(id);
      if (el && el.nodeType === 1 && !out.includes(el)) out.push(el);
    }
    return out;
  }

  // HTML drag and drop inside the window: a press on a `draggable="true"`
  // element that moves 4 px starts a drag; the elements under the pointer
  // hear dragenter, dragover and dragleave, the one that accepted the last
  // dragover (by cancelling it) hears drop, and the source hears drag and
  // dragend. As in a browser, the page's pointer events stop while the drag
  // runs (pointercancel on the source), and the press makes no click.
  // Drags from other applications come from the window (src/events.rs).
  const drag = { pending: null, active: null };
  const DRAG_DISTANCE = 4;
  function dragInit(e, dataTransfer, cancelable) {
    return { bubbles: true, cancelable, clientX: e.clientX, clientY: e.clientY, screenX: e.screenX, screenY: e.screenY, pageX: e.clientX, pageY: e.clientY, button: 0, buttons: e.buttons, shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, altKey: e.altKey, metaKey: e.metaKey, dataTransfer };
  }
  function allowedDrop(dt, wanted) {
    const a = dt._allowed;
    const ok = a === "uninitialized" || a === "all" || a.toLowerCase().includes(wanted);
    return ok ? wanted : "none";
  }
  function startDrag(e) {
    const { source } = drag.pending;
    drag.pending = null;
    const dt = new DataTransfer();
    const start = new DragEvent("dragstart", dragInit(e, dt, true));
    if (!source.dispatchEvent(start)) return;
    dt._mode = "protected";
    drag.active = { source, dt, over: null, accepted: null };
    source.dispatchEvent(new PointerEvent("pointercancel", { bubbles: true, pointerId: e.pointerId, pointerType: e.pointerType }));
  }
  function moveDrag(e) {
    const d = drag.active;
    d.source.dispatchEvent(new DragEvent("drag", dragInit(e, d.dt, true)));
    const target = elementsAt(e.clientX, e.clientY)[0] || document.body;
    if (target !== d.over) {
      d.dt._drop = "none";
      target.dispatchEvent(new DragEvent("dragenter", { ...dragInit(e, d.dt, true), relatedTarget: d.over }));
      if (d.over) d.over.dispatchEvent(new DragEvent("dragleave", { ...dragInit(e, d.dt, false), relatedTarget: target }));
      d.over = target;
    }
    // The drop effect proposed: copy if allowed, else move, else link.
    const proposed = ["copy", "move", "link"].find((w) => allowedDrop(d.dt, w) !== "none") || "none";
    d.dt._drop = proposed;
    const over = new DragEvent("dragover", dragInit(e, d.dt, true));
    const accepted = !target.dispatchEvent(over);
    d.accepted = accepted && d.dt._drop !== "none" ? target : null;
    if (!d.accepted) d.dt._drop = "none";
  }
  function endDrag(e) {
    const d = drag.active;
    drag.active = null;
    if (d.accepted) {
      d.dt._mode = "readonly";
      const effect = d.dt._drop;
      const dropped = !d.accepted.dispatchEvent(new DragEvent("drop", dragInit(e, d.dt, true)));
      d.dt._drop = dropped ? effect : "none";
    } else if (d.over) {
      d.over.dispatchEvent(new DragEvent("dragleave", dragInit(e, d.dt, false)));
      d.dt._drop = "none";
    }
    d.dt._mode = "protected";
    d.source.dispatchEvent(new DragEvent("dragend", dragInit(e, d.dt, false)));
    // The press that made the drag makes no click.
    const swallow = (c) => { c.stopImmediatePropagation(); c.preventDefault(); };
    g.addEventListener("click", swallow, { capture: true, once: true });
    setTimeout(() => g.removeEventListener("click", swallow, { capture: true }), 0);
  }
  function draggableFrom(el) {
    for (let n = el; n && n.nodeType === 1; n = n.parentNode) {
      const v = n.getAttribute("draggable");
      if (v === "true") return n;
      if (v === "false") return null;
    }
    return null;
  }
  function watchDrags() {
    g.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || drag.active) return;
      const source = draggableFrom(e.target);
      drag.pending = source ? { source, x: e.clientX, y: e.clientY } : null;
    }, true);
    g.addEventListener("pointermove", (e) => {
      if (drag.pending && Math.hypot(e.clientX - drag.pending.x, e.clientY - drag.pending.y) >= DRAG_DISTANCE) startDrag(e);
      if (drag.active) { e.stopImmediatePropagation(); moveDrag(e); }
    }, true);
    g.addEventListener("pointerup", (e) => {
      drag.pending = null;
      if (drag.active) { e.stopImmediatePropagation(); endDrag(e); }
    }, true);
    g.addEventListener("keydown", (e) => {
      if (!drag.active || e.key !== "Escape") return;
      const d = drag.active;
      d.accepted = null;
      endDrag(new MouseEvent("mouseup", { clientX: 0, clientY: 0 }));
    }, true);
  }

  // ---------------------------------------------------- URL, abort, crypto
  // URL as pages write them (WHATWG, without IDNA or IPv6 host parsing):
  // special schemes with a host, opaque ones (data:, blob:, mailto:), and
  // relative references resolved against a base.
  const SPECIAL_PORT = { "http:": "80", "https:": "443", "ws:": "80", "wss:": "443", "ftp:": "21", "file:": "", "rustx:": "" };
  function normalPath(path) {
    const segs = path.split("/").slice(1), out = [];
    segs.forEach((s, i) => {
      const last = i === segs.length - 1;
      if (s === ".." || s.toLowerCase() === "%2e%2e") { out.pop(); if (last) out.push(""); }
      else if (s === "." || s.toLowerCase() === "%2e") { if (last) out.push(""); }
      else out.push(s);
    });
    return "/" + out.join("/");
  }
  // "/p?q#h" into its three parts.
  function tail(s) {
    let hash = "", search = "";
    const h = s.indexOf("#"); if (h >= 0) { hash = s.slice(h); s = s.slice(0, h); }
    const q = s.indexOf("?"); if (q >= 0) { search = s.slice(q); s = s.slice(0, q); }
    return { path: s, search: search === "?" ? "" : encodePath(search), hash: hash === "#" ? "" : encodePath(hash) };
  }
  const encodePath = (p) => p.replace(/[ "<>`{}]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase());
  function withAuthority(protocol, s) {
    const end = s.search(/[\/?#]/);
    const auth = end < 0 ? s : s.slice(0, end);
    const rest = end < 0 ? "" : s.slice(end);
    const at = auth.lastIndexOf("@");
    const user = at >= 0 ? auth.slice(0, at) : "";
    let hostport = at >= 0 ? auth.slice(at + 1) : auth;
    const colon = hostport.lastIndexOf(":");
    let port = "";
    if (colon >= 0 && !hostport.endsWith("]")) { port = hostport.slice(colon + 1); hostport = hostport.slice(0, colon); }
    if (port && !/^\d+$/.test(port)) throw new TypeError("Invalid URL: bad port " + port);
    if (port) port = String(Number(port));
    if (port === SPECIAL_PORT[protocol]) port = "";
    const hostname = hostport.toLowerCase();
    if (!hostname && protocol in SPECIAL_PORT && protocol !== "file:") throw new TypeError("Invalid URL: no host");
    const [username = "", password = ""] = user ? user.split(":") : [];
    const t = tail(rest);
    return { protocol, username, password, hostname, port, pathname: encodePath(protocol in SPECIAL_PORT ? normalPath(t.path || "/") : t.path), search: t.search, hash: t.hash, opaque: false };
  }
  function parseURL(input, base) {
    input = String(input).replace(/^[\u0000-\u0020]+|[\u0000-\u0020]+$/g, "").replace(/[\t\n\r]/g, "");
    const m = /^([a-zA-Z][a-zA-Z0-9+.\-]*):([\s\S]*)$/.exec(input);
    if (m) {
      const protocol = m[1].toLowerCase() + ":";
      let rest = m[2];
      if (protocol in SPECIAL_PORT) {
        rest = rest.replace(/\\/g, "/");
        if (!rest.startsWith("//") && base && base.protocol === protocol) return resolveURL(rest, base);
        return withAuthority(protocol, rest.replace(/^\/*/, ""));
      }
      if (rest.startsWith("//")) return withAuthority(protocol, rest.slice(2));
      const t = tail(rest);
      return { protocol, username: "", password: "", hostname: "", port: "", pathname: t.path, search: t.search, hash: t.hash, opaque: !t.path.startsWith("/") };
    }
    if (!base) throw new TypeError("Invalid URL: " + input);
    return resolveURL(input, base);
  }
  function resolveURL(rel, base) {
    if (base.opaque && !rel.startsWith("#")) throw new TypeError("Invalid URL: " + rel + " against an opaque base");
    if (base.protocol in SPECIAL_PORT) rel = rel.replace(/\\/g, "/");
    if (rel.startsWith("//")) return withAuthority(base.protocol, rel.slice(2));
    const t = tail(rel);
    const out = { ...base, hash: t.hash };
    if (t.path) {
      out.pathname = encodePath(normalPath(t.path.startsWith("/") ? t.path : base.pathname.replace(/[^/]*$/, "") + t.path));
      out.search = t.search;
    } else if (rel.startsWith("?")) out.search = t.search;
    return out;
  }
  const formEncode = (s) => encodeURIComponent(s).replace(/%20/g, "+").replace(/[!'()~]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase());
  const formDecode = (s) => { s = s.replace(/\+/g, " "); try { return decodeURIComponent(s); } catch (_) { return s; } };
  class URLSearchParams {
    constructor(init) {
      this._list = [];
      this._url = null;
      if (init instanceof URLSearchParams) this._list = init._list.map((p) => p.slice());
      else if (init && typeof init === "object") {
        if (typeof init[Symbol.iterator] === "function") for (const [k, v] of init) this._list.push([String(k), String(v)]);
        else for (const k of Object.keys(init)) this._list.push([k, String(init[k])]);
      } else if (init !== undefined && init !== null) this._parse(String(init));
    }
    _parse(s) {
      this._list = [];
      for (const part of s.replace(/^\?/, "").split("&")) {
        if (!part) continue;
        const i = part.indexOf("=");
        this._list.push(i < 0 ? [formDecode(part), ""] : [formDecode(part.slice(0, i)), formDecode(part.slice(i + 1))]);
      }
    }
    _changed() { if (this._url) { const s = this.toString(); this._url._r.search = s ? "?" + s : ""; } }
    get size() { return this._list.length; }
    append(k, v) { this._list.push([String(k), String(v)]); this._changed(); }
    delete(k, v) { this._list = this._list.filter(([a, b]) => a !== String(k) || (v !== undefined && b !== String(v))); this._changed(); }
    get(k) { const p = this._list.find(([a]) => a === String(k)); return p ? p[1] : null; }
    getAll(k) { return this._list.filter(([a]) => a === String(k)).map((p) => p[1]); }
    has(k, v) { return this._list.some(([a, b]) => a === String(k) && (v === undefined || b === String(v))); }
    set(k, v) {
      k = String(k); v = String(v);
      const i = this._list.findIndex(([a]) => a === k);
      if (i < 0) this._list.push([k, v]);
      else { this._list[i][1] = v; this._list = this._list.filter(([a], j) => a !== k || j === i); }
      this._changed();
    }
    sort() { this._list = this._list.map((p, i) => [p, i]).sort((x, y) => (x[0][0] < y[0][0] ? -1 : x[0][0] > y[0][0] ? 1 : x[1] - y[1])).map((x) => x[0]); this._changed(); }
    forEach(fn, self) { for (const [k, v] of this._list) fn.call(self, v, k, this); }
    keys() { return this._list.map((p) => p[0])[Symbol.iterator](); }
    values() { return this._list.map((p) => p[1])[Symbol.iterator](); }
    entries() { return this._list.map((p) => p.slice())[Symbol.iterator](); }
    [Symbol.iterator]() { return this.entries(); }
    toString() { return this._list.map(([k, v]) => formEncode(k) + "=" + formEncode(v)).join("&"); }
  }
  // `URL.createObjectURL`: the blobs a page named, kept until revoked.
  const blobURLs = new Map();
  class URL {
    constructor(url, base) {
      const b = base === undefined ? null : base instanceof URL ? base._r : parseURL(base, null);
      this._r = parseURL(url instanceof URL ? url.href : url, b);
      this._params = null;
    }
    static canParse(url, base) { try { new URL(url, base); return true; } catch (_) { return false; } }
    static parse(url, base) { try { return new URL(url, base); } catch (_) { return null; } }
    static createObjectURL(blob) { const u = "blob:" + ORIGIN + "/" + cryptoObject.randomUUID(); blobURLs.set(u, blob); return u; }
    static revokeObjectURL(u) { blobURLs.delete(String(u)); }
    get protocol() { return this._r.protocol; }
    set protocol(v) { const p = String(v).replace(/:.*$/, "").toLowerCase() + ":"; if ((p in SPECIAL_PORT) === (this._r.protocol in SPECIAL_PORT)) this._r.protocol = p; }
    get username() { return this._r.username; }
    set username(v) { this._r.username = String(v); }
    get password() { return this._r.password; }
    set password(v) { this._r.password = String(v); }
    get hostname() { return this._r.hostname; }
    set hostname(v) { if (!this._r.opaque) this._r.hostname = String(v).toLowerCase(); }
    get port() { return this._r.port; }
    set port(v) { v = String(v); if (v === "" || /^\d+$/.test(v)) this._r.port = v === SPECIAL_PORT[this._r.protocol] ? "" : v; }
    get host() { return this._r.hostname + (this._r.port ? ":" + this._r.port : ""); }
    set host(v) { const [h, p] = String(v).split(":"); this.hostname = h; if (p !== undefined) this.port = p; }
    get origin() {
      const r = this._r;
      if (r.protocol === "blob:") { try { return new URL(r.pathname).origin; } catch (_) { return "null"; } }
      return r.protocol in SPECIAL_PORT && r.protocol !== "file:" ? r.protocol + "//" + this.host : "null";
    }
    get pathname() { return this._r.pathname; }
    set pathname(v) { if (!this._r.opaque) this._r.pathname = encodePath(normalPath("/" + String(v).replace(/^\//, ""))); }
    get search() { return this._r.search; }
    set search(v) { v = String(v).replace(/^\?/, ""); this._r.search = v ? "?" + v : ""; if (this._params) this._params._parse(v); }
    get searchParams() {
      if (!this._params) { this._params = new URLSearchParams(this._r.search); this._params._url = this; }
      return this._params;
    }
    get hash() { return this._r.hash; }
    set hash(v) { v = String(v).replace(/^#/, ""); this._r.hash = v ? "#" + v : ""; }
    get href() {
      const r = this._r;
      const auth = r.username || r.password ? r.username + (r.password ? ":" + r.password : "") + "@" : "";
      const authority = !r.opaque && (r.hostname || auth || r.protocol in SPECIAL_PORT) ? "//" + auth + this.host : "";
      return r.protocol + (r.opaque ? "" : authority) + r.pathname + r.search + r.hash;
    }
    set href(v) { this._r = parseURL(v, null); if (this._params) this._params._parse(this._r.search); }
    toString() { return this.href; }
    toJSON() { return this.href; }
  }
  const ORIGIN = "rustx://app";

  class AbortSignal extends EventTarget {
    constructor() { super(); this.aborted = false; this.reason = undefined; this.onabort = null; }
    throwIfAborted() { if (this.aborted) throw this.reason; }
    _abort(reason) {
      if (this.aborted) return;
      this.aborted = true;
      this.reason = reason === undefined ? new DOMException("This operation was aborted", "AbortError") : reason;
      const event = new Event("abort");
      if (typeof this.onabort === "function") { try { this.onabort.call(this, event); } catch (e) { reportError(e); } }
      this.dispatchEvent(event);
    }
    static abort(reason) { const s = new AbortSignal(); s._abort(reason); return s; }
    static timeout(ms) { const s = new AbortSignal(); addTimer(() => s._abort(new DOMException("The operation timed out", "TimeoutError")), ms, [], false); return s; }
    static any(signals) {
      const s = new AbortSignal();
      for (const x of signals) if (x.aborted) { s._abort(x.reason); return s; }
      for (const x of signals) x.addEventListener("abort", () => s._abort(x.reason), { once: true });
      return s;
    }
  }
  class AbortController {
    constructor() { this.signal = new AbortSignal(); }
    abort(reason) { this.signal._abort(reason); }
  }

  // `crypto`: the system's random source (host.randomBytes); no `subtle`.
  const cryptoObject = {
    getRandomValues(array) {
      if (!ArrayBuffer.isView(array) || array instanceof Float32Array || array instanceof Float64Array || array instanceof DataView) throw new DOMException("The data is not an integer array", "TypeMismatchError");
      if (array.byteLength > 65536) throw new DOMException("At most 65536 bytes at a time", "QuotaExceededError");
      const bytes = host.randomBytes(array.byteLength);
      if (!bytes) throw new DOMException("The system's random source failed", "OperationError");
      new Uint8Array(array.buffer, array.byteOffset, array.byteLength).set(bytes);
      return array;
    },
    randomUUID() {
      const b = cryptoObject.getRandomValues(new Uint8Array(16));
      b[6] = (b[6] & 0x0f) | 0x40;
      b[8] = (b[8] & 0x3f) | 0x80;
      const h = Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
      return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
    },
  };
  // A blob's bytes as a `data:` URL, for the window, which cannot read blobs.
  const B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  function dataURLOf(blob) {
    const b = new Uint8Array(blob._bytes);
    const out = [];
    for (let i = 0; i < b.length; i += 3) {
      const n = (b[i] << 16) | ((b[i + 1] || 0) << 8) | (b[i + 2] || 0);
      out.push(B64[(n >> 18) & 63] + B64[(n >> 12) & 63] + (i + 1 < b.length ? B64[(n >> 6) & 63] : "=") + (i + 2 < b.length ? B64[n & 63] : "="));
    }
    return "data:" + (blob.type || "application/octet-stream") + ";base64," + out.join("");
  }

  const win = {
    window: g,
    self: g,
    globalThis: g,
    document,
    navigator: { userAgent: "Mozilla/5.0 (X11; Linux x86_64) rustx-native", language: "en", languages: ["en"], platform: "Linux x86_64", maxTouchPoints: 0, clipboard: {
      writeText: async (text) => { if (!host.setClipboardText(String(text))) throw new DOMException("The clipboard refused the text", "NotAllowedError"); },
      readText: async () => host.clipboardText() ?? "",
      write: async (items) => { for (const item of items || []) { if (item && item.types && item.types.includes("text/plain")) { const b = await item.getType("text/plain"); return navigator.clipboard.writeText(typeof b === "string" ? b : await b.text()); } } },
      read: async () => { const t = host.clipboardText() ?? ""; return [{ types: ["text/plain"], getType: async () => new Blob([t], { type: "text/plain" }) }]; },
    }, onLine: true, hardwareConcurrency: 1 },
    location: { href: "rustx://app/", origin: "rustx://app", protocol: "rustx:", host: "app", hostname: "app", pathname: "/", search: "", hash: "", reload() {}, assign() {}, replace() {} },
    history: { pushState() {}, replaceState() {}, back() {}, forward() {}, state: null, length: 1 },
    screen: { width: 1920, height: 1080, availWidth: 1920, availHeight: 1080 },
    devicePixelRatio: 1,
    get innerWidth() { return host.viewport()[0]; },
    get innerHeight() { return host.viewport()[1]; },
    get scrollX() { return JSON.parse(host.metrics(-1))[0]; },
    get scrollY() { return JSON.parse(host.metrics(-1))[1]; },
    get pageXOffset() { return this.scrollX; },
    get pageYOffset() { return this.scrollY; },
    
    Node, Element, HTMLElement, SVGElement, SVGGraphicsElement, SVGSVGElement, Text, Comment, CharacterData, DocumentFragment, ShadowRoot, Document, EventTarget,
    Animation, KeyframeEffect,
    Event, UIEvent, MouseEvent, PointerEvent, WheelEvent, KeyboardEvent, FocusEvent, InputEvent, CustomEvent, AnimationEvent, TransitionEvent, DragEvent, DataTransfer, DataTransferItem, DataTransferItemList, FileList,
    setTimeout: (fn, ms, ...args) => addTimer(fn, ms, args, false),
    setInterval: (fn, ms, ...args) => addTimer(fn, ms, args, true),
    setImmediate: (fn, ...args) => addTimer(fn, 0, args, false),
    clearTimeout: (id) => timers.delete(id),
    clearInterval: (id) => timers.delete(id),
    clearImmediate: (id) => timers.delete(id),
    queueMicrotask: (fn) => Promise.resolve().then(fn),
    requestAnimationFrame: (fn) => { frames.push(fn); host.wake(16); return frames.length; },
    cancelAnimationFrame: () => {},
    requestIdleCallback: (fn) => addTimer(() => fn({ didTimeout: false, timeRemaining: () => 10 }), 1, [], false),
    cancelIdleCallback: (id) => timers.delete(id),
    performance: { now: () => host.now(), mark() {}, measure() {}, getEntriesByName: () => [], timeOrigin: 0 },
    console: {
      log: (...a) => host.log("log", consoleText(a)),
      info: (...a) => host.log("info", consoleText(a)),
      debug: () => {},
      warn: (...a) => host.log("warn", consoleText(a)),
      error: (...a) => host.log("error", consoleText(a)),
      trace() {}, group() {}, groupEnd() {}, groupCollapsed() {}, table() {}, time() {}, timeEnd() {}, assert() {},
    },
    // Read from Stylo's computed values for the node, property by property.
    getComputedStyle: (el) => {
      if (!el || el._id === undefined) return makeStyle({ _setAttr() {}, _removeAttr() {} });
      const read = (name) => {
        flush();
        return host.computed(el._id, name);
      };
      return new Proxy({}, {
        get(_, p) {
          if (p === "getPropertyValue") return (name) => read(name);
          if (p === "getPropertyPriority") return () => "";
          if (p === "length") return 0;
          if (p === "item") return () => "";
          if (typeof p !== "string") return undefined;
          return read(cssName(p));
        },
      });
    },
    matchMedia: (q) => mediaQueryList(String(q)),
    localStorage: storage(true),
    sessionStorage: storage(false),
    structuredClone: (v) => cloneValue(v, new Map()),
    URL, URLSearchParams, AbortController, AbortSignal, crypto: cryptoObject,
    getSelection: () => selection,
    Range, Selection,
    ResizeObserver,
    IntersectionObserver,
    CanvasRenderingContext2D, Path2D, ImageData, ImageBitmap, createImageBitmap, DOMRect, DOMRectReadOnly, DOMPoint, DOMPointReadOnly, NodeFilter, TreeWalker, NodeIterator,
    MutationObserver,
    // `querySelectorAll`, `children` and `childNodes` answer arrays here:
    // a library that asks `instanceof NodeList` is told the truth about them.
    NodeList: class NodeList { static [Symbol.hasInstance](v) { return Array.isArray(v); } },
    HTMLCollection: class HTMLCollection { static [Symbol.hasInstance](v) { return Array.isArray(v); } },
    CSS: { supports: (a, b) => host.supports(b === undefined ? String(a) : "(" + a + ": " + b + ")"), escape: (s) => String(s).replace(/[^\w-]/g, (c) => "\\" + c) },
    // React's scheduler prefers `setImmediate`; this is the fallback it never needs.
    MessageChannel: class { constructor() { const self = this; this.port1 = { onmessage: null }; this.port2 = { postMessage: (data) => addTimer(() => self.port1.onmessage && self.port1.onmessage({ data }), 0, [], false) }; } },
    TextEncoder: class { encode(s) { const u = unescape(encodeURIComponent(String(s))); const a = new Uint8Array(u.length); for (let i = 0; i < u.length; i++) a[i] = u.charCodeAt(i); return a; } },
    TextDecoder: class { decode(a) { let s = ""; for (const b of (a instanceof ArrayBuffer ? new Uint8Array(a) : ArrayBuffer.isView(a) ? new Uint8Array(a.buffer, a.byteOffset, a.byteLength) : (a || []))) s += String.fromCharCode(b); try { return decodeURIComponent(escape(s)); } catch (_) { return s; } } },
    reportError,
    addEventListener: EventTarget.prototype.addEventListener,
    removeEventListener: EventTarget.prototype.removeEventListener,
    dispatchEvent: (e) => { e.target = g; g._fire(e, 2); return !e.defaultPrevented; },
    _fire: EventTarget.prototype._fire,
    _listeners: null,
    parentNode: null,
    getComputedStyleValue: undefined,
    open: () => null,
    close() {},
    focus() {},
    blur() {},
    scrollTo(a, b) { scrollCall(-1, a, b, false); },
    scroll(a, b) { scrollCall(-1, a, b, false); },
    scrollBy(a, b) { scrollCall(-1, a, b, true); },
    alert() {},
    confirm: () => false,
    prompt: () => null,
    fetch,
    Response,
    Request,
    DOMException,
    Blob,
    File,
    Headers,
  };
  // QuickJS has no `Intl`: the forms libraries use, in English.
  if (typeof g.Intl === "undefined") {
    const pad = (n) => String(n).padStart(2, "0");
    const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    class NumberFormat {
      constructor(_locale, o) { this.o = o || {}; }
      format(n) {
        const o = this.o;
        let v = Number(n);
        if (o.style === "percent") v *= 100;
        const min = o.minimumFractionDigits ?? (o.style === "currency" ? 2 : 0);
        const max = Math.max(min, o.maximumFractionDigits ?? (o.style === "currency" ? 2 : 3));
        let text = v.toFixed(max);
        if (max > min) text = text.replace(/(\.\d*?)0+$/, "$1").replace(/\.$/, "");
        if (min > 0 && !text.includes(".")) text += "." + "0".repeat(min);
        if (o.useGrouping !== false) {
          const [i, f] = text.split(".");
          text = i.replace(/\B(?=(\d{3})+(?!\d))/g, ",") + (f ? "." + f : "");
        }
        if (o.style === "percent") text += "%";
        if (o.style === "currency") text = (o.currency === "EUR" ? "€" : o.currency === "GBP" ? "£" : "$") + text;
        return text;
      }
      formatToParts(n) { return [{ type: "literal", value: this.format(n) }]; }
      resolvedOptions() { return Object.assign({ locale: "en-US", numberingSystem: "latn" }, this.o); }
    }
    class DateTimeFormat {
      constructor(_locale, o) { this.o = o || {}; }
      format(d) {
        d = d === undefined ? new Date() : new Date(d);
        const o = this.o;
        const parts = [];
        if (o.weekday) parts.push(o.weekday === "long" ? DAYS[d.getDay()] : DAYS[d.getDay()].slice(0, 3));
        if (o.month || o.day || o.year || (!o.hour && !o.minute)) {
          const m = o.month === "long" ? MONTHS[d.getMonth()] : o.month === "short" ? MONTHS[d.getMonth()].slice(0, 3) : String(d.getMonth() + 1);
          if (o.month === "long" || o.month === "short") parts.push([m, o.day ? d.getDate() : "", o.year ? d.getFullYear() : ""].filter(String).join(" "));
          else parts.push([m, d.getDate(), d.getFullYear()].join("/"));
        }
        if (o.hour || o.minute || o.timeStyle) {
          const h = d.getHours();
          const twelve = o.hour12 !== false && o.hourCycle !== "h23";
          parts.push(twelve ? ((h % 12) || 12) + ":" + pad(d.getMinutes()) + (o.second ? ":" + pad(d.getSeconds()) : "") + " " + (h < 12 ? "AM" : "PM") : pad(h) + ":" + pad(d.getMinutes()) + (o.second ? ":" + pad(d.getSeconds()) : ""));
        }
        return parts.join(", ");
      }
      formatToParts(d) { return [{ type: "literal", value: this.format(d) }]; }
      resolvedOptions() { return { locale: "en-US", calendar: "gregory", numberingSystem: "latn", timeZone: "UTC" }; }
    }
    g.Intl = {
      NumberFormat,
      DateTimeFormat,
      Collator: class { compare(a, b) { return String(a).localeCompare(String(b)); } resolvedOptions() { return { locale: "en-US" }; } },
      PluralRules: class { select(n) { return n === 1 ? "one" : "other"; } resolvedOptions() { return { locale: "en-US" }; } },
      RelativeTimeFormat: class { format(v, unit) { return v < 0 ? -v + " " + unit + (v === -1 ? "" : "s") + " ago" : "in " + v + " " + unit + (v === 1 ? "" : "s"); } },
      ListFormat: class { format(list) { return Array.from(list).join(", "); } },
      Segmenter: class { segment(s) { return Array.from(String(s), (segment, index) => ({ segment, index, isWordLike: /\w/.test(segment) })); } },
      getCanonicalLocales: (l) => (l ? [].concat(l) : []),
      supportedValuesOf: () => [],
    };
  }
  for (const name of Object.keys(htmlClasses)) win["HTML" + name + "Element"] = htmlClasses[name];
  win.HTMLAnchorElement = htmlClasses.Anchor;
  win.HTMLImageElement = htmlClasses.Image;
  // `new Image(width, height)`.
  win.Image = function Image(width, height) {
    const img = document.createElement("img");
    if (width !== undefined) img.width = width;
    if (height !== undefined) img.height = height;
    return img;
  };
  win.Image.prototype = htmlClasses.Image.prototype;
  win.HTMLTextAreaElement = htmlClasses.TextArea;
  win.HTMLIFrameElement = htmlClasses.IFrame;
  win.HTMLMediaElement = htmlClasses.Media;
  win.HTMLVideoElement = htmlClasses.Video;
  win.HTMLAudioElement = htmlClasses.Audio;
  win.MediaError = MediaError;
  win.TimeRanges = TimeRanges;
  // `new Audio(url)`: an <audio> element, loading at once.
  win.Audio = function Audio(src) {
    const a = document.createElement("audio");
    a.preload = "auto";
    if (src !== undefined) a.src = src;
    return a;
  };
  win.Audio.prototype = htmlClasses.Audio.prototype;
  // Descriptors, not values: `innerWidth` and `scrollY` stay live getters.
  for (const [k, d] of Object.entries(Object.getOwnPropertyDescriptors(win))) {
    try { Object.defineProperty(g, k, { ...d, configurable: true }); } catch (_) { try { g[k] = win[k]; } catch (_) {} }
  }
  watchDrags();

  // ------------------------------------------------ what the host calls
  // A window event, at the node the host found under it (`target`), with the
  // interpreter's record (`r`).
  function trusted(type, r) {
    const init = { bubbles: true, cancelable: true, clientX: r.x, clientY: r.y, screenX: r.x, screenY: r.y, pageX: r.x, pageY: r.y, offsetX: r.local_x, offsetY: r.local_y, button: r.button ?? 0, buttons: (r.button ?? 0) === 0 && /down|move/.test(type) ? 1 : 0, shiftKey: !!r.shift, ctrlKey: !!r.control, altKey: !!r.alt, metaKey: !!r.meta, key: r.key, deltaX: r.delta_x, deltaY: r.delta_y };
    let e;
    if (r.drag) e = new DragEvent(type, { ...init, dataTransfer: dataTransferOf(r.drag, type) });
    else if (/^pointer/.test(type)) e = new PointerEvent(type, init);
    else if (/^(click|dblclick|auxclick|contextmenu|mouse)/.test(type)) e = new MouseEvent(type, init);
    else if (type === "wheel") e = new WheelEvent(type, init);
    else if (/^key/.test(type)) e = new KeyboardEvent(type, init);
    else if (/^(focus|blur)/.test(type)) e = new FocusEvent(type, { bubbles: /in|out/.test(type) });
    else if (type === "input" || type === "beforeinput") e = new InputEvent(type, init);
    else if (/^animation/.test(type)) e = new AnimationEvent(type, { bubbles: true, animationName: r.name, elapsedTime: r.elapsed, cancelable: false });
    else if (/^transition/.test(type)) e = new TransitionEvent(type, { bubbles: true, propertyName: r.name, elapsedTime: r.elapsed, cancelable: false });
    else e = new Event(type, init);
    if (/^(mouseenter|mouseleave|pointerenter|pointerleave|focus|blur|load|scroll)$/.test(type)) e.bubbles = false;
    e.isTrusted = true;
    return e;
  }

  function settle() {
    if (caretDirty) paintCaret();
    // Promise jobs run on the host's side (drain_jobs) after each entry.
    flush();
  }
  // Heard so that the window sends them: the end of a drag that selected text.
  document.addEventListener("mouseup", () => {});

  // The list a <select> opens (Blitz draws none): the options under the
  // field, the chosen one marked; a click picks, as a person picks in a
  // browser (`input`, then `change`, bubbling); Escape or a click elsewhere
  // closes it. Arrow keys on the focused field change the choice.
  let openList = null;
  function closeSelect() {
    if (!openList) return;
    openList.remove();
    openList = null;
  }
  function pick(select, option) {
    if (option.disabled || option.selected) return;
    select.value = option.value;
    select.dispatchEvent(new Event("input", { bubbles: true }));
    select.dispatchEvent(new Event("change", { bubbles: true }));
  }
  function openSelect(select) {
    closeSelect();
    const r = select.getBoundingClientRect();
    const list = document.createElement("div");
    list.setAttribute("data-rustx-select-list", "");
    list.setAttribute("role", "listbox");
    const below = (g.innerHeight || 600) - r.bottom;
    const place = below >= 160 || below >= r.top ? `top:${r.bottom + 4}px;max-height:${Math.max(120, below - 12)}px` : `bottom:${(g.innerHeight || 600) - r.top + 4}px;max-height:${Math.max(120, r.top - 12)}px`;
    list.setAttribute("style", `position:fixed;left:${r.left}px;min-width:${r.width}px;${place}`);
    for (const option of select.options) {
      const item = document.createElement("div");
      item.setAttribute("data-rustx-option", "");
      item.setAttribute("role", "option");
      if (option.selected) item.setAttribute("aria-selected", "true");
      if (option.disabled) item.setAttribute("aria-disabled", "true");
      item.textContent = option.label;
      item.addEventListener("mousedown", (e) => { e.preventDefault(); e.stopPropagation(); });
      item.addEventListener("click", (e) => { e.stopPropagation(); closeSelect(); pick(select, option); });
      list.appendChild(item);
    }
    document.body.appendChild(list);
    openList = list;
  }
  document.addEventListener("mousedown", (e) => {
    const t = e.target;
    if (openList && t && openList.contains(t)) return;
    let select = null;
    for (let n = t; n; n = n.parentNode) if (n.localName === "select") { select = n; break; }
    const wasOpen = openList;
    closeSelect();
    if (select && !select.disabled && !select.multiple && !wasOpen) {
      select.focus?.();
      openSelect(select);
    }
  }, true);
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && openList) { closeSelect(); return; }
    const select = document.activeElement;
    if (!select || select.localName !== "select" || select.multiple) return;
    const options = select.options.filter((o) => !o.disabled);
    const at = options.indexOf(select.options[select.selectedIndex]);
    const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (step && options.length) {
      e.preventDefault();
      closeSelect();
      pick(select, options[Math.min(options.length - 1, Math.max(0, at + step))]);
    } else if ((e.key === "Enter" || e.key === " ") && !openList) {
      e.preventDefault();
      openSelect(select);
    }
  }, true);

  const bridge = {
    // The runtime's `fm`: React mounts `name` in the container `id`.
    mount(id, name, props, children) {
      const react = g.__rustx_react;
      if (!react) {
        host.log("error", "a node React owns was rendered, and the page has no window.__rustx_react");
        return;
      }
      const P = g.__rustx_profile;
      const t0 = P && host.now();
      const container = adopt(id);
      const given = [revive(JSON.parse(props)), revive(JSON.parse(children))];
      const t1 = P && host.now();
      if (react.mount(name, container, given[0], given[1]) === false)
        host.log("error", "the page has no React component named '" + name + "'");
      const t2 = P && host.now();
      settle();
      if (P && host.now() - t0 > 2)
        host.log("warn", `profile: mount ${name} ${props.length + children.length} bytes: parse ${(t1 - t0).toFixed(1)} ms, React ${(t2 - t1).toFixed(1)} ms, settle ${(host.now() - t2).toFixed(1)} ms`);
    },
    unmount(id) {
      const node = nodeById(id);
      if (g.__rustx_react && node) g.__rustx_react.unmount(node);
      if (node) adoptedRoots.delete(node);
      settle();
    },
    event(target, type, record) {
      // A `contenteditable` the `.rsx` made: seen from here at its first event.
      const node = nodeById(target) ?? (host.tag(target) ? rustNode(target) : undefined);
      if (!node) return;
      const r = JSON.parse(record);
      if (node.nodeType === 1 && (type === "input" || type === "change")) node._live.value = r.value;
      if (type === "input" && "checked" in r && (node.type === "checkbox" || node.type === "radio")) node._live.checked = r.checked;
      if (type === "focus" || type === "focusin") setActive(node);
      const a = g.__rustx_profile && host.now();
      const event = trusted(type, r);
      node.dispatchEvent(event);
      // What the window does when the page did not prevent it, in an editing host.
      if (!event.defaultPrevented) {
        if (type === "keydown") editByKey(event);
        else if (type === "click") { pickFilesFor(node); submitFor(node); }
        else if (type === "mousedown" || type === "mouseup") editByPointer(node, type, r);
      }
      const b = g.__rustx_profile && host.now();
      settle();
      if (g.__rustx_profile && host.now() - a > 2) host.log("warn", `profile: event ${type} on <${(node.localName || "#")}${node.className ? "." + String(node.className).split(" ")[0] : ""}> dispatch ${(b - a).toFixed(1)} ms, settle ${(host.now() - b).toFixed(1)} ms`);
    },
    // Due timers and animation frames. Returns ms to the next one, or -1.
    // `budget`: the ms the timers may take this frame; the due timers left
    // when it is spent (at least one runs) wait for the next frame, so a
    // burst of them never holds the window's paint.
    tick(now, budget) {
      // Sources that ended, contexts whose state changed (js/audio.js).
      if (g.__rustx_audio_events) g.__rustx_audio_events();
      // Media elements: GStreamer's news, the newest frames.
      mediaTick(now);
      // <video> showing a MediaStream: a camera's, a canvas's (js/streams.js).
      if (g.__rustx_streams_tick) g.__rustx_streams_tick(now);
      // The window was resized: `resize` on the window, and the media
      // queries that changed hear `change`.
      // The system's theme changed: `prefers-color-scheme` queries hear it.
      const dark = host.prefersDark();
      if (lastDark !== null && dark !== lastDark) recheckMedia();
      lastDark = dark;
      const size = host.viewport();
      if (size[0] !== lastSize[0] || size[1] !== lastSize[1]) {
        const first = lastSize[0] === -1;
        lastSize = size;
        if (!first) {
          recheckMedia();
          try { g.dispatchEvent(new Event("resize")); } catch (e) { reportError(e); }
        }
      }
      const P = g.__rustx_profile;
      const clock = P ? () => host.now() : null;
      const where = (fn) => (fn.name || "anonymous") + " " + String(fn).slice(0, 80).replace(/\s+/g, " ");
      let t0 = P && clock();
      const due = frames;
      frames = [];
      for (const fn of due) {
        const a = P && clock();
        try { fn(now); } catch (e) { reportError(e); }
        if (P && clock() - a > 2) host.log("warn", `profile: rAF ${(clock() - a).toFixed(1)} ms: ${where(fn)}`);
      }
      const deadline = budget > 0 ? host.now() + budget : Infinity;
      let ran = 0, deferred = false;
      for (const [id, t] of Array.from(timers)) {
        if (t.at > now) continue;
        if (ran > 0 && host.now() > deadline) { deferred = true; break; }
        ran++;
        if (t.repeat) t.at = now + Math.max(1, t.ms);
        else timers.delete(id);
        const a = P && clock();
        try { t.fn(...(t.args || [])); } catch (e) { reportError(e); }
        if (P && clock() - a > 2) host.log("warn", `profile: ${t.repeat ? "interval" : "timeout"} ${t.ms}ms took ${(clock() - a).toFixed(1)} ms: ${where(t.fn)}`);
      }
      const t1 = P && clock();
      checkResizes();
      const t2 = P && clock();
      // A caret on show follows what the frame moved (a scroll, a reflow).
      if (caretAt && caretAt !== "display:none") caretDirty = true;
      settle();
      const t3 = P && clock();
      checkImages(now);
      // After the DOM's commands: the canvas exists in the window by now.
      flushCanvases();
      if (P) {
        const t4 = clock();
        if (t4 - t0 > 2) host.log("warn", `profile: tick ${(t4 - t0).toFixed(1)} ms: callbacks ${(t1 - t0).toFixed(1)} (${due.length} rAF, ${timers.size} timers), resizes ${(t2 - t1).toFixed(1)}, settle ${(t3 - t2).toFixed(1)}, canvases ${(t4 - t3).toFixed(1)}`);
      }
      let next = deferred ? 0 : frames.length ? 16 : -1;
      if (pendingImages.size) next = next < 0 ? 50 : Math.min(next, 50);
      for (const t of timers.values()) {
        const ms = Math.max(0, t.at - host.now());
        if (next < 0 || ms < next) next = ms;
      }
      return next;
    },
    flush,
    known: (id) => nodeById(id) !== undefined,
  };

  // The runtime's `{__rustx_cb: n}`: a function that calls its closure.
  function revive(value) {
    if (Array.isArray(value)) return value.map(revive);
    if (value === null || typeof value !== "object") return value;
    if ("__rustx_cb" in value) {
      const id = value.__rustx_cb;
      const fn = (...args) => {
        flush();
        const answer = host.callback(id, JSON.stringify(args.map((a) => wire(a, 0))));
        return answer === undefined || answer === "null" ? undefined : JSON.parse(answer);
      };
      // Its number, so the runtime can tell two renders' same function apart.
      fn.__rustx_cb = id;
      return fn;
    }
    return Object.fromEntries(Object.entries(value).map(([name, each]) => [name, revive(each)]));
  }
  function wire(value, depth) {
    if (value === null || value === undefined) return null;
    const t = typeof value;
    if (t === "number" || t === "string" || t === "boolean") return value;
    if (t !== "object" || depth > 8 || value instanceof Node) return null;
    if (Array.isArray(value)) return value.map((v) => wire(v, depth + 1));
    if (value instanceof Event || ("nativeEvent" in value && "target" in value)) {
      const target = value.target || {};
      return { kind: String(value.type || ""), value: target.value ?? "", checked: !!target.checked, key: value.key || "", x: value.clientX || 0, y: value.clientY || 0 };
    }
    const proto = Object.getPrototypeOf(value);
    if (proto !== Object.prototype && proto !== null) return null;
    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, wire(v, depth + 1)]));
  }

  g.__rustx_js = bridge;

  // The application's Rust functions, as the webview's interpreter gives
  // them: a synchronous one answers here and now (same thread); an
  // asynchronous one answers later through `settle`.
  let calls = 0;
  const waiting = new Map();
  g.__rustx = {
    natives(names, asynchronous) {
      for (const name of asynchronous || []) {
        g[name] = (...args) =>
          new Promise((resolve, reject) => {
            const id = ++calls;
            waiting.set(id, { resolve, reject });
            host.ipc(JSON.stringify({ t: "call", id, name, args: args.map((a) => wire(a, 0)) }));
          });
      }
      for (const name of names || []) {
        g[name] = (...args) => {
          flush();
          const answer = JSON.parse(host.native(name, JSON.stringify(args.map((a) => wire(a, 0)))));
          if ("err" in answer) throw new Error(answer.err);
          return answer.ok;
        };
      }
    },
    settle(id, ok, value) {
      const call = waiting.get(id);
      if (!call) return;
      waiting.delete(id);
      if (ok) call.resolve(value);
      else call.reject(new Error(String(value)));
    },
  };
  g.ipc = { postMessage: (message) => host.ipc(String(message)) };
  g.__rustx_origin = "rustx://app";
})();
