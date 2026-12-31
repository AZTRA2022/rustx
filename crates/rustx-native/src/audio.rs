//! The Web Audio API for the native window, on the `web-audio-api` crate:
//! a Rust implementation of the specification, rendered on its own thread
//! and played through cpal (ALSA or PipeWire on Linux, WASAPI on Windows,
//! CoreAudio on macOS).
//!
//! `js/audio.js` defines the classes a page sees (`AudioContext`,
//! `GainNode`, `AudioParam` ...) over `host.audio`, installed here. Contexts,
//! nodes and buffers live in this thread's table under numbers; the page's
//! objects hold the numbers. A buffer's samples are the page's
//! (`getChannelData` hands out a `Float32Array` it may write) and are copied
//! here when a node takes the buffer, as a browser acquires its content.
//!
//! The crate panics where the specification throws (a ramp to zero, an
//! `fftSize` that is not a power of two, a connection between contexts):
//! each call is guarded, and its panic becomes the page's exception.

use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use rquickjs::{ArrayBuffer, Ctx, Exception, Function, Object};
use web_audio_api::context::{
    AudioContext, AudioContextLatencyCategory, AudioContextOptions, AudioContextState,
    BaseAudioContext, OfflineAudioContext,
};
use web_audio_api::media_devices::{
    self, MediaDeviceInfoKind, MediaStreamConstraints, MediaTrackConstraints,
};
use web_audio_api::media_streams::MediaStream;
use web_audio_api::node::{
    AnalyserNode, AudioBufferSourceNode, AudioDestinationNode, AudioNode, AudioScheduledSourceNode,
    BiquadFilterNode, BiquadFilterType, ChannelCountMode, ChannelInterpretation, ChannelMergerNode,
    ChannelSplitterNode, ConstantSourceNode, ConvolverNode, DelayNode, DistanceModelType,
    DynamicsCompressorNode, GainNode, IIRFilterNode, MediaStreamAudioDestinationNode,
    MediaStreamAudioSourceNode, OscillatorNode, OscillatorType, OverSampleType, PannerNode,
    PanningModelType, StereoPannerNode, WaveShaperNode,
};
use web_audio_api::{AudioBuffer, AudioListener, AudioParam, PeriodicWaveOptions};

// One per page, made once: boxing the larger one would buy nothing.
#[allow(clippy::large_enum_variant)]
enum Context {
    Online(AudioContext),
    Offline(OfflineAudioContext),
}

/// `$body` with `$n` the node as a scheduled source (the trait is not
/// object safe), or `$none` for another node.
macro_rules! scheduled {
    ($node:expr, |$n:ident| $body:expr) => {
        match $node {
            Node::Oscillator($n) => $body,
            Node::BufferSource($n) => $body,
            Node::ConstantSource($n) => $body,
            _ => return Err("InvalidStateError: not a source".into()),
        }
    };
}

/// `$body` with `$c` the context as a `BaseAudioContext` (the trait is not
/// object safe).
macro_rules! base {
    ($context:expr, |$c:ident| $body:expr) => {
        match $context {
            Context::Online($c) => $body,
            Context::Offline($c) => $body,
        }
    };
}

enum Node {
    Destination(AudioDestinationNode),
    Listener(AudioListener),
    Gain(GainNode),
    Oscillator(OscillatorNode),
    BufferSource(AudioBufferSourceNode),
    ConstantSource(ConstantSourceNode),
    Biquad(BiquadFilterNode),
    Delay(DelayNode),
    StereoPanner(StereoPannerNode),
    Compressor(DynamicsCompressorNode),
    Analyser(AnalyserNode),
    WaveShaper(WaveShaperNode),
    Convolver(ConvolverNode),
    Splitter(ChannelSplitterNode),
    Merger(ChannelMergerNode),
    Panner(PannerNode),
    Iir(IIRFilterNode),
    StreamDestination(MediaStreamAudioDestinationNode),
    StreamSource(MediaStreamAudioSourceNode),
}

impl Node {
    fn audio(&self) -> Option<&dyn AudioNode> {
        Some(match self {
            Node::Destination(n) => n,
            Node::Listener(_) => return None,
            Node::Gain(n) => n,
            Node::Oscillator(n) => n,
            Node::BufferSource(n) => n,
            Node::ConstantSource(n) => n,
            Node::Biquad(n) => n,
            Node::Delay(n) => n,
            Node::StereoPanner(n) => n,
            Node::Compressor(n) => n,
            Node::Analyser(n) => n,
            Node::WaveShaper(n) => n,
            Node::Convolver(n) => n,
            Node::Splitter(n) => n,
            Node::Merger(n) => n,
            Node::Panner(n) => n,
            Node::Iir(n) => n,
            Node::StreamDestination(n) => n,
            Node::StreamSource(n) => n,
        })
    }

