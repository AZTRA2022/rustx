// `navigator.mediaDevices`, `MediaStream`, `MediaStreamTrack`,
// `MediaRecorder` and `captureStream()` for the native window. Evaluated after
// dom.js (and audio.js when the `audio` feature is on).
//
// Pictures go through `host.streams` (src/usermedia.rs): a camera, or pixels
// read from a canvas or a playing <video>, shown in a <video> whose
// `srcObject` is the stream. Sound goes through `host.audio` (src/audio.rs):
// a microphone's stream, the Web Audio stream nodes, and `MediaRecorder`,
// which encodes WAV, the one format the audio crate writes.
"use strict";
(function () {
  const g = globalThis;
  const host = g.__host;
  if (!host || !host.streams) return;
  const S = host.streams;
  const A = host.audio;

  // The host's message ("NotFoundError: ...") as the DOMException a browser rejects with.
  function named(e, fallback) {
    const message = String((e && e.message) || e);
    const m = /^(\w+Error): ([\s\S]*)$/.exec(message);
    return new DOMException(m ? m[2] : message, m ? m[1] : fallback);
  }
  // `on<type>` then the listeners, as an element's handler attribute is heard.
  function fire(target, type, props) {
    const e = new Event(type);
    if (props) Object.assign(e, props);
    const handler = target["on" + type];
    if (typeof handler === "function") try { handler.call(target, e); } catch (x) { reportError(x); }
    target.dispatchEvent(e);
  }
  let serial = 0;
  const uuid = () => (g.crypto && g.crypto.randomUUID ? g.crypto.randomUUID() : "rustx-track-" + ++serial);
  // A constraint's wanted value: `640`, `{ ideal: 640 }`, `{ exact: "id" }`.
  const wanted = (c) => (c && typeof c === "object" ? c.exact ?? c.ideal ?? c.max ?? c.min : c);

  // ------------------------------------------------------------- tracks
  class MediaStreamTrack extends EventTarget {
    constructor(kind, label, source) {
      super();
      this.kind = kind; this.label = label || ""; this.id = uuid();
      this._source = source; this.readyState = "live";
      this.enabled = true; this.muted = false; this.contentHint = "";
      this.onended = null; this.onmute = null; this.onunmute = null;
      source.tracks = (source.tracks || 0) + 1;
    }
    getSettings() { return Object.assign({ deviceId: this._source.device || "" }, this._source.settings || {}); }
    getConstraints() { return this._source.constraints || {}; }
    getCapabilities() { return {}; }
    applyConstraints() { return Promise.resolve(); }
    // A clone shares the device: it is released when the last of them stops.
    clone() { return new MediaStreamTrack(this.kind, this.label, this._source); }
    stop() {
      if (this.readyState === "ended") return;
      this.readyState = "ended";
      if (--this._source.tracks === 0 && this._source.stop) this._source.stop();
    }
    // The device went away (unplugged, taken): `ended`, which stop() does not fire.
    _lost() {
      if (this.readyState === "ended") return;
      this.stop();
      fire(this, "ended");
    }
  }

  class MediaStream extends EventTarget {
    constructor(tracks) {
      super();
      this.id = uuid(); this._tracks = [];
      this.onaddtrack = null; this.onremovetrack = null;
      for (const t of tracks instanceof MediaStream ? tracks.getTracks() : tracks || []) this.addTrack(t);
    }
    get active() { return this._tracks.some((t) => t.readyState === "live"); }
    getTracks() { return this._tracks.slice(); }
    getAudioTracks() { return this._tracks.filter((t) => t.kind === "audio"); }
    getVideoTracks() { return this._tracks.filter((t) => t.kind === "video"); }
    getTrackById(id) { return this._tracks.find((t) => t.id === id) || null; }
    addTrack(t) {
      if (!(t instanceof MediaStreamTrack)) throw new TypeError("addTrack needs a MediaStreamTrack");
      if (!this._tracks.includes(t)) this._tracks.push(t);
    }
    removeTrack(t) { this._tracks = this._tracks.filter((x) => x !== t); }
    clone() { return new MediaStream(this._tracks.map((t) => t.clone())); }
  }

  // The audio host's stream of the first live sound track.
  function soundOf(stream) {
    const t = stream && stream.getAudioTracks().find((t) => t.readyState === "live" && t._source.audio !== undefined);
    if (!t) throw new DOMException("the stream has no live sound track", "InvalidStateError");
    return t._source.audio;
  }

  function cameraTrack(c) {
    const device = wanted(c.deviceId) || "";
    let opened;
    try { opened = S.open(String(device), Number(wanted(c.width)) || 0, Number(wanted(c.height)) || 0, Number(wanted(c.frameRate)) || 0); }
    catch (e) { throw named(e, "NotReadableError"); }
    const [id, width, height, frameRate] = opened;
    const label = (S.cameras().find((d) => d[0] === device || !device) || [])[1] || "camera";
    return new MediaStreamTrack("video", label, {
      device, constraints: c, settings: { width, height, frameRate, aspectRatio: width / height },
      stop() { S.stop(id); },
      present(el) { return S.present(id, el._id); },
    });
  }

  function microphoneTrack(c) {
    if (!A) throw new DOMException("listening to a microphone from the page needs the Web Audio API (rustx-native feature `audio`)", "NotSupportedError");
    const device = wanted(c.deviceId) || "";
    let audio;
    try { audio = A.microphone(String(device)); } catch (e) { throw named(e, "NotReadableError"); }
    const label = (A.devices().find((d) => d[0] === "audioinput" && (d[1] === device || !device)) || [])[2] || "microphone";
    return new MediaStreamTrack("audio", label, { device, constraints: c, audio, stop() { A.closeStream(audio); } });
  }

  // A video track whose frames are read from an element's pixels each
  // frame: a canvas, or a <video> being played.
  function pixelsTrack(from, fps, size) {
    let last = -Infinity, asked = false;
    return new MediaStreamTrack("video", "", {
      settings: { frameRate: fps || 0 },
      present(el, now) {
        if (from._id === undefined || (fps === 0 && !asked) || (fps && now - last < 1000 / fps)) return [];
        last = now; asked = false;
        const [w, h] = size();
        if (!w || !h) return [];
        // A 2D canvas hands over what it was told to draw, as getImageData does.
        const pixels = from._ctx && from._ctx.getImageData ? from._ctx.getImageData(0, 0, w, h).data.buffer : host.canvasRead(from._id, 0, 0, w, h);
        S.show(el._id, w, h, pixels);
        return [w, h];
      },
      // `requestFrame()` on a track of `captureStream(0)`.
      frame() { asked = true; host.wake(0); },
    });
  }

  // ------------------------------------------------------------- devices
  class MediaDeviceInfo {
    constructor(kind, deviceId, label, groupId) { this.kind = kind; this.deviceId = deviceId; this.label = label; this.groupId = groupId || ""; }
    toJSON() { return { deviceId: this.deviceId, kind: this.kind, label: this.label, groupId: this.groupId }; }
  }
  class MediaDevices extends EventTarget {
    constructor() { super(); this.ondevicechange = null; }
    async enumerateDevices() {
      const out = S.cameras().map(([id, label]) => new MediaDeviceInfo("videoinput", id, label, ""));
      if (A) for (const [kind, id, label, group] of A.devices()) if (kind !== "videoinput") out.push(new MediaDeviceInfo(kind, id, label, group));
      return out;
    }
    getSupportedConstraints() { return { deviceId: true, width: true, height: true, frameRate: true, aspectRatio: true }; }
    async getUserMedia(constraints) {
      const c = constraints || {};
      if (!c.audio && !c.video) throw new TypeError("getUserMedia needs audio or video");
      const tracks = [];
      try {
        if (c.video) tracks.push(cameraTrack(c.video === true ? {} : c.video));
        if (c.audio) tracks.push(microphoneTrack(c.audio === true ? {} : c.audio));
      } catch (e) {
        for (const t of tracks) t.stop();
        throw e;
      }
      return new MediaStream(tracks);
    }
    // The whole screen (`rustx::os::record`), pictures only: what a
    // browser asks the person to pick, the program has already chosen.
    async getDisplayMedia(constraints) {
      const c = (constraints && typeof constraints.video === "object" && constraints.video) || {};
      let id;
      try { id = S.screen(Number(wanted(c.frameRate)) || 30); } catch (e) { throw named(e, "NotReadableError"); }
      return new MediaStream([new MediaStreamTrack("video", "screen", {
        constraints: c, settings: { displaySurface: "monitor", frameRate: Number(wanted(c.frameRate)) || 30 },
        stop() { S.stop(id); },
        present(el) { return S.present(id, el._id); },
      })]);
    }
  }
  const mediaDevices = new MediaDevices();
  Object.defineProperty(g.navigator, "mediaDevices", { value: mediaDevices, configurable: true });

  // ------------------------------------------------------------- <video srcObject>
  const Media = g.HTMLMediaElement;
  const showing = new Set();
  const play = Media.prototype.play, pause = Media.prototype.pause, load = Media.prototype.load;
  Object.defineProperty(Media.prototype, "srcObject", {
    configurable: true,
    get() { return this.__stream || null; },
    set(stream) {
      if (stream != null && !(stream instanceof MediaStream)) throw new TypeError("srcObject must be a MediaStream");
      const m = this._m();
      if (this.__sound) { this.__sound.close(); this.__sound = null; }
      this.__stream = stream || null;
      m.ready = 0; m.size = [0, 0]; m.error = null;
      if (!stream) { showing.delete(this); this._mediaEvent("emptied"); return; }
      m.network = 1; m.duration = Infinity;
      showing.add(this);
      this._mediaEvent("loadstart");
      if (this.autoplay) this.play().catch(() => {});
      host.wake(0);
    },
  });
  Media.prototype.play = function () {
    if (!this.__stream) return play.call(this);
    const m = this._m();
    const promise = new Promise((resolve, reject) => m.pendingPlay.push({ resolve, reject }));
    if (m.paused) { m.paused = false; this._mediaEvent("play"); }
    // Its sound, played through a context of its own.
    if (!this.__sound && A && g.AudioContext && this.__stream.getAudioTracks().some((t) => t.readyState === "live")) {
      try {
        const context = new g.AudioContext();
        context.createMediaStreamSource(this.__stream).connect(context.destination);
        this.__sound = context;
      } catch (e) { reportError(e); }
    } else if (this.__sound) this.__sound.resume();
    if (m.ready >= 4 || !this.__stream.getVideoTracks().length) { m.ready = 4; this._playing(); }
    host.wake(0);
    return promise;
  };
  Media.prototype.pause = function () {
    if (!this.__stream) return pause.call(this);
    if (this.__sound) this.__sound.suspend();
    const m = this._m();
    for (const p of m.pendingPlay.splice(0)) p.reject(new DOMException("play() was interrupted by pause()", "AbortError"));
    if (!m.paused) { m.paused = true; m.playing = false; this._mediaEvent("pause"); }
  };
  Media.prototype.load = function () {
    if (this.__stream) this.srcObject = null;
    return load.call(this);
  };
  // `captureStream()` of a <video>: its stream's tracks, or the frames it plays.
  Media.prototype.captureStream = function () {
    if (this.__stream) return new MediaStream(this.__stream.getTracks().map((t) => t.clone()));
    return new MediaStream([pixelsTrack(this, undefined, () => [this.videoWidth, this.videoHeight])]);
  };

  g.__rustx_streams_tick = (now) => {
    if (!showing.size) return;
    // Frames are asked for while a picture is still to come.
    let waiting = false;
    for (const el of showing) {
      if (!el.isConnected || !el.__stream) { if (!el.__stream) showing.delete(el); continue; }
      const m = el._m();
      // A paused stream holds its frame, as a browser's does.
      if (m.paused && m.ready >= 2) continue;
      const track = el.__stream.getVideoTracks().find((t) => t.readyState === "live");
      if (!track) continue;
      waiting = true;
      let size;
      try { size = track._source.present(el, now); } catch (e) { reportError(named(e, "NotReadableError")); track._lost(); continue; }
      if (!size || !size.length) continue;
      if (m.size[0] !== size[0] || m.size[1] !== size[1]) {
        const first = m.ready === 0;
        m.size = [size[0], size[1]];
        if (!first) el._mediaEvent("resize");
      }
      if (m.ready === 0) {
        m.ready = 1; el._mediaEvent("loadedmetadata");
        m.ready = 2; el._mediaEvent("loadeddata");
        m.ready = 4; el._mediaEvent("canplay"); el._mediaEvent("canplaythrough");
        if (!m.paused) el._playing();
      }
    }
    if (waiting) host.wake(16);
  };

  // ------------------------------------------------------------- captureStream
  if (g.HTMLCanvasElement) {
    g.HTMLCanvasElement.prototype.captureStream = function (frameRate) {
      const track = pixelsTrack(this, frameRate === undefined ? undefined : Number(frameRate), () => [this.width, this.height]);
      track.requestFrame = () => track._source.frame();
      return new MediaStream([track]);
    };
  }

  // ------------------------------------------------------------- Web Audio
  if (A && g.AudioNode) {
    const call = (f, ...args) => { try { return f(...args); } catch (e) { throw named(e, "InvalidStateError"); } };
    class MediaStreamAudioSourceNode extends g.AudioNode {
      constructor(context, options) {
        const stream = options && options.mediaStream;
        if (!(stream instanceof MediaStream)) throw new TypeError("a MediaStream source needs { mediaStream }");
        super(context, call(A.streamSource, context._id, soundOf(stream)), []);
        this.mediaStream = stream;
      }
    }
    g.AudioContext.prototype.createMediaStreamSource = function (stream) { return new MediaStreamAudioSourceNode(this, { mediaStream: stream }); };
    Object.defineProperty(g.MediaStreamAudioDestinationNode.prototype, "stream", {
      configurable: true,
      get() {
        if (!this.__stream) {
          const audio = call(A.destinationStream, this._id);
          this.__stream = new MediaStream([new MediaStreamTrack("audio", "", { audio, stop() { A.closeStream(audio); } })]);
        }
        return this.__stream;
      },
    });
    g.MediaStreamAudioSourceNode = MediaStreamAudioSourceNode;
  }

  // ------------------------------------------------------------- MediaRecorder
  const recorders = new Map();
  class MediaRecorder extends EventTarget {
    static isTypeSupported(type) { return !!A && (type === "" || /^audio\/wav\b/i.test(String(type))); }
    constructor(stream, options) {
      super();
      if (!(stream instanceof MediaStream)) throw new TypeError("MediaRecorder needs a MediaStream");
      const o = options || {};
      this.stream = stream; this.state = "inactive";
      this.mimeType = o.mimeType || "audio/wav";
      this.audioBitsPerSecond = 0; this.videoBitsPerSecond = 0;
      for (const k of ["ondataavailable", "onstart", "onstop", "onerror", "onpause", "onresume"]) this[k] = null;
      if (!A) throw new DOMException("recording needs the Web Audio API (rustx-native feature `audio`)", "NotSupportedError");
      // A stream with pictures is refused whole: keeping its sound only would
      // hand back a file that is not what was asked for.
      if (stream.getVideoTracks().length || !stream.getAudioTracks().length) throw new DOMException("recording pictures is not written: rustx has no video encoder. Record a stream of sound, or take the frames from a canvas", "NotSupportedError");
      if (!MediaRecorder.isTypeSupported(this.mimeType)) throw new DOMException(`${this.mimeType} is not recorded here; audio/wav is`, "NotSupportedError");
      this.mimeType = "audio/wav";
      try { this._id = A.recorder(soundOf(stream), "audio/wav"); } catch (e) { throw named(e, "NotSupportedError"); }
      recorders.set(this._id, this);
    }
    start(timeslice) {
      if (this.state !== "inactive") throw new DOMException("the recorder has started", "InvalidStateError");
      if (this._id === undefined) throw new DOMException("this recorder has stopped; make a new one", "InvalidStateError");
      try { A.recorderStart(this._id); } catch (e) { throw named(e, "InvalidStateError"); }
      this.state = "recording";
      this._began = Date.now();
      const slice = Number(timeslice);
      if (slice > 0) this._slice = setInterval(() => this._deliver(), Math.max(slice, 10));
      setTimeout(() => fire(this, "start"), 0);
    }
    stop() {
      if (this.state === "inactive") return;
      this.state = "inactive";
      clearInterval(this._slice);
      // The rest is handed over when the audio thread says `stop:`.
      try { A.recorderStop(this._id); } catch (e) { reportError(e); }
    }
    pause() {
      if (this.state === "inactive") throw new DOMException("the recorder is not recording", "InvalidStateError");
      if (this.state === "paused") return;
      this.state = "paused";
      A.recorderPause(this._id, true);
      setTimeout(() => fire(this, "pause"), 0);
    }
    resume() {
      if (this.state === "inactive") throw new DOMException("the recorder is not recording", "InvalidStateError");
      if (this.state === "recording") return;
      this.state = "recording";
      A.recorderPause(this._id, false);
      setTimeout(() => fire(this, "resume"), 0);
    }
    requestData() {
      if (this.state === "inactive") throw new DOMException("the recorder is not recording", "InvalidStateError");
      setTimeout(() => this._deliver(), 0);
    }
    // What was encoded since the last hand-over. The pieces join into one
    // WAV, the header being in the first, as a browser's WebM pieces do.
    _deliver() {
      if (this._id === undefined) return;
      const bytes = A.recorded(this._id);
      fire(this, "dataavailable", { data: new Blob([bytes], { type: "audio/wav" }), timecode: Date.now() - this._began });
    }
  }
  // What the audio thread said of a recorder (`stop:`, `error:`), from js/audio.js.
  g.__rustx_recorder_event = (kind, id) => {
    const r = recorders.get(id);
    if (!r) return;
    if (kind === "stop") {
      r._deliver();
      recorders.delete(id); r._id = undefined; r.state = "inactive";
      clearInterval(r._slice);
      fire(r, "stop");
    } else if (kind === "error") {
      fire(r, "error", { error: new DOMException("the recording failed", "UnknownError") });
    }
  };

  Object.assign(g, { MediaStream, MediaStreamTrack, MediaDevices, MediaDeviceInfo, MediaRecorder });
})();
