//! `<Viewport3D>` without a window: the processor's painter, a texture the
//! application cleared to a colour on a wgpu device, read back and shown in
//! the element's box; input reaching the application's callback.
#![cfg(feature = "viewport3d")]

use std::cell::RefCell;
use std::rc::Rc;

use anyrender::ImageRenderer as _;
use blitz_dom::Document as _;
use rustx_native::viewport3d::{self, FORMAT, Input, USAGES, wgpu};
use serde_json::json;

const W: u32 = 64;
const H: u32 = 32;

/// A page with one viewport `id`, 40x20 at the top left.
fn page(id: &str) -> rustx_native::NativeDoc {
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head><style>body { margin: 0; background: #fff }</style></head><body><div id=app></div></body></html>",
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (W, H),
        ..Default::default()
    });
    doc.apply(&[
        json!(["by", 1, "app"]),
        json!(["el", 2, "rx-viewport3d"]),
        json!(["sa", 2, "id", id]),
        json!(["sa", 2, "style", "width: 40px; height: 20px"]),
        json!(["ap", 1, 2]),
    ]);
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    doc
}

/// The page painted by the processor's painter, RGBA (unpremultiplied
/// where opaque, which is all this test reads).
fn paint(doc: &mut rustx_native::NativeDoc) -> Vec<u8> {
    let mut pixels = vec![0u8; (W * H * 4) as usize];
    let mut renderer = anyrender_vello_cpu::VelloCpuImageRenderer::new(W, H);
    renderer.render(
        |scene| blitz_paint::paint_scene(scene, &mut doc.inner_mut(), 1.0, W, H, 0, 0),
        &mut pixels,
    );
    pixels
}

/// A test that needs a wgpu adapter and has none: skipped, unless
/// `RUSTX_REQUIRE_GPU` is set (CI sets it, with Lavapipe installed), where a
/// skip would hide a viewport that no longer works.
fn skipped(why: &str) {
    assert!(
        std::env::var_os("RUSTX_REQUIRE_GPU").is_none(),
        "RUSTX_REQUIRE_GPU is set: {why}"
    );
    eprintln!("{why}: skipped");
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let at = ((y * W + x) * 4) as usize;
    pixels[at..at + 4].try_into().unwrap()
}

/// A texture of the frame's size, cleared to `color` with a render pass.
fn cleared(gpu: &viewport3d::Gpu, width: u32, height: u32, color: wgpu::Color) -> wgpu::Texture {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test viewport"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: USAGES,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(color),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    gpu.queue.submit([encoder.finish()]);
    texture
}

#[test]
fn a_cleared_texture_is_read_back_into_the_element_s_box() {
    let frames = Rc::new(RefCell::new(Vec::new()));
    let seen = frames.clone();
    viewport3d::on_frame("clear", move |frame| {
        seen.borrow_mut().push(frame);
        let Some(gpu) = viewport3d::gpu() else {
            return;
        };
        // Red, opaque: the processor's painter shows it as it is.
        let texture = cleared(&gpu, frame.width, frame.height, wgpu::Color::RED);
        viewport3d::register_texture("clear", texture).unwrap();
    });
    let mut doc = page("clear");
    let pixels = paint(&mut doc);
    assert_eq!(
        frames
            .borrow()
            .first()
            .map(|f| (f.width, f.height, f.scale)),
        Some((40, 20, 1.0)),
        "the callback is told the element's size"
    );
    let Some(gpu) = viewport3d::gpu() else {
        eprintln!("no wgpu adapter on this machine: the read-back is not checked");
        return;
    };
    assert!(!gpu.shared_with_window, "no window: a device of its own");
    assert_eq!(pixel(&pixels, 10, 10), [255, 0, 0, 255], "inside the box");
    assert_eq!(pixel(&pixels, 50, 25), [255, 255, 255, 255], "outside it");
}

#[test]
fn read_back_returns_rows_without_padding() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        skipped("no wgpu adapter on this machine");
        return;
    };
    let Ok((device, queue)) = pollster::block_on(adapter.request_device(&Default::default()))
    else {
        skipped("no wgpu device on this machine");
        return;
    };
    let gpu = viewport3d::Gpu {
        device,
        queue,
        adapter,
        shared_with_window: false,
    };
    // 3 pixels wide: 12 bytes a row, copied 256 apart.
    let texture = cleared(
        &gpu,
        3,
        2,
        wgpu::Color {
            r: 0.0,
            g: 0.0,
            b: 1.0,
            a: 0.5,
        },
    );
    let pixels = viewport3d::read_back(&gpu.device, &gpu.queue, &texture).unwrap();
    assert_eq!(pixels.len(), 3 * 2 * 4);
    for px in pixels.as_chunks::<4>().0 {
        // Unpremultiplied, as the contract says: blue stays 255 under alpha 128.
        assert_eq!(*px, [0, 0, 255, 128]);
    }
}