    fn param(&self, name: &str) -> Option<&AudioParam> {
        Some(match (self, name) {
            (Node::Gain(n), "gain") => n.gain(),
            (Node::Oscillator(n), "frequency") => n.frequency(),
            (Node::Oscillator(n), "detune") => n.detune(),
            (Node::BufferSource(n), "playbackRate") => n.playback_rate(),
            (Node::BufferSource(n), "detune") => n.detune(),
            (Node::ConstantSource(n), "offset") => n.offset(),
            (Node::Biquad(n), "frequency") => n.frequency(),
            (Node::Biquad(n), "detune") => n.detune(),
            (Node::Biquad(n), "Q") => n.q(),
            (Node::Biquad(n), "gain") => n.gain(),
            (Node::Delay(n), "delayTime") => n.delay_time(),
            (Node::StereoPanner(n), "pan") => n.pan(),
            (Node::Compressor(n), "threshold") => n.threshold(),
            (Node::Compressor(n), "knee") => n.knee(),
            (Node::Compressor(n), "ratio") => n.ratio(),
            (Node::Compressor(n), "attack") => n.attack(),
            (Node::Compressor(n), "release") => n.release(),
            (Node::Panner(n), "positionX") => n.position_x(),
            (Node::Panner(n), "positionY") => n.position_y(),
            (Node::Panner(n), "positionZ") => n.position_z(),
            (Node::Panner(n), "orientationX") => n.orientation_x(),
            (Node::Panner(n), "orientationY") => n.orientation_y(),
            (Node::Panner(n), "orientationZ") => n.orientation_z(),
            (Node::Listener(l), "positionX") => l.position_x(),
            (Node::Listener(l), "positionY") => l.position_y(),
            (Node::Listener(l), "positionZ") => l.position_z(),
            (Node::Listener(l), "forwardX") => l.forward_x(),
            (Node::Listener(l), "forwardY") => l.forward_y(),
            (Node::Listener(l), "forwardZ") => l.forward_z(),
            (Node::Listener(l), "upX") => l.up_x(),
            (Node::Listener(l), "upY") => l.up_y(),
            (Node::Listener(l), "upZ") => l.up_z(),
            _ => return None,
        })
    }
}

struct Entry {
    context: u32,
    node: Node,
}

#[derive(Default)]
struct Table {
    next: u32,
    contexts: HashMap<u32, Context>,
    nodes: HashMap<u32, Entry>,
    /// `MediaStream`s: a microphone's, a stream destination's.
    streams: HashMap<u32, MediaStream>,
    recorders: HashMap<u32, Recorder>,
}

thread_local! {
    static GUARDED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TABLE: RefCell<Table> = RefCell::new(Table { next: 1, ..Default::default() });
}

/// What happened on the audio thread since the page last asked: a source
/// that ended (`ended:<node>`), a context whose state changed
/// (`state:<context>`), a recorder's news (`data:`, `stop:`, `error:`), and
/// what each recorder encoded (`dataavailable`).
///
/// One per page's thread, as the table is: the numbers are that table's, and
/// a second window must not take the first one's news.
#[derive(Default)]
struct Inbox {
    events: Vec<String>,
    recorded: Vec<(u32, Vec<u8>)>,
}
type Sink = Arc<Mutex<Inbox>>;

thread_local! {
    static INBOX: Sink = Sink::default();
}

/// This page's inbox, for a callback of the audio thread to write to.
fn sink() -> Sink {
    INBOX.with(Sink::clone)
}

fn event(to: &Sink, text: String) {
    to.lock()
        .unwrap_or_else(|p| p.into_inner())
        .events
        .push(text);
    rustx_runtime::host::wake();
}

/// `f` on the table, its panic (the crate's way of throwing) turned into
/// the page's exception.
fn guarded<'js, T>(
    ctx: &Ctx<'js>,
    f: impl FnOnce(&mut Table) -> Result<T, String>,
) -> rquickjs::Result<T> {
    // The crate's panics are the page's exceptions, not the program's
    // failures: not printed. Others still are.
    static QUIET: std::sync::Once = std::sync::Once::new();
    QUIET.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if !GUARDED.with(std::cell::Cell::get) {
                previous(info);
            }
        }));
    });
    GUARDED.with(|g| g.set(true));
    let out = catch_unwind(AssertUnwindSafe(|| TABLE.with(|t| f(&mut t.borrow_mut()))));
    GUARDED.with(|g| g.set(false));
    let message = match out {
        Ok(Ok(v)) => return Ok(v),
        Ok(Err(m)) => m,
        Err(panic) => panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_else(|| "the audio call failed".into()),
    };
    Err(Exception::throw_message(ctx, &message))
}

impl Table {
    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next
    }
    fn context(&self, id: u32) -> Result<&Context, String> {
        self.contexts
            .get(&id)
            .ok_or_else(|| "InvalidStateError: the context is gone".into())
    }
    fn node(&self, id: u32) -> Result<&Entry, String> {
        self.nodes
            .get(&id)
            .ok_or_else(|| "InvalidStateError: the node is gone".into())
    }
    fn node_mut(&mut self, id: u32) -> Result<&mut Entry, String> {
        self.nodes
            .get_mut(&id)
            .ok_or_else(|| "InvalidStateError: the node is gone".into())
    }
    fn add(&mut self, context: u32, node: Node) -> u32 {
        let id = self.id();
        self.nodes.insert(id, Entry { context, node });
        id
    }
}

/// A copy of the samples in `bytes`, read at once, before any script runs.
fn floats(bytes: &ArrayBuffer<'_>) -> Vec<f32> {
    // SAFETY: the bytes are copied out before any JS runs that could detach
    // or resize the buffer.
    unsafe { bytes.as_bytes() }
        .map(|b| {
            b.as_chunks::<4>()
                .0
                .iter()
                .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect()
        })
        .unwrap_or_default()
}

