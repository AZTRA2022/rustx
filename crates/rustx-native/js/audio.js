// The Web Audio API for the native window: the classes a page sees, over
// `host.audio` (src/audio.rs, on the web-audio-api crate). Evaluated after
// dom.js, whose EventTarget, Event and DOMException it extends.
//
// The graph and its rendering are Rust's; a node here holds its number.
// An AudioBuffer's samples are the page's own Float32Arrays, copied to the
// graph when a source or a convolver takes the buffer.
"use strict";
(function () {
  const g = globalThis;
  const host = g.__host;
  if (!host || !host.audio) return;
  const A = host.audio;

  // The crate's message ("IndexSizeError: ...") as the DOMException a
  // browser throws, or a TypeError / RangeError.
  function rethrow(e) {
    const message = String((e && e.message) || e);
    const m = /^(\w+Error): ([\s\S]*)$/.exec(message);
    if (m && m[1] === "TypeError") throw new TypeError(m[2]);
    if (m && m[1] === "RangeError") throw new RangeError(m[2]);
    if (m) throw new DOMException(m[2], m[1]);
    // A panic of the crate without a name: a value out of the spec's range.
    throw new DOMException(message, /range|bound|must be/i.test(message) ? "NotSupportedError" : "InvalidStateError");
  }
  function call(fn, ...args) {
    try { return fn(...args); } catch (e) { rethrow(e); }
  }
  const f32 = (data) => (data instanceof Float32Array ? data : new Float32Array(data)).slice().buffer;
  const finite = (v, what) => {
    const n = Number(v);
    if (!Number.isFinite(n)) throw new TypeError(`${what} is not a finite number`);
    return n;
  };

  // ------------------------------------------------------------- AudioParam
  class AudioParam {
    constructor(node, name) {
      this._node = node; this._name = name;
      const [def, min, max, rate] = call(A.param, node._id, name, "describe", [], null);
      this._default = def; this._min = min; this._max = max; this._rate = rate === 1 ? "k-rate" : "a-rate";
    }
    _do(method, args, curve) { call(A.param, this._node._id, this._name, method, args, curve || null); return this; }
    get value() { return call(A.param, this._node._id, this._name, "value", [], null)[0]; }
    set value(v) { this._do("set", [finite(v, "value")]); }
    get defaultValue() { return this._default; }
    get minValue() { return this._min; }
    get maxValue() { return this._max; }
    get automationRate() { return this._rate; }
    set automationRate(v) { this._do("automationRate", [v === "k-rate" ? 1 : 0]); this._rate = v === "k-rate" ? "k-rate" : "a-rate"; }
    setValueAtTime(v, t) { return this._do("setValueAtTime", [finite(v, "value"), finite(t, "startTime")]); }
    linearRampToValueAtTime(v, t) { return this._do("linearRampToValueAtTime", [finite(v, "value"), finite(t, "endTime")]); }
    exponentialRampToValueAtTime(v, t) {
      if (Number(v) === 0) throw new RangeError("an exponential ramp cannot reach 0");
      return this._do("exponentialRampToValueAtTime", [finite(v, "value"), finite(t, "endTime")]);
    }
    setTargetAtTime(v, t, c) { return this._do("setTargetAtTime", [finite(v, "target"), finite(t, "startTime"), finite(c, "timeConstant")]); }
    setValueCurveAtTime(values, t, d) { return this._do("setValueCurveAtTime", [finite(t, "startTime"), finite(d, "duration")], f32(values)); }
    cancelScheduledValues(t) { return this._do("cancelScheduledValues", [finite(t, "cancelTime")]); }
    cancelAndHoldAtTime(t) { return this._do("cancelAndHoldAtTime", [finite(t, "cancelTime")]); }
  }

  // ------------------------------------------------------------ AudioBuffer
  class AudioBuffer {
    constructor(options) {
      const o = options || {};
      const channels = o.numberOfChannels === undefined ? 1 : Number(o.numberOfChannels);
      const length = Number(o.length), rate = Number(o.sampleRate);
      if (!(channels >= 1 && channels <= 32)) throw new DOMException("numberOfChannels must be 1 to 32", "NotSupportedError");
      if (!(length >= 1)) throw new DOMException("length must be at least 1", "NotSupportedError");
      if (!(rate >= 3000 && rate <= 768000)) throw new DOMException("sampleRate must be 3000 to 768000", "NotSupportedError");
      this._data = o._data || Array.from({ length: channels }, () => new Float32Array(length));
      this._rate = rate;
    }
    get sampleRate() { return this._rate; }
    get length() { return this._data[0].length; }
    get duration() { return this.length / this._rate; }
    get numberOfChannels() { return this._data.length; }
    _channel(i) {
      const c = this._data[i >>> 0];
      if (!c || i < 0) throw new DOMException("no such channel", "IndexSizeError");
      return c;
    }
    getChannelData(i) { return this._channel(i); }
    copyFromChannel(dest, i, start = 0) {
      const c = this._channel(i);
      dest.set(c.subarray(start, start + Math.max(0, Math.min(dest.length, c.length - start))));
    }
    copyToChannel(src, i, start = 0) {
      const c = this._channel(i);
      c.set(src.subarray(0, Math.max(0, Math.min(src.length, c.length - start))), start);
    }
    _buffers() { return this._data.map((c) => c.slice().buffer); }
  }
  const bufferFrom = (channels, rate) => new AudioBuffer({ length: 1, sampleRate: rate, _data: channels.map((b) => new Float32Array(b)) });

  // --------------------------------------------------------------- AudioNode
  const COUNT_MODES = ["max", "clamped-max", "explicit"];
  const INTERPRETATIONS = ["speakers", "discrete"];
  const nodes = new Map(); // id -> node, for `ended`
  // A node the page no longer holds is dropped from the table; the graph
  // keeps what still sounds.
  const registry = typeof FinalizationRegistry === "function" ? new FinalizationRegistry((id) => { try { A.release(id); } catch (_) {} }) : null;

  class AudioNode extends EventTarget {
    constructor(context, id, params) {
      super();
      if (!(context instanceof BaseAudioContext)) throw new TypeError("the first argument must be a BaseAudioContext");
      this._context = context; this._id = id;
      for (const name of params || []) Object.defineProperty(this, name, { value: new AudioParam(this, name), enumerable: true });
      if (registry && !(this instanceof AudioDestinationNode)) registry.register(this, id);
    }
    _shape() { return call(A.shape, this._id); }
    get context() { return this._context; }
    get numberOfInputs() { return this._shape()[0]; }
    get numberOfOutputs() { return this._shape()[1]; }
    get channelCount() { return this._shape()[2]; }
    set channelCount(v) { call(A.channels, this._id, Number(v), -1, -1); }
    get channelCountMode() { return COUNT_MODES[this._shape()[3]]; }
    set channelCountMode(v) { const i = COUNT_MODES.indexOf(v); if (i >= 0) call(A.channels, this._id, 0, i, -1); }
    get channelInterpretation() { return INTERPRETATIONS[this._shape()[4]]; }
    set channelInterpretation(v) { const i = INTERPRETATIONS.indexOf(v); if (i >= 0) call(A.channels, this._id, 0, -1, i); }
    connect(dest, output = 0, input = 0) {
      if (dest instanceof AudioParam) {
        if (dest._node._context !== this._context) throw new DOMException("the param belongs to another context", "InvalidAccessError");
        call(A.connect, this._id, dest._node._id, Number(output), 0, dest._name);
        return undefined;
      }
      if (!(dest instanceof AudioNode)) throw new TypeError("connect() takes an AudioNode or an AudioParam");
      if (dest._context !== this._context) throw new DOMException("the node belongs to another context", "InvalidAccessError");
      call(A.connect, this._id, dest._id, Number(output), Number(input), undefined);
      return dest;
    }
    disconnect(dest, output) {
      if (dest === undefined) return void call(A.disconnect, this._id, -1, -1, undefined);
      if (typeof dest === "number") return void call(A.disconnect, this._id, -1, dest, undefined);
      if (dest instanceof AudioParam) return void call(A.disconnect, this._id, dest._node._id, output === undefined ? -1 : Number(output), dest._name);
      call(A.disconnect, this._id, dest._id, output === undefined ? -1 : Number(output), undefined);
    }
  }
  // Applies the common options of a node's constructor.
  function channelOptions(node, o) {
    if (!o) return;
    if (o.channelCount !== undefined) node.channelCount = o.channelCount;
    if (o.channelCountMode !== undefined) node.channelCountMode = o.channelCountMode;
    if (o.channelInterpretation !== undefined) node.channelInterpretation = o.channelInterpretation;
  }
  function paramOptions(node, o, names) {
    if (!o) return;
    for (const n of names) if (o[n] !== undefined) node[n].value = o[n];
  }

  class AudioDestinationNode extends AudioNode {
    get maxChannelCount() { return this._max; }
  }
  class AudioListener {
    constructor(node) {
      for (const n of ["positionX", "positionY", "positionZ", "forwardX", "forwardY", "forwardZ", "upX", "upY", "upZ"]) Object.defineProperty(this, n, { value: new AudioParam(node, n), enumerable: true });
    }
    setPosition(x, y, z) { this.positionX.value = x; this.positionY.value = y; this.positionZ.value = z; }
    setOrientation(x, y, z, ux, uy, uz) { this.forwardX.value = x; this.forwardY.value = y; this.forwardZ.value = z; this.upX.value = ux; this.upY.value = uy; this.upZ.value = uz; }
  }

  class AudioScheduledSourceNode extends AudioNode {
    constructor(context, id, params) {
      super(context, id, params);
      this._onended = null; this._started = false;
      nodes.set(id, new WeakRef(this));
      call(A.watchEnded, id);
    }
    get onended() { return this._onended; }
    set onended(fn) {
      if (this._onended) this.removeEventListener("ended", this._onended);
      this._onended = typeof fn === "function" ? fn : null;
      if (this._onended) this.addEventListener("ended", this._onended);
    }
    start(when = 0) {
      if (this._started) throw new DOMException("start() was already called", "InvalidStateError");
      if (Number(when) < 0) throw new RangeError("when must not be negative");
      this._started = true;
      call(A.start, this._id, Number(when), 0, -1);
    }
    stop(when = 0) {
      if (!this._started) throw new DOMException("stop() before start()", "InvalidStateError");
      if (Number(when) < 0) throw new RangeError("when must not be negative");
      call(A.stop, this._id, Number(when));
    }
  }

  class GainNode extends AudioNode {
    constructor(context, options) {
      super(context, call(A.create, context._id, "gain", []), ["gain"]);
      paramOptions(this, options, ["gain"]); channelOptions(this, options);
    }
  }
  const OSC_TYPES = ["sine", "square", "sawtooth", "triangle"];
  class OscillatorNode extends AudioScheduledSourceNode {
    constructor(context, options) {
      super(context, call(A.create, context._id, "oscillator", []), ["frequency", "detune"]);
      this._type = "sine";
      const o = options || {};
      if (o.periodicWave) this.setPeriodicWave(o.periodicWave);
      else if (o.type) this.type = o.type;
      paramOptions(this, o, ["frequency", "detune"]); channelOptions(this, o);
    }
    get type() { return this._type; }
    set type(v) {
      if (v === "custom") throw new DOMException("set a custom wave with setPeriodicWave", "InvalidStateError");
      if (!OSC_TYPES.includes(v)) return;
      call(A.set, this._id, "type", 0, v, undefined, 0);
      this._type = v;
    }
    setPeriodicWave(wave) {
      call(A.set, this._id, "periodicWave", wave._noNormalize ? 1 : 0, undefined, [f32(wave._real), f32(wave._imag)], 0);
      this._type = "custom";
    }
  }
  class PeriodicWave {
    constructor(context, options) {
      const o = options || {};
      const n = (o.real || o.imag || [0, 0]).length;
      this._real = o.real ? Float32Array.from(o.real) : new Float32Array(n);
      this._imag = o.imag ? Float32Array.from(o.imag) : new Float32Array(n);
      if (this._real.length !== this._imag.length || this._real.length < 2) throw new DOMException("real and imag must have the same length, at least 2", "IndexSizeError");
      this._noNormalize = !!o.disableNormalization;
    }
  }
  class AudioBufferSourceNode extends AudioScheduledSourceNode {
    constructor(context, options) {
      super(context, call(A.create, context._id, "bufferSource", []), ["playbackRate", "detune"]);
      const o = options || {};
      this._buffer = null; this._loop = false; this._loopStart = 0; this._loopEnd = 0;
      if (o.buffer) this.buffer = o.buffer;
      if (o.loop !== undefined) this.loop = o.loop;
      if (o.loopStart !== undefined) this.loopStart = o.loopStart;
      if (o.loopEnd !== undefined) this.loopEnd = o.loopEnd;
      paramOptions(this, o, ["playbackRate", "detune"]); channelOptions(this, o);
    }
    get buffer() { return this._buffer; }
    set buffer(b) {
      if (b !== null && !(b instanceof AudioBuffer)) throw new TypeError("buffer must be an AudioBuffer or null");
      if (this._buffer && b) throw new DOMException("the buffer was already set", "InvalidStateError");
      this._buffer = b;
      call(A.set, this._id, "buffer", 0, undefined, b ? b._buffers() : undefined, b ? b.sampleRate : 0);
    }
    get loop() { return this._loop; }
    set loop(v) { this._loop = !!v; call(A.set, this._id, "loop", this._loop ? 1 : 0, undefined, undefined, 0); }
    get loopStart() { return this._loopStart; }
    set loopStart(v) { this._loopStart = Number(v); call(A.set, this._id, "loopStart", this._loopStart, undefined, undefined, 0); }
    get loopEnd() { return this._loopEnd; }
    set loopEnd(v) { this._loopEnd = Number(v); call(A.set, this._id, "loopEnd", this._loopEnd, undefined, undefined, 0); }
    start(when = 0, offset, duration) {
      if (this._started) throw new DOMException("start() was already called", "InvalidStateError");
      if (Number(when) < 0 || Number(offset) < 0 || Number(duration) < 0) throw new RangeError("when, offset and duration must not be negative");
      this._started = true;
      call(A.start, this._id, Number(when), offset === undefined ? 0 : Number(offset), duration === undefined ? -1 : Number(duration));
    }
  }
  class ConstantSourceNode extends AudioScheduledSourceNode {
    constructor(context, options) {
      super(context, call(A.create, context._id, "constantSource", []), ["offset"]);
      paramOptions(this, options, ["offset"]); channelOptions(this, options);
    }
  }
  const BIQUAD = ["lowpass", "highpass", "bandpass", "notch", "allpass", "peaking", "lowshelf", "highshelf"];
  class BiquadFilterNode extends AudioNode {
    constructor(context, options) {
      super(context, call(A.create, context._id, "biquad", []), ["frequency", "detune", "Q", "gain"]);
      this._type = "lowpass";
      const o = options || {};
      if (o.type) this.type = o.type;
      paramOptions(this, o, ["frequency", "detune", "Q", "gain"]); channelOptions(this, o);
    }
    get type() { return this._type; }
    set type(v) { if (!BIQUAD.includes(v)) return; call(A.set, this._id, "type", 0, v, undefined, 0); this._type = v; }
    getFrequencyResponse(freqs, mag, phase) {
      if (freqs.length !== mag.length || freqs.length !== phase.length) throw new DOMException("the arrays must have the same length", "InvalidAccessError");
      const out = new Float32Array(call(A.get, this._id, "response", Array.from(freqs)));
      mag.set(out.subarray(0, freqs.length)); phase.set(out.subarray(freqs.length));
    }
  }
  class DelayNode extends AudioNode {
    constructor(context, options) {
      const o = options || {};
      const max = o.maxDelayTime === undefined ? 1 : Number(o.maxDelayTime);
      if (!(max > 0 && max < 180)) throw new DOMException("maxDelayTime must be in (0, 180)", "NotSupportedError");
      super(context, call(A.create, context._id, "delay", [max]), ["delayTime"]);
      paramOptions(this, o, ["delayTime"]); channelOptions(this, o);
    }
  }
  class StereoPannerNode extends AudioNode {
    constructor(context, options) {
      super(context, call(A.create, context._id, "stereoPanner", []), ["pan"]);
      paramOptions(this, options, ["pan"]); channelOptions(this, options);
    }
  }
  class DynamicsCompressorNode extends AudioNode {
    constructor(context, options) {
      super(context, call(A.create, context._id, "compressor", []), ["threshold", "knee", "ratio", "attack", "release"]);
      paramOptions(this, options, ["threshold", "knee", "ratio", "attack", "release"]); channelOptions(this, options);
    }
    get reduction() { return new Float32Array(call(A.get, this._id, "reduction", []))[0]; }
  }
  class AnalyserNode extends AudioNode {
    constructor(context, options) {
      super(context, call(A.create, context._id, "analyser", []), []);
      this._fft = 2048; this._min = -100; this._max = -30; this._smoothing = 0.8;
      const o = options || {};
      for (const k of ["fftSize", "minDecibels", "maxDecibels", "smoothingTimeConstant"]) if (o[k] !== undefined) this[k] = o[k];
      channelOptions(this, o);
    }
    get fftSize() { return this._fft; }
    set fftSize(v) {
      v = Number(v);
      if (!(v >= 32 && v <= 32768 && (v & (v - 1)) === 0)) throw new DOMException("fftSize must be a power of two from 32 to 32768", "IndexSizeError");
      call(A.set, this._id, "fftSize", v, undefined, undefined, 0); this._fft = v;
    }
    get frequencyBinCount() { return this._fft / 2; }
    get minDecibels() { return this._min; }
    set minDecibels(v) { if (Number(v) >= this._max) throw new DOMException("minDecibels must be below maxDecibels", "IndexSizeError"); call(A.set, this._id, "minDecibels", Number(v), undefined, undefined, 0); this._min = Number(v); }
    get maxDecibels() { return this._max; }
    set maxDecibels(v) { if (Number(v) <= this._min) throw new DOMException("maxDecibels must be above minDecibels", "IndexSizeError"); call(A.set, this._id, "maxDecibels", Number(v), undefined, undefined, 0); this._max = Number(v); }
    get smoothingTimeConstant() { return this._smoothing; }
    set smoothingTimeConstant(v) { v = Number(v); if (!(v >= 0 && v <= 1)) throw new DOMException("smoothingTimeConstant must be 0 to 1", "IndexSizeError"); call(A.set, this._id, "smoothingTimeConstant", v, undefined, undefined, 0); this._smoothing = v; }
    _into(what, array) { const d = new Float32Array(call(A.get, this._id, what, [])); for (let i = 0; i < Math.min(array.length, d.length); i++) array[i] = d[i]; }
    getFloatFrequencyData(a) { this._into("floatFrequency", a); }
    getFloatTimeDomainData(a) { this._into("floatTime", a); }
    getByteFrequencyData(a) { this._into("byteFrequency", a); }
    getByteTimeDomainData(a) { this._into("byteTime", a); }
  }
  const OVERSAMPLE = ["none", "2x", "4x"];
  class WaveShaperNode extends AudioNode {
    constructor(context, options) {
      super(context, call(A.create, context._id, "waveShaper", []), []);
      this._curve = null; this._oversample = "none";
      const o = options || {};
      if (o.curve) this.curve = o.curve;
      if (o.oversample) this.oversample = o.oversample;
      channelOptions(this, o);
    }
    get curve() { return this._curve; }
    set curve(c) {
      if (c !== null && c.length < 2) throw new DOMException("a curve needs at least 2 values", "InvalidStateError");
      if (this._curve && c) throw new DOMException("the curve was already set", "InvalidStateError");
      this._curve = c ? Float32Array.from(c) : null;
      call(A.set, this._id, "curve", 0, undefined, c ? [f32(c)] : [new ArrayBuffer(0)], 0);
    }
    get oversample() { return this._oversample; }
    set oversample(v) { if (!OVERSAMPLE.includes(v)) return; call(A.set, this._id, "oversample", 0, v, undefined, 0); this._oversample = v; }
  }
  class ConvolverNode extends AudioNode {
    constructor(context, options) {
      super(context, call(A.create, context._id, "convolver", []), []);
      this._buffer = null; this._normalize = true;
      const o = options || {};
      if (o.disableNormalization) this.normalize = false;
      if (o.buffer) this.buffer = o.buffer;
      channelOptions(this, o);
    }
    get buffer() { return this._buffer; }
    set buffer(b) {
      this._buffer = b || null;
      call(A.set, this._id, "buffer", 0, undefined, b ? b._buffers() : undefined, b ? b.sampleRate : 0);
    }
    get normalize() { return this._normalize; }
    set normalize(v) { this._normalize = !!v; call(A.set, this._id, "normalize", v ? 1 : 0, undefined, undefined, 0); }
  }
  class ChannelSplitterNode extends AudioNode {
    constructor(context, options) {
      const n = (options && options.numberOfOutputs) || 6;
      if (!(n >= 1 && n <= 32)) throw new DOMException("numberOfOutputs must be 1 to 32", "IndexSizeError");
      super(context, call(A.create, context._id, "splitter", [n]), []);
    }
  }
  class ChannelMergerNode extends AudioNode {
    constructor(context, options) {
      const n = (options && options.numberOfInputs) || 6;
      if (!(n >= 1 && n <= 32)) throw new DOMException("numberOfInputs must be 1 to 32", "IndexSizeError");
      super(context, call(A.create, context._id, "merger", [n]), []);
    }
  }
  const PANNER_PARAMS = ["positionX", "positionY", "positionZ", "orientationX", "orientationY", "orientationZ"];
  class PannerNode extends AudioNode {
    constructor(context, options) {
      super(context, call(A.create, context._id, "panner", []), PANNER_PARAMS);
      this._s = { panningModel: "equalpower", distanceModel: "inverse", refDistance: 1, maxDistance: 10000, rolloffFactor: 1, coneInnerAngle: 360, coneOuterAngle: 360, coneOuterGain: 0 };
      const o = options || {};
      for (const k of Object.keys(this._s)) if (o[k] !== undefined) this[k] = o[k];
      paramOptions(this, o, PANNER_PARAMS); channelOptions(this, o);
    }
    setPosition(x, y, z) { this.positionX.value = x; this.positionY.value = y; this.positionZ.value = z; }
    setOrientation(x, y, z) { this.orientationX.value = x; this.orientationY.value = y; this.orientationZ.value = z; }
  }
  for (const k of ["panningModel", "distanceModel", "refDistance", "maxDistance", "rolloffFactor", "coneInnerAngle", "coneOuterAngle", "coneOuterGain"]) {
    Object.defineProperty(PannerNode.prototype, k, {
      get() { return this._s[k]; },
      set(v) {
        const text = typeof this._s[k] === "string";
        call(A.set, this._id, k, text ? 0 : Number(v), text ? String(v) : undefined, undefined, 0);
        this._s[k] = text ? String(v) : Number(v);
      },
    });
  }
  class IIRFilterNode extends AudioNode {
    constructor(context, options) {
      const o = options || {};
      const ff = Array.from(o.feedforward || []), fb = Array.from(o.feedback || []);
      if (!ff.length || ff.length > 20 || !fb.length || fb.length > 20) throw new DOMException("feedforward and feedback need 1 to 20 coefficients", "NotSupportedError");
      if (fb[0] === 0) throw new DOMException("feedback[0] must not be 0", "InvalidStateError");
      super(context, call(A.create, context._id, "iir", [ff.length, ...ff, ...fb]), []);
    }
  }
  class MediaStreamAudioDestinationNode extends AudioNode {
    constructor(context, options) {
      if (!(context instanceof AudioContext)) throw new TypeError("a MediaStream destination needs an AudioContext");
      super(context, call(A.streamDestination, context._id), []);
      channelOptions(this, options);
    }
  }

  // ------------------------------------------------------------- contexts
  const contexts = new Map(); // id -> WeakRef(context), for statechange
  class BaseAudioContext extends EventTarget {
    _init(info) {
      const [id, rate, dest, listener, latency, maxChannels] = info;
      this._id = id; this._rate = rate; this._latency = latency;
      this._onstatechange = null;
      contexts.set(id, new WeakRef(this));
      // The destination is the context's, built from its number.
      const d = Object.assign(Object.create(AudioDestinationNode.prototype), new EventTarget());
      d._context = this; d._id = dest; d._max = maxChannels;
      this._destination = d;
      const holder = { _context: this, _id: listener };
      this._listener = new AudioListener(holder);
      this._lastState = this.state;
    }
    get sampleRate() { return this._rate; }
    get currentTime() { return this._closed ? this._closedAt : call(A.info, this._id)[0]; }
    get state() { return this._closed ? "closed" : ["suspended", "running", "closed"][call(A.info, this._id)[1]]; }
    get destination() { return this._destination; }
    get listener() { return this._listener; }
    get onstatechange() { return this._onstatechange; }
    set onstatechange(fn) {
      if (this._onstatechange) this.removeEventListener("statechange", this._onstatechange);
      this._onstatechange = typeof fn === "function" ? fn : null;
      if (this._onstatechange) this.addEventListener("statechange", this._onstatechange);
    }
    createGain() { return new GainNode(this); }
    createOscillator() { return new OscillatorNode(this); }
    createBufferSource() { return new AudioBufferSourceNode(this); }
    createConstantSource() { return new ConstantSourceNode(this); }
    createBiquadFilter() { return new BiquadFilterNode(this); }
    createDelay(max) { return new DelayNode(this, { maxDelayTime: max === undefined ? 1 : max }); }
    createStereoPanner() { return new StereoPannerNode(this); }
    createDynamicsCompressor() { return new DynamicsCompressorNode(this); }
    createAnalyser() { return new AnalyserNode(this); }
    createWaveShaper() { return new WaveShaperNode(this); }
    createConvolver() { return new ConvolverNode(this); }
    createChannelSplitter(n = 6) { return new ChannelSplitterNode(this, { numberOfOutputs: n }); }
    createChannelMerger(n = 6) { return new ChannelMergerNode(this, { numberOfInputs: n }); }
    createPanner() { return new PannerNode(this); }
    createIIRFilter(feedforward, feedback) { return new IIRFilterNode(this, { feedforward, feedback }); }
    createPeriodicWave(real, imag, constraints) { return new PeriodicWave(this, { real, imag, disableNormalization: !!(constraints && constraints.disableNormalization) }); }
    createBuffer(channels, length, rate) { return new AudioBuffer({ numberOfChannels: channels, length, sampleRate: rate }); }
    decodeAudioData(data, success, failure) {
      const p = new Promise((resolve, reject) => {
        if (!(data instanceof ArrayBuffer)) return reject(new TypeError("decodeAudioData takes an ArrayBuffer"));
        try {
          const channels = A.decode(this._id, data.slice(0));
          resolve(bufferFrom(channels, this._rate));
        } catch (e) {
          try { rethrow(e); } catch (err) { reject(err.name === "InvalidStateError" ? new DOMException(err.message, "EncodingError") : err); }
        }
      });
      if (success || failure) p.then(success, failure);
      return p;
    }
  }
  class AudioContext extends BaseAudioContext {
    constructor(options) {
      super();
      const o = options || {};
      const hint = typeof o.latencyHint === "string" ? o.latencyHint : "interactive";
      if (o.sampleRate !== undefined && !(o.sampleRate >= 3000 && o.sampleRate <= 768000)) throw new DOMException("sampleRate must be 3000 to 768000", "NotSupportedError");
      this._init(call(A.context, o.sampleRate ? Number(o.sampleRate) : 0, hint));
    }
    get baseLatency() { return this._latency; }
    get outputLatency() { return this._closed ? 0 : call(A.info, this._id)[2]; }
    getOutputTimestamp() { return { contextTime: this.currentTime, performanceTime: performance.now() }; }
    async resume() { if (this._closed) throw new DOMException("the context is closed", "InvalidStateError"); call(A.control, this._id, "resume"); }
    async suspend() { if (this._closed) throw new DOMException("the context is closed", "InvalidStateError"); call(A.control, this._id, "suspend"); }
    async close() {
      if (this._closed) throw new DOMException("the context is already closed", "InvalidStateError");
      this._closedAt = this.currentTime;
      call(A.control, this._id, "close");
      this._closed = true;
      contexts.delete(this._id);
      this.dispatchEvent(new Event("statechange"));
    }
    createMediaStreamDestination() { return new MediaStreamAudioDestinationNode(this); }
  }
  class OfflineAudioContext extends BaseAudioContext {
    constructor(a, b, c) {
      super();
      const o = typeof a === "object" && a ? a : { numberOfChannels: a, length: b, sampleRate: c };
      const channels = o.numberOfChannels === undefined ? 1 : Number(o.numberOfChannels);
      const length = Number(o.length), rate = Number(o.sampleRate);
      if (!(channels >= 1 && channels <= 32) || !(length >= 1) || !(rate >= 3000 && rate <= 768000)) throw new DOMException("invalid numberOfChannels, length or sampleRate", "NotSupportedError");
      this._length = length; this._rendered = false; this._oncomplete = null;
      this._init(call(A.offline, channels, length, rate));
    }
    get length() { return this._length; }
    get oncomplete() { return this._oncomplete; }
    set oncomplete(fn) {
      if (this._oncomplete) this.removeEventListener("complete", this._oncomplete);
      this._oncomplete = typeof fn === "function" ? fn : null;
      if (this._oncomplete) this.addEventListener("complete", this._oncomplete);
    }
    startRendering() {
      if (this._rendered) return Promise.reject(new DOMException("rendering was already started", "InvalidStateError"));
      this._rendered = true;
      return new Promise((resolve, reject) => {
        // Rendered at once, off the page's frame: a macrotask, as a browser
        // renders on its own thread and resolves later.
        setTimeout(() => {
          try {
            const buffer = bufferFrom(call(A.render, this._id), this._rate);
            const e = new Event("complete");
            e.renderedBuffer = buffer;
            this.dispatchEvent(e);
            resolve(buffer);
          } catch (err) { reject(err); }
        }, 0);
      });
    }
  }

  // What the audio thread reported: `ended` on sources, `statechange` on
  // contexts. Called by dom.js at each tick.
  g.__rustx_audio_events = () => {
    const events = A.events();
    for (const text of events) {
      const [kind, num] = text.split(":");
      const id = Number(num);
      if (kind === "ended") {
        const node = nodes.get(id) && nodes.get(id).deref();
        nodes.delete(id);
        if (node) try { node.dispatchEvent(new Event("ended")); } catch (e) { reportError(e); }
      } else if (kind === "state") {
        const c = contexts.get(id) && contexts.get(id).deref();
        if (c && !c._closed) {
          const now = c.state;
          if (now !== c._lastState) { c._lastState = now; try { c.dispatchEvent(new Event("statechange")); } catch (e) { reportError(e); } }
        }
      } else if (g.__rustx_recorder_event) {
        // `data:`, `stop:`, `error:` of a MediaRecorder (js/streams.js).
        g.__rustx_recorder_event(kind, id);
      }
    }
  };

  Object.assign(g, {
    AudioContext, webkitAudioContext: AudioContext, OfflineAudioContext, webkitOfflineAudioContext: OfflineAudioContext, BaseAudioContext,
    AudioNode, AudioParam, AudioBuffer, AudioDestinationNode, AudioListener, AudioScheduledSourceNode,
    GainNode, OscillatorNode, PeriodicWave, AudioBufferSourceNode, ConstantSourceNode, BiquadFilterNode, DelayNode,
    StereoPannerNode, DynamicsCompressorNode, AnalyserNode, WaveShaperNode, ConvolverNode, ChannelSplitterNode,
    ChannelMergerNode, PannerNode, IIRFilterNode, MediaStreamAudioDestinationNode,
  });
})();
