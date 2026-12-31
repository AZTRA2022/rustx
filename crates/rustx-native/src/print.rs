//! `window::print()`: the page as the window shows it, to the system's
//! print dialog.
//!
//! The page is painted once more, off screen, at the window's size, and
//! written as a PNG in the temporary folder; `rustx_os::print::dialog`
//! hands that file to the system, which shows its own dialog. The page is
//! one picture: CSS page breaks and `@media print` are not applied.

use anyrender::ImageRenderer;
use blitz_dom::Document;

/// Paint `doc` and open the print dialog for it, beside the window: the
/// dialog waits for the person, and the window keeps drawing meanwhile.
pub(crate) fn page(doc: &mut dyn Document) {
    let file = match picture(doc) {
        Ok(file) => file,
        Err(why) => {
            eprintln!("rustx-native: the page could not be printed: {why}");
            return;
        }
    };
    std::thread::spawn(move || {
        if let Err(why) = rustx_os::print::dialog(&file) {
            eprintln!("rustx-native: the page could not be printed: {why}");
        }
    });
}

/// The page, as a PNG file in the temporary folder.
fn picture(doc: &mut dyn Document) -> Result<std::path::PathBuf, String> {
    let (w, h, pixels) = paint(doc);
    let file = std::env::temp_dir().join(format!("rustx-print-{}.png", std::process::id()));
    let out = std::fs::File::create(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(out), w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&pixels)
        .map_err(|e| e.to_string())?;
    Ok(file)
}

/// Every pixel of the page, at the window's size, painted on the processor.
pub(crate) fn paint(doc: &mut dyn Document) -> (u32, u32, Vec<u8>) {
    let (w, h) = doc.inner().viewport().window_size;
    let scale = doc.inner().viewport().scale_f64();
    doc.inner_mut().resolve_at_frame_time();
    let mut inner = doc.inner_mut();
    let scene = crate::damage::record(w, h, |p| {
        blitz_paint::paint_scene(p, &mut inner, scale, w, h, 0, 0);
    });
    drop(inner);
    let mut renderer = anyrender_vello_cpu::VelloCpuImageRenderer::new(w, h);
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    renderer.render(|p| scene.replay(p, kurbo::Affine::IDENTITY), &mut pixels);
    (w, h, pixels)
}