fn float_bytes<'js>(ctx: &Ctx<'js>, data: &[f32]) -> rquickjs::Result<ArrayBuffer<'js>> {
    ArrayBuffer::new(ctx.clone(), bytemuck::cast_slice::<f32, u8>(data).to_vec())
}

const STATES: [&str; 3] = ["suspended", "running", "closed"];

fn state_name(s: AudioContextState) -> &'static str {
    match s {
        AudioContextState::Suspended => STATES[0],
        AudioContextState::Running => STATES[1],
        AudioContextState::Closed => STATES[2],
    }
}

fn index_of(list: &[&str], value: &str) -> Result<u32, String> {
    list.iter()
        .position(|v| *v == value)
        .map(|i| i as u32)
        .ok_or_else(|| format!("TypeError: '{value}' is not one of {}", list.join(", ")))
}

const OSCILLATOR_TYPES: [&str; 5] = ["sine", "square", "sawtooth", "triangle", "custom"];
const BIQUAD_TYPES: [&str; 8] = [
    "lowpass",
    "highpass",
    "bandpass",
    "notch",
    "allpass",
    "peaking",
    "lowshelf",
    "highshelf",
];
const OVERSAMPLE: [&str; 3] = ["none", "2x", "4x"];

pub(crate) fn install<'js>(ctx: &Ctx<'js>, host: &Object<'js>) -> rquickjs::Result<()> {
    let audio = Object::new(ctx.clone())?;

    // context(sampleRate or 0, latency) -> [id, sampleRate, destination, listener, baseLatency]
    audio.set(
        "context",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, rate: f64, latency: String| {
            guarded(&ctx, |t| {
                let latency_hint = match latency.as_str() {
                    "playback" => AudioContextLatencyCategory::Playback,
                    "balanced" => AudioContextLatencyCategory::Balanced,
                    _ => AudioContextLatencyCategory::Interactive,
                };
                let options = |sink: &str| AudioContextOptions {
                    latency_hint,
                    sample_rate: (rate > 0.0).then_some(rate as f32),
                    sink_id: sink.to_string(),
                    ..Default::default()
                };
                // A machine with no output device still gets a working
                // context, rendered to no device, as a browser gives one.
                let context = AudioContext::try_new(options(""))
                    .or_else(|_| AudioContext::try_new(options("none")))
                    .map_err(|e| format!("NotSupportedError: {e}"))?;
                let id = t.id();
                let to = sink();
                context.set_onstatechange(move |_| event(&to, format!("state:{id}")));
                let out = vec![
                    id as f64,
                    context.sample_rate() as f64,
                    t.add(id, Node::Destination(context.destination())) as f64,
                    t.add(id, Node::Listener(context.listener())) as f64,
                    context.base_latency(),
                    context.destination().max_channel_count() as f64,
                ];
                t.contexts.insert(id, Context::Online(context));
                Ok(out)
            })
        })?,
    )?;
    audio.set(
        "offline",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, channels: f64, length: f64, rate: f64| {
                guarded(&ctx, |t| {
                    let context =
                        OfflineAudioContext::new(channels as usize, length as usize, rate as f32);
                    let id = t.id();
                    let out = vec![
                        id as f64,
                        context.sample_rate() as f64,
                        t.add(id, Node::Destination(context.destination())) as f64,
                        t.add(id, Node::Listener(context.listener())) as f64,
                        0.0,
                        channels,
                    ];
                    t.contexts.insert(id, Context::Offline(context));
                    Ok(out)
                })
            },
        )?,
    )?;
    // [currentTime, state (an index of STATES), outputLatency]
    audio.set(
        "info",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: u32| {
            guarded(&ctx, |t| {
                let c = t.context(id)?;
                let latency = match c {
                    Context::Online(c) => c.output_latency(),
                    Context::Offline(_) => 0.0,
                };
                let state = STATES
                    .iter()
                    .position(|s| *s == base!(c, |c| state_name(c.state())))
                    .unwrap_or(0);
                Ok(vec![base!(c, |c| c.current_time()), state as f64, latency])
            })
        })?,
    )?;
    // "resume" | "suspend" | "close" on a realtime context.
    audio.set(
        "control",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: u32, what: String| {
            guarded(&ctx, |t| {
                match t.context(id)? {
                    Context::Online(c) => match what.as_str() {
                        "resume" => c.resume_sync(),
                        "suspend" => c.suspend_sync(),
                        _ => c.close_sync(),
                    },
                    Context::Offline(_) => {
                        return Err("InvalidStateError: not a realtime context".into());
                    }
                }
                if what == "close" {
                    t.contexts.remove(&id);
                    t.nodes.retain(|_, e| e.context != id);
                }
                Ok(())
            })
        })?,
    )?;
    // OfflineAudioContext.startRendering: the rendered channels.
    audio.set(
        "render",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: u32| {
            let channels = guarded(&ctx, |t| match t.contexts.get_mut(&id) {
                Some(Context::Offline(c)) => {
                    let buffer = c.start_rendering_sync();
                    Ok((0..buffer.number_of_channels())
                        .map(|i| buffer.get_channel_data(i).to_vec())
                        .collect::<Vec<_>>())
                }
                _ => Err("InvalidStateError: not an offline context".into()),
            })?;
            channels
                .iter()
                .map(|c| float_bytes(&ctx, c))
                .collect::<rquickjs::Result<Vec<_>>>()
        })?,
    )?;
    // decodeAudioData: the file's channels, resampled to the context's rate.
    audio.set(
        "decode",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, id: u32, bytes: ArrayBuffer<'js>| {
                // SAFETY: copied out at once, before any JS runs.
                let data = unsafe { bytes.as_bytes() }
                    .map(<[u8]>::to_vec)
                    .unwrap_or_default();
                let channels = guarded(&ctx, move |t| {
                    let buffer = base!(t.context(id)?, |c| c
                        .decode_audio_data_sync(std::io::Cursor::new(data)))
                    .map_err(|e| format!("EncodingError: {e}"))?;
                    Ok((0..buffer.number_of_channels())
                        .map(|i| buffer.get_channel_data(i).to_vec())
                        .collect::<Vec<_>>())
                })?;
                channels
                    .iter()
                    .map(|c| float_bytes(&ctx, c))
                    .collect::<rquickjs::Result<Vec<_>>>()
            },
        )?,
    )?;
    // create(context, kind, numbers) -> node
    audio.set(
        "create",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, id: u32, kind: String, args: Vec<f64>| {
                guarded(&ctx, |t| {
                    let arg = |i: usize, d: f64| args.get(i).copied().unwrap_or(d);
                    let node = base!(t.context(id)?, |c| match kind.as_str() {
                        "gain" => Node::Gain(c.create_gain()),
                        "oscillator" => Node::Oscillator(c.create_oscillator()),
                        "bufferSource" => Node::BufferSource(c.create_buffer_source()),
                        "constantSource" => Node::ConstantSource(c.create_constant_source()),
                        "biquad" => Node::Biquad(c.create_biquad_filter()),
                        "delay" => Node::Delay(c.create_delay(arg(0, 1.0))),
                        "stereoPanner" => Node::StereoPanner(c.create_stereo_panner()),
                        "compressor" => Node::Compressor(c.create_dynamics_compressor()),
                        "analyser" => Node::Analyser(c.create_analyser()),
                        "waveShaper" => Node::WaveShaper(c.create_wave_shaper()),
                        "convolver" => Node::Convolver(c.create_convolver()),
                        "splitter" =>
                            Node::Splitter(c.create_channel_splitter(arg(0, 6.0) as usize)),
                        "merger" => Node::Merger(c.create_channel_merger(arg(0, 6.0) as usize)),
                        "panner" => Node::Panner(c.create_panner()),
                        "iir" => {
                            let n = arg(0, 0.0) as usize;
                            let forward = args.get(1..1 + n).unwrap_or_default().to_vec();
                            let back = args.get(1 + n..).unwrap_or_default().to_vec();
                            Node::Iir(c.create_iir_filter(forward, back))
                        }
                        other => return Err(format!("NotSupportedError: no {other} node")),
                    });
                    Ok(t.add(id, node))
                })
            },
        )?,
    )?;
    audio.set(
        "streamDestination",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: u32| {
            guarded(&ctx, |t| match t.context(id)? {
                Context::Online(c) => {
                    let node = c.create_media_stream_destination();
                    Ok(t.add(id, Node::StreamDestination(node)))
                }
                Context::Offline(_) => Err(
                    "NotSupportedError: a MediaStream destination needs a realtime context".into(),
                ),
            })
        })?,
    )?;
    // [inputs, outputs, channelCount, mode, interpretation]
    audio.set(
        "shape",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: u32| {
            guarded(&ctx, |t| {
                let n = t
                    .node(id)?
                    .node
                    .audio()
                    .ok_or("InvalidAccessError: not a node")?;
                Ok(vec![
                    n.number_of_inputs() as f64,
                    n.number_of_outputs() as f64,
                    n.channel_count() as f64,
                    n.channel_count_mode() as u32 as f64,
                    n.channel_interpretation() as u32 as f64,
                ])
            })
        })?,
    )?;
    audio.set(
        "channels",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, id: u32, count: f64, mode: f64, interpretation: f64| {
                guarded(&ctx, |t| {
                    let n = t
                        .node(id)?
                        .node
                        .audio()
                        .ok_or("InvalidAccessError: not a node")?;
                    if count >= 1.0 {
                        n.set_channel_count(count as usize);
                    }
                    if mode >= 0.0 {
                        n.set_channel_count_mode(ChannelCountMode::from(mode as u32));
                    }
                    if interpretation >= 0.0 {
                        n.set_channel_interpretation(ChannelInterpretation::from(
                            interpretation as u32,
                        ));
                    }
                    Ok(())
                })
            },
        )?,
    )?;
    // connect(from, to, output, input, param): to a node, or to its param.
    audio.set(
        "connect",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, from: u32, to: u32, output: f64, input: f64, param: Option<String>| {
                guarded(&ctx, |t| {
                    let (a, b) = (t.node(from)?, t.node(to)?);
                    if a.context != b.context {
                        return Err(
                            "InvalidAccessError: the nodes belong to different contexts".into()
                        );
                    }
                    let source = a.node.audio().ok_or("InvalidAccessError: not a node")?;
                    if output as usize >= source.number_of_outputs() {
                        return Err("IndexSizeError: no such output".into());
                    }
                    match param {
                        Some(name) => {
                            let p = b
                                .node
                                .param(&name)
                                .ok_or("InvalidAccessError: no such parameter")?;
                            source.connect_from_output_to_input(p, output as usize, 0);
                        }
                        None => {
                            let dest = b.node.audio().ok_or("InvalidAccessError: not a node")?;
                            if input as usize >= dest.number_of_inputs() {
                                return Err("IndexSizeError: no such input".into());
                            }
                            source.connect_from_output_to_input(
                                dest,
                                output as usize,
                                input as usize,
                            );
                        }
                    }
                    Ok(())
                })
            },
        )?,
    )?;
    // disconnect(from, to or -1, output or -1, param)
    audio.set(
        "disconnect",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, from: u32, to: f64, output: f64, param: Option<String>| {
                guarded(&ctx, |t| {
                    let source = t
                        .node(from)?
                        .node
                        .audio()
                        .ok_or("InvalidAccessError: not a node")?;
                    if to < 0.0 {
                        if output < 0.0 {
                            source.disconnect();
                        } else {
                            source.disconnect_output(output as usize);
                        }
                        return Ok(());
                    }
                    let target = &t.node(to as u32)?.node;
                    let dest: &dyn AudioNode = match &param {
                        Some(name) => target
                            .param(name)
                            .ok_or("InvalidAccessError: no such parameter")?,
                        None => target.audio().ok_or("InvalidAccessError: not a node")?,
                    };
                    if output < 0.0 {
                        source.disconnect_dest(dest);
                    } else {
                        source.disconnect_dest_from_output(dest, output as usize);
                    }
                    Ok(())
                })
            },
        )?,
    )?;
    // param(node, name, method, args) -> the value after the call, with
    // [default, min, max] for "describe".
    audio.set(
        "param",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>,
             id: u32,
             name: String,
             method: String,
             args: Vec<f64>,
             curve: Option<ArrayBuffer<'js>>| {
                let curve = curve.map(|c| floats(&c));
                guarded(&ctx, move |t| {
                    let p = t
                        .node(id)?
                        .node
                        .param(&name)
                        .ok_or("InvalidAccessError: no such parameter")?;
                    let a = |i: usize| args.get(i).copied().unwrap_or(0.0);
                    match method.as_str() {
                        "describe" => {
                            return Ok(vec![
                                p.default_value() as f64,
                                p.min_value() as f64,
                                p.max_value() as f64,
                                p.automation_rate() as u32 as f64,
                            ]);
                        }
                        "value" => {}
                        "set" => {
                            p.set_value(a(0) as f32);
                        }
                        "setValueAtTime" => {
                            p.set_value_at_time(a(0) as f32, a(1));
                        }
                        "linearRampToValueAtTime" => {
                            p.linear_ramp_to_value_at_time(a(0) as f32, a(1));
                        }
                        "exponentialRampToValueAtTime" => {
                            p.exponential_ramp_to_value_at_time(a(0) as f32, a(1));
                        }
                        "setTargetAtTime" => {
                            p.set_target_at_time(a(0) as f32, a(1), a(2));
                        }
                        "setValueCurveAtTime" => {
                            p.set_value_curve_at_time(
                                curve.as_deref().unwrap_or_default(),
                                a(0),
                                a(1),
                            );
                        }
                        "cancelScheduledValues" => {
                            p.cancel_scheduled_values(a(0));
                        }
                        "cancelAndHoldAtTime" => {
                            p.cancel_and_hold_at_time(a(0));
                        }
                        "automationRate" => p.set_automation_rate(if a(0) == 1.0 {
                            web_audio_api::AutomationRate::K
                        } else {
                            web_audio_api::AutomationRate::A
                        }),
                        other => return Err(format!("TypeError: no AudioParam.{other}")),
                    }
                    Ok(vec![p.value() as f64])
                })
            },
        )?,
    )?;
    // start(node, when, offset, duration or -1), stop(node, when)
    audio.set(
        "start",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, id: u32, when: f64, offset: f64, duration: f64| {
                guarded(&ctx, |t| {
                    let entry = t.node_mut(id)?;
                    match &mut entry.node {
                        Node::BufferSource(n) if duration >= 0.0 => {
                            n.start_at_with_offset_and_duration(when, offset, duration)
                        }
                        Node::BufferSource(n) => n.start_at_with_offset(when, offset),
                        other => scheduled!(other, |n| n.start_at(when)),
                    }
                    Ok(())
                })
            },
        )?,
    )?;
    audio.set(
        "stop",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: u32, when: f64| {
            guarded(&ctx, |t| {
                scheduled!(&mut t.node_mut(id)?.node, |n| n.stop_at(when));
                Ok(())
            })
        })?,
    )?;
    // The page asked for `ended` on a source.
    audio.set(
        "watchEnded",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: u32| {
            let to = sink();
            guarded(&ctx, |t| {
                scheduled!(&mut t.node_mut(id)?.node, |n| n
                    .set_onended(move |_| event(&to, format!("ended:{id}"))));
                Ok(())
            })
        })?,
    )?;
    audio.set(
        "events",
        Function::new(ctx.clone(), || {
            INBOX.with(|i| std::mem::take(&mut i.lock().unwrap_or_else(|p| p.into_inner()).events))
        })?,
    )?;
    // The page dropped a node: the graph keeps what still sounds.
    audio.set(
        "release",
        Function::new(ctx.clone(), |id: u32| {
            TABLE.with(|t| t.borrow_mut().nodes.remove(&id));
        })?,
    )?;
    // set(node, property, value): the node's own settings.
    audio.set(
        "set",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>,
             id: u32,
             name: String,
             number: f64,
             text: Option<String>,
             data: Option<Vec<ArrayBuffer<'js>>>,
             rate: f64| {
                let channels: Option<Vec<Vec<f32>>> = data.map(|d| d.iter().map(floats).collect());
                guarded(&ctx, move |t| {
                    let Table {
                        contexts, nodes, ..
                    } = t;
                    let entry = nodes
                        .get_mut(&id)
                        .ok_or("InvalidStateError: the node is gone")?;
                    let context = contexts
                        .get(&entry.context)
                        .ok_or("InvalidStateError: the context is gone")?;
                    let text = text.unwrap_or_default();
                    let buffer = || channels.clone().map(|c| AudioBuffer::from(c, rate as f32));
                    match (&mut entry.node, name.as_str()) {
                        (Node::Oscillator(n), "type") => n.set_type(OscillatorType::from(
                            index_of(&OSCILLATOR_TYPES[..4], &text)?,
                        )),
                        (Node::Oscillator(n), "periodicWave") => {
                            let c = channels.clone().unwrap_or_default();
                            let wave = PeriodicWaveOptions {
                                real: c.first().cloned(),
                                imag: c.get(1).cloned(),
                                disable_normalization: number != 0.0,
                            };
                            let wave = base!(context, |c| c.create_periodic_wave(wave));
                            n.set_periodic_wave(wave);
                        }
                        (Node::BufferSource(n), "buffer") => match buffer() {
                            Some(b) => n.set_buffer(b),
                            None => n.clear_buffer(),
                        },
                        (Node::BufferSource(n), "loop") => n.set_loop(number != 0.0),
                        (Node::BufferSource(n), "loopStart") => n.set_loop_start(number),
                        (Node::BufferSource(n), "loopEnd") => n.set_loop_end(number),
                        (Node::Convolver(n), "buffer") => match buffer() {
                            Some(b) => n.set_buffer(b),
                            None => n.clear_buffer(),
                        },
                        (Node::Convolver(n), "normalize") => n.set_normalize(number != 0.0),
                        (Node::Biquad(n), "type") => {
                            n.set_type(BiquadFilterType::from(index_of(&BIQUAD_TYPES, &text)?))
                        }
                        (Node::WaveShaper(n), "curve") => n.set_curve(
                            channels
                                .clone()
                                .and_then(|c| c.into_iter().next())
                                .unwrap_or_default(),
                        ),
                        (Node::WaveShaper(n), "oversample") => {
                            n.set_oversample(OverSampleType::from(index_of(&OVERSAMPLE, &text)?))
                        }
                        (Node::Analyser(n), "fftSize") => n.set_fft_size(number as usize),
                        (Node::Analyser(n), "minDecibels") => n.set_min_decibels(number),
                        (Node::Analyser(n), "maxDecibels") => n.set_max_decibels(number),
                        (Node::Analyser(n), "smoothingTimeConstant") => {
                            n.set_smoothing_time_constant(number)
                        }
                        (Node::Panner(n), "panningModel") => {
                            n.set_panning_model(match text.as_str() {
                                "HRTF" => PanningModelType::HRTF,
                                _ => PanningModelType::EqualPower,
                            })
                        }
                        (Node::Panner(n), "distanceModel") => {
                            n.set_distance_model(match text.as_str() {
                                "linear" => DistanceModelType::Linear,
                                "exponential" => DistanceModelType::Exponential,
                                _ => DistanceModelType::Inverse,
                            })
                        }
                        (Node::Panner(n), "refDistance") => n.set_ref_distance(number),
                        (Node::Panner(n), "maxDistance") => n.set_max_distance(number),
                        (Node::Panner(n), "rolloffFactor") => n.set_rolloff_factor(number),
                        (Node::Panner(n), "coneInnerAngle") => n.set_cone_inner_angle(number),
                        (Node::Panner(n), "coneOuterAngle") => n.set_cone_outer_angle(number),
                        (Node::Panner(n), "coneOuterGain") => n.set_cone_outer_gain(number),
                        (_, other) => {
                            return Err(format!("TypeError: this node has no setting {other}"));
                        }
                    }
                    Ok(())
                })
            },
        )?,
    )?;
    // get(node, what): an analyser's data, a compressor's reduction, a
    // source's playing position, a biquad's response.
    audio.set(
        "get",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, id: u32, what: String, args: Vec<f64>| {
                let out = guarded(&ctx, |t| {
                    let entry = t.node_mut(id)?;
                    Ok(match (&mut entry.node, what.as_str()) {
                        (Node::Analyser(n), "floatFrequency") => {
                            let mut v = vec![0.0; n.frequency_bin_count()];
                            n.get_float_frequency_data(&mut v);
                            v
                        }
                        (Node::Analyser(n), "floatTime") => {
                            let mut v = vec![0.0; n.fft_size()];
                            n.get_float_time_domain_data(&mut v);
                            v
                        }
                        (Node::Analyser(n), "byteFrequency") => {
                            let mut v = vec![0u8; n.frequency_bin_count()];
                            n.get_byte_frequency_data(&mut v);
                            v.into_iter().map(f32::from).collect()
                        }
                        (Node::Analyser(n), "byteTime") => {
                            let mut v = vec![0u8; n.fft_size()];
                            n.get_byte_time_domain_data(&mut v);
                            v.into_iter().map(f32::from).collect()
                        }
                        (Node::Compressor(n), "reduction") => vec![n.reduction()],
                        (Node::BufferSource(n), "position") => vec![n.position() as f32],
                        (Node::Biquad(n), "response") => {
                            let freqs: Vec<f32> = args.iter().map(|f| *f as f32).collect();
                            let (mut mag, mut phase) =
                                (vec![0.0; freqs.len()], vec![0.0; freqs.len()]);
                            n.get_frequency_response(&freqs, &mut mag, &mut phase);
                            mag.into_iter().chain(phase).collect()
                        }
                        (_, other) => return Err(format!("TypeError: this node has no {other}")),
                    })
                })?;
                float_bytes(&ctx, &out)
            },
        )?,
    )?;
    install_streams(ctx, &audio)?;
    host.set("audio", audio)?;
    Ok(())
}