#[test]
fn pointer_input_reaches_the_application_in_element_coordinates() {
    let inputs = Rc::new(RefCell::new(Vec::new()));
    let seen = inputs.clone();
    viewport3d::on_input("input", move |input| seen.borrow_mut().push(input.clone()));
    let mut doc = page("input");
    use blitz_traits::events::*;
    let at = |x: f32, y: f32| BlitzPointerEvent {
        id: BlitzPointerId::MOUSE,
        is_primary: true,
        coords: PointerCoords {
            page_x: x,
            page_y: y,
            screen_x: x,
            screen_y: y,
            client_x: x,
            client_y: y,
        },
        button: MouseEventButton::Main,
        buttons: MouseEventButtons::Primary,
        mods: keyboard_types::Modifiers::SHIFT,
        details: PointerDetails::default(),
        element: Default::default(),
        active_pointers: Default::default(),
    };
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(at(12.0, 7.0))));
    // Outside the viewport: not its press, only the news that it left.
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(at(50.0, 25.0))));
    let inputs = inputs.borrow();
    assert_eq!(inputs.len(), 2, "got {inputs:?}");
    assert!(
        matches!(
            inputs[1],
            Input::Pointer {
                kind: viewport3d::PointerKind::Leave,
                ..
            }
        ),
        "got {inputs:?}"
    );
    let Input::Pointer {
        kind,
        x,
        y,
        buttons,
        keys,
        ..
    } = &inputs[0]
    else {
        panic!("a pointer event, got {:?}", inputs[0]);
    };
    assert_eq!(*kind, viewport3d::PointerKind::Down);
    assert_eq!((*x, *y), (12.0, 7.0));
    assert_eq!(*buttons, 1);
    assert!(keys.shift);
}

#[test]
fn pixels_drawn_on_the_processor_are_shown_without_any_gpu() {
    // The last resort (no wgpu adapter at all): RGBA handed over each frame.
    viewport3d::on_frame("pixels", |frame| {
        let rgba = [0u8, 128, 0, 255].repeat((frame.width * frame.height) as usize);
        viewport3d::set_pixels("pixels", frame.width, frame.height, rgba).unwrap();
    });
    let mut doc = page("pixels");
    let pixels = paint(&mut doc);
    assert_eq!(pixel(&pixels, 10, 10), [0, 128, 0, 255], "inside the box");
    assert_eq!(pixel(&pixels, 50, 25), [255, 255, 255, 255], "outside it");
    let wrong = viewport3d::set_pixels("pixels", 2, 2, vec![0; 15]).unwrap_err();
    assert_eq!((wrong.expected, wrong.got), (16, 15));
}

/// Fallback timing on a software adapter: `WGPU_ADAPTER_NAME=llvmpipe cargo
/// test -p rustx-native --features viewport3d --test viewport3d -- --ignored
/// --nocapture`. A 640x480 texture cleared, read back and painted by the
/// processor's painter, frame after frame.
#[test]
#[ignore]
fn fallback_frames_per_second() {
    let mut count = 0u32;
    viewport3d::on_frame("fps", move |frame| {
        let gpu = viewport3d::gpu().expect("a wgpu adapter");
        count += 1;
        let shade = (count % 100) as f64 / 100.0;
        let texture = cleared(
            &gpu,
            frame.width,
            frame.height,
            wgpu::Color {
                r: shade,
                g: 0.2,
                b: 0.4,
                a: 1.0,
            },
        );
        viewport3d::register_texture("fps", texture).unwrap();
    });
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head><style>body { margin: 0 }</style></head><body><div id=app></div></body></html>",
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (640, 480),
        ..Default::default()
    });
    doc.apply(&[
        json!(["by", 1, "app"]),
        json!(["el", 2, "rx-viewport3d"]),
        json!(["sa", 2, "id", "fps"]),
        json!(["sa", 2, "style", "width: 640px; height: 480px"]),
        json!(["ap", 1, 2]),
    ]);
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    let mut pixels = vec![0u8; 640 * 480 * 4];
    let mut renderer = anyrender_vello_cpu::VelloCpuImageRenderer::new(640, 480);
    let mut frame = || {
        renderer.render(
            |scene| blitz_paint::paint_scene(scene, &mut doc.inner_mut(), 1.0, 640, 480, 0, 0),
            &mut pixels,
        )
    };
    frame();
    let n = 60;
    let started = std::time::Instant::now();
    for _ in 0..n {
        frame();
    }
    let seconds = started.elapsed().as_secs_f64();
    let gpu = viewport3d::gpu().unwrap();
    // Where the time goes: the read-back alone, then the processor's
    // painter alone (the same picture handed over as pixels).
    let texture = cleared(&gpu, 640, 480, wgpu::Color::BLUE);
    let at = std::time::Instant::now();
    for _ in 0..10 {
        viewport3d::read_back(&gpu.device, &gpu.queue, &texture).unwrap();
    }
    let read_ms = at.elapsed().as_secs_f64() * 100.0;
    viewport3d::unregister_texture("fps");
    viewport3d::on_frame("fps", |_| {
        viewport3d::set_pixels("fps", 640, 480, vec![200; 640 * 480 * 4]).unwrap();
    });
    let at = std::time::Instant::now();
    for _ in 0..10 {
        frame();
    }
    let paint_ms = at.elapsed().as_secs_f64() * 100.0;
    println!(
        "fallback: read-back {read_ms:.1} ms a frame, processor's painter {paint_ms:.1} ms a frame"
    );
    println!(
        "fallback: {} ({:?}): {n} frames 640x480 in {seconds:.2} s, {:.1} fps",
        gpu.adapter.get_info().name,
        gpu.adapter.get_info().device_type,
        n as f64 / seconds
    );
}