/// `navigator.mediaDevices`' sound: the devices, a microphone's stream,
/// a stream in and out of a graph, and `MediaRecorder` (WAV, the one format
/// the crate encodes).
fn install_streams<'js>(ctx: &Ctx<'js>, audio: &Object<'js>) -> rquickjs::Result<()> {
    // devices() -> [[kind, deviceId, label, groupId], …]
    audio.set(
        "devices",
        Function::new(ctx.clone(), || -> Vec<Vec<String>> {
            media_devices::enumerate_devices_sync()
                .into_iter()
                .map(|d| {
                    let kind = match d.kind() {
                        MediaDeviceInfoKind::AudioInput => "audioinput",
                        MediaDeviceInfoKind::AudioOutput => "audiooutput",
                        MediaDeviceInfoKind::VideoInput => "videoinput",
                    };
                    vec![
                        kind.into(),
                        d.device_id().into(),
                        d.label().into(),
                        d.group_id().unwrap_or_default().into(),
                    ]
                })
                .collect()
        })?,
    )?;
    // microphone(deviceId or "") -> stream
    audio.set(
        "microphone",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, device: String| {
            guarded(&ctx, |t| {
                let constraints = if device.is_empty() {
                    MediaStreamConstraints::Audio
                } else {
                    let mut c = MediaTrackConstraints::default();
                    c.device_id = Some(device);
                    MediaStreamConstraints::AudioWithConstraints(c)
                };
                // The crate panics when the input cannot start: `guarded`.
                let stream = media_devices::get_user_media_sync(constraints);
                let id = t.id();
                t.streams.insert(id, stream);
                Ok(id)
            })
        })?,
    )?;
    // closeStream(stream): its tracks end, the device is released.
    audio.set(
        "closeStream",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: u32| {
            guarded(&ctx, |t| {
                if let Some(stream) = t.streams.remove(&id) {
                    for track in stream.get_tracks() {
                        track.close();
                    }
                }
                Ok(())
            })
        })?,
    )?;
    // streamSource(context, stream) -> node
    audio.set(
        "streamSource",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, context: u32, stream: u32| {
            guarded(&ctx, |t| {
                let stream = t
                    .streams
                    .get(&stream)
                    .ok_or("InvalidStateError: the stream has ended")?
                    .clone();
                let node = match t.context(context)? {
                    Context::Online(c) => c.create_media_stream_source(&stream),
                    Context::Offline(_) => {
                        return Err(
                            "NotSupportedError: a MediaStream source needs a realtime context"
                                .into(),
                        );
                    }
                };
                Ok(t.add(context, Node::StreamSource(node)))
            })
        })?,
    )?;
    // destinationStream(node) -> stream: a MediaStreamAudioDestinationNode's.
    audio.set(
        "destinationStream",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, node: u32| {
            guarded(&ctx, |t| {
                let stream = match &t.node(node)?.node {
                    Node::StreamDestination(n) => n.stream().clone(),
                    _ => return Err("InvalidStateError: not a stream destination".into()),
                };
                let id = t.id();
                t.streams.insert(id, stream);
                Ok(id)
            })
        })?,
    )?;
    // recorder(stream, mimeType) -> recorder
    audio.set(
        "recorder",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, stream: u32, mime: String| {
            guarded(&ctx, |t| {
                if !mime.to_ascii_lowercase().starts_with("audio/wav") {
                    return Err(format!(
                        "NotSupportedError: {mime} is not recorded here; audio/wav is"
                    ));
                }
                let stream = t
                    .streams
                    .get(&stream)
                    .ok_or("InvalidStateError: the stream has ended")?
                    .clone();
                let id = t.id();
                t.recorders.insert(
                    id,
                    Recorder {
                        stream,
                        state: Arc::default(),
                    },
                );
                Ok(id)
            })
        })?,
    )?;
    audio.set(
        "recorderStart",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: u32| {
            guarded(&ctx, |t| {
                let recorder = t
                    .recorders
                    .get(&id)
                    .ok_or("InvalidStateError: the recorder is gone")?;
                let track = recorder
                    .stream
                    .get_tracks()
                    .first()
                    .ok_or("InvalidStateError: the stream has no sound")?
                    .clone();
                recorder
                    .state
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .active = true;
                let state = Arc::clone(&recorder.state);
                let to = sink();
                std::thread::spawn(move || record(id, &track, &state, &to));
                Ok(())
            })
        })?,
    )?;
    // recorderPause(id, paused): what the stream plays meanwhile is skipped.
    audio.set(
        "recorderPause",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: u32, paused: bool| {
            guarded(&ctx, |t| {
                if let Some(recorder) = t.recorders.get(&id) {
                    recorder
                        .state
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .paused = paused;
                }
                Ok(())
            })
        })?,
    )?;
    // recorderStop(id): nothing is added after this; `stop:` follows.
    audio.set(
        "recorderStop",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: u32| {
            guarded(&ctx, |t| {
                if let Some(recorder) = t.recorders.remove(&id) {
                    finish(id, &recorder.state, &sink());
                }
                Ok(())
            })
        })?,
    )?;
    // recorded(id) -> the bytes encoded since the last call.
    audio.set(
        "recorded",
        Function::new(ctx.clone(), |ctx: Ctx<'js>, id: u32| {
            let inbox = sink();
            let mut inbox = inbox.lock().unwrap_or_else(|p| p.into_inner());
            let mut bytes = Vec::new();
            inbox.recorded.retain_mut(|(of, data)| {
                if *of == id {
                    bytes.append(data);
                    false
                } else {
                    true
                }
            });
            drop(inbox);
            ArrayBuffer::new(ctx, bytes)
        })?,
    )?;
    Ok(())
}

/// A `MediaRecorder` of the page: the stream it records and what its
/// encoding thread shares with the page.
struct Recorder {
    stream: MediaStream,
    state: Arc<Mutex<Recording>>,
}

// Written here rather than with the crate's recorder, which hands its bytes
// over only every 128 KiB and at stop, and cannot pause: `timeslice`,
// `requestData()` and `pause()` need what was encoded up to now.
#[derive(Default)]
struct Recording {
    active: bool,
    paused: bool,
}

/// Encode `track` as one WAV (32-bit float, the header first) into the
/// page's inbox, a render quantum at a time, until the page stops it or
/// the stream ends.
fn record(
    id: u32,
    track: &web_audio_api::media_streams::MediaStreamTrack,
    state: &Mutex<Recording>,
    to: &Sink,
) {
    let mut first = true;
    for item in track.iter() {
        let Ok(buffer) = item else {
            event(to, format!("error:{id}"));
            break;
        };
        // Held while the bytes go in, so nothing lands after `stop:`.
        let held = state.lock().unwrap_or_else(|p| p.into_inner());
        if !held.active {
            return;
        }
        if held.paused {
            continue;
        }
        let channels = buffer.number_of_channels();
        let mut bytes = Vec::with_capacity(buffer.length() * channels * 4 + 44);
        if first {
            first = false;
            bytes.extend(wav_header(channels as u16, buffer.sample_rate() as u32));
        }
        for frame in 0..buffer.length() {
            for channel in 0..channels {
                bytes.extend(buffer.get_channel_data(channel)[frame].to_le_bytes());
            }
        }
        let mut inbox = to.lock().unwrap_or_else(|p| p.into_inner());
        match inbox.recorded.last_mut() {
            Some((of, waiting)) if *of == id => waiting.extend(bytes),
            _ => inbox.recorded.push((id, bytes)),
        }
    }
    finish(id, state, to);
}