/// A second device on the machine's adapter, for the tests that need one
/// the viewports do not use.
fn another_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
    pollster::block_on(adapter.request_device(&Default::default())).ok()
}

#[test]
fn a_texture_of_another_device_is_refused() {
    let mut doc = page("foreign");
    let outcome = Rc::new(RefCell::new(Vec::new()));
    let seen = outcome.clone();
    viewport3d::on_frame("foreign", move |frame| {
        let gpu = viewport3d::gpu().expect("a device in the callback");
        // A second device on the same adapter (the same wgpu instance).
        let (device, queue) =
            pollster::block_on(gpu.adapter.request_device(&Default::default())).unwrap();
        let other = viewport3d::Gpu {
            device,
            queue,
            adapter: gpu.adapter.clone(),
            shared_with_window: false,
        };
        let foreign = cleared(&other, 4, 4, wgpu::Color::RED);
        let own = cleared(&gpu, frame.width, frame.height, wgpu::Color::GREEN);
        seen.borrow_mut()
            .push(viewport3d::register_texture("foreign", foreign));
        seen.borrow_mut()
            .push(viewport3d::register_texture("foreign", own));
    });
    paint(&mut doc);
    if viewport3d::gpu().is_none() {
        skipped("no wgpu adapter on this machine");
        return;
    }
    assert_eq!(
        *outcome.borrow(),
        [Err(viewport3d::TextureError::Device), Ok(())],
        "the other device's texture refused, the viewport's own taken"
    );
}

#[test]
fn a_texture_before_any_device_is_refused() {
    let Some((device, queue)) = another_device() else {
        skipped("no wgpu adapter on this machine");
        return;
    };
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let gpu = viewport3d::Gpu {
        device,
        queue,
        adapter,
        shared_with_window: false,
    };
    // A fresh test thread: no viewport has painted, so no device is known.
    assert!(viewport3d::gpu().is_none());
    let texture = cleared(&gpu, 4, 4, wgpu::Color::RED);
    assert_eq!(
        viewport3d::register_texture("early", texture),
        Err(viewport3d::TextureError::NoDevice)
    );
}

#[test]
fn a_viewport_written_in_the_page_s_html_is_drawn() {
    viewport3d::on_frame("parsed", |frame| {
        let rgba = [0u8, 0, 200, 255].repeat((frame.width * frame.height) as usize);
        viewport3d::set_pixels("parsed", frame.width, frame.height, rgba).unwrap();
    });
    let html = blitz_html::HtmlDocument::from_html(
        "<html><head><style>body { margin: 0; background: #fff }</style></head><body>\
         <rx-viewport3d id=parsed style='width: 40px; height: 20px'></rx-viewport3d></body></html>",
        blitz_dom::DocumentConfig {
            ua_stylesheets: rustx_native::user_agent_sheets(),
            ..Default::default()
        },
    );
    let mut doc = rustx_native::NativeDoc::new(html);
    doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
        window_size: (W, H),
        ..Default::default()
    });
    doc.inner_mut()
        .resolve_frame(blitz_traits::time::Timestamp::ZERO);
    let pixels = paint(&mut doc);
    assert_eq!(pixel(&pixels, 10, 10), [0, 0, 200, 255], "inside the box");
    assert_eq!(pixel(&pixels, 50, 25), [255, 255, 255, 255], "outside it");
}