/// The recording is over: said once, whoever saw it first.
fn finish(id: u32, state: &Mutex<Recording>, to: &Sink) {
    let mut held = state.lock().unwrap_or_else(|p| p.into_inner());
    if std::mem::take(&mut held.active) {
        event(to, format!("stop:{id}"));
    }
}

/// The header of a WAV of unknown length (both sizes `0xFFFFFFFF`, the
/// convention of a file still being written), 32-bit float samples.
fn wav_header(channels: u16, rate: u32) -> Vec<u8> {
    let mut header = Vec::with_capacity(44);
    header.extend(b"RIFF");
    header.extend(u32::MAX.to_le_bytes());
    header.extend(b"WAVEfmt ");
    header.extend(16u32.to_le_bytes());
    header.extend(3u16.to_le_bytes()); // IEEE float
    header.extend(channels.to_le_bytes());
    header.extend(rate.to_le_bytes());
    header.extend((rate * u32::from(channels) * 4).to_le_bytes());
    header.extend((channels * 4).to_le_bytes());
    header.extend(32u16.to_le_bytes());
    header.extend(b"data");
    header.extend(u32::MAX.to_le_bytes());
    header
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `new AudioContext()` builds web-audio-api's HRTF database. Unoptimised
    /// (a debug build without the `profile.dev.package` lines of the
    /// workspace's Cargo.toml) that took 15 s and more: a page's click on Play
    /// came back after its playhead had already run to the end.
    #[test]
    fn an_audio_context_opens_in_well_under_the_long_task_limit() {
        let started = std::time::Instant::now();
        let context = AudioContext::try_new(AudioContextOptions {
            sink_id: "none".to_string(),
            ..Default::default()
        })
        .expect("a context rendered to no device");
        let took = started.elapsed();
        drop(context);
        assert!(
            took < std::time::Duration::from_secs(3),
            "opening an AudioContext took {took:?}"
        );
    }
}
