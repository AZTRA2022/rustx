//! From what a camera sends to what a page shows.
//!
//! Every conversion here is plain Rust over a byte slice, so every one
//! of them is tested on whatever machine the tests run on — a machine
//! with no camera, which is most of them.
//!
//! - YUYV (4:2:2, two pixels in four bytes) to RGBA, BT.601 limited
//!   range, the colour space every UVC webcam uses for it.
//! - 24-bit RGB and 32-bit BGRX (Media Foundation's `RGB32`) to RGBA.
//! - MJPEG: a camera's JPEG often leaves out its Huffman tables, which
//!   the MJPEG convention fixes once and for all; [`complete_jpeg`]
//!   puts them back so that any JPEG decoder reads the frame.
//! - RGBA to PNG (zlib through `flate2`, already a dependency), and any
//!   image to a `data:` URL that an `<img src>` loads.

use std::borrow::Cow;

use crate::error::OsError;

fn clamp(value: i32) -> u8 {
    value.clamp(0, 255) as u8
}

/// One pixel, BT.601 limited range (Y in 16..=235), integer arithmetic.
fn yuv(y: u8, u: u8, v: u8) -> [u8; 3] {
    let c = 298 * (i32::from(y) - 16);
    let d = i32::from(u) - 128;
    let e = i32::from(v) - 128;
    [
        clamp((c + 409 * e + 128) >> 8),
        clamp((c - 100 * d - 208 * e + 128) >> 8),
        clamp((c + 516 * d + 128) >> 8),
    ]
}

/// YUYV (`Y0 U Y1 V` for each pair of pixels) to RGBA, opaque.
///
/// `stride` is the length of one row in bytes as the driver laid it
/// out (`bytesperline`), which may be more than `width * 2`.
pub fn yuyv_to_rgba(
    data: &[u8],
    width: u32,
    height: u32,
    stride: usize,
) -> Result<Vec<u8>, OsError> {
    let (width, height) = (width as usize, height as usize);
    let stride = stride.max(width * 2);
    if width % 2 != 0 || data.len() < stride * (height.saturating_sub(1)) + width * 2 {
        return Err(OsError::Failed(format!(
            "a YUYV frame of {width}×{height} needs {} bytes, the camera gave {}",
            stride * height,
            data.len()
        )));
    }
    let mut out = vec![0u8; width * height * 4];
    for (row, line) in out.chunks_exact_mut(width * 4).enumerate() {
        let source = &data[row * stride..row * stride + width * 2];
        for (pair, pixels) in source
            .as_chunks::<4>()
            .0
            .iter()
            .zip(line.as_chunks_mut::<8>().0)
        {
            let [y0, u, y1, v] = [pair[0], pair[1], pair[2], pair[3]];
            let [r, g, b] = yuv(y0, u, v);
            pixels[..4].copy_from_slice(&[r, g, b, 255]);
            let [r, g, b] = yuv(y1, u, v);
            pixels[4..].copy_from_slice(&[r, g, b, 255]);
        }
    }
    Ok(out)
}

/// Packed 24-bit RGB to RGBA, opaque.
pub fn rgb_to_rgba(
    data: &[u8],
    width: u32,
    height: u32,
    stride: usize,
) -> Result<Vec<u8>, OsError> {
    let (width, height) = (width as usize, height as usize);
    let stride = stride.max(width * 3);
    if data.len() < stride * height.saturating_sub(1) + width * 3 {
        return Err(OsError::Failed(format!(
            "an RGB frame of {width}×{height} is shorter than it should be ({} bytes)",
            data.len()
        )));
    }
    let mut out = Vec::with_capacity(width * height * 4);
    for row in 0..height {
        for rgb in data[row * stride..row * stride + width * 3]
            .as_chunks::<3>()
            .0
        {
            out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    Ok(out)
}

/// 32-bit BGRX (Media Foundation's `RGB32`) to RGBA, opaque.
///
/// A negative `stride` is a bottom-up image, the way Windows lays out
/// a DIB: row 0 in memory is the bottom of the picture.
pub fn bgrx_to_rgba(
    data: &[u8],
    width: u32,
    height: u32,
    stride: isize,
) -> Result<Vec<u8>, OsError> {
    let (width, height) = (width as usize, height as usize);
    let step = stride.unsigned_abs().max(width * 4);
    if data.len() < step * height.saturating_sub(1) + width * 4 {
        return Err(OsError::Failed(format!(
            "a BGRX frame of {width}×{height} is shorter than it should be ({} bytes)",
            data.len()
        )));
    }
    let mut out = Vec::with_capacity(width * height * 4);
    for row in 0..height {
        let from = if stride < 0 { height - 1 - row } else { row };
        for bgrx in data[from * step..from * step + width * 4]
            .as_chunks::<4>()
            .0
        {
            out.extend_from_slice(&[bgrx[2], bgrx[1], bgrx[0], 255]);
        }
    }
    Ok(out)
}

/// Every `step`-th pixel of every `step`-th row: a whole-factor shrink,
/// with no filtering (a preview, not a photo).
pub fn shrink(rgba: &[u8], width: u32, height: u32, step: u32) -> (u32, u32, Vec<u8>) {
    let step = step.max(1) as usize;
    let (w, h) = (width as usize, height as usize);
    let (small_w, small_h) = (w.div_ceil(step), h.div_ceil(step));
    let mut out = Vec::with_capacity(small_w * small_h * 4);
    for y in (0..h).step_by(step) {
        let line = &rgba[y * w * 4..(y + 1) * w * 4];
        for pixel in line.as_chunks::<4>().0.iter().step_by(step) {
            out.extend_from_slice(pixel);
        }
    }
    (small_w as u32, small_h as u32, out)
}

/// The standard Huffman tables of JPEG's Annex K.3, as one DHT segment:
/// the tables the MJPEG convention says a frame without its own uses.
const DHT: [u8; 420] = include!("dht.in");

/// The frame, with the standard Huffman tables put in if it has none.
///
/// A UVC camera's MJPEG frame is "restricted JPEG": it leaves the DHT
/// segment out to save 420 bytes a frame. A frame that has its own is
/// handed back untouched.
pub fn complete_jpeg(jpeg: &[u8]) -> Cow<'_, [u8]> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return Cow::Borrowed(jpeg);
    }
    // Walk the segments up to the start of scan, looking for a DHT.
    let mut at = 2;
    while at + 4 <= jpeg.len() {
        if jpeg[at] != 0xFF {
            break;
        }
        let marker = jpeg[at + 1];
        if marker == 0xC4 {
            return Cow::Borrowed(jpeg);
        }
        if marker == 0xDA {
            break;
        }
        let length = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        at += 2 + length;
    }
    let mut out = Vec::with_capacity(jpeg.len() + DHT.len());
    out.extend_from_slice(&jpeg[..2]);
    out.extend_from_slice(&DHT);
    out.extend_from_slice(&jpeg[2..]);
    Cow::Owned(out)
}

/// The width and height a JPEG says it has, read from its SOF segment.
pub fn jpeg_size(jpeg: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    while at + 9 <= jpeg.len() {
        if jpeg[at] != 0xFF {
            return None;
        }
        let marker = jpeg[at + 1];
        let length = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        // SOF0..SOF15, except DHT (C4), JPG (C8) and DAC (CC).
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let height = u16::from_be_bytes([jpeg[at + 5], jpeg[at + 6]]);
            let width = u16::from_be_bytes([jpeg[at + 7], jpeg[at + 8]]);
            return Some((u32::from(width), u32::from(height)));
        }
        if marker == 0xDA {
            return None;
        }
        at += 2 + length;
    }
    None
}

/// A JPEG frame to RGBA, with `zune-jpeg` (the `camera` feature).
#[cfg(feature = "camera")]
pub fn jpeg_to_rgba(jpeg: &[u8]) -> Result<(u32, u32, Vec<u8>), OsError> {
    use zune_jpeg::JpegDecoder;
    use zune_jpeg::zune_core::bytestream::ZCursor;
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;

    let jpeg = complete_jpeg(jpeg);
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(&jpeg[..]), options);
    let pixels = decoder.decode().map_err(|error| {
        OsError::Failed(format!("a camera frame is not a JPEG we can read: {error}"))
    })?;
    let (width, height) = decoder
        .dimensions()
        .ok_or_else(|| OsError::Failed("a camera frame has no size".to_string()))?;
    Ok((width as u32, height as u32, pixels))
}

/// Without the `camera` feature there is no JPEG decoder: said, with
/// the feature to turn on.
#[cfg(not(feature = "camera"))]
pub fn jpeg_to_rgba(_jpeg: &[u8]) -> Result<(u32, u32, Vec<u8>), OsError> {
    Err(OsError::Failed(
        "this camera sends JPEG frames, and turning them into pixels needs the \
         `camera` feature of rustx-os (zune-jpeg). Showing them in a page does not: \
         `Frame::image_url` hands the JPEG over as it is."
            .to_string(),
    ))
}

/// How hard [`png`] squeezes a file to keep. Level 1: level 6 costs
/// several times the time for a third less size.
const PNG_LEVEL: u32 = 1;

/// RGBA to a PNG file, in memory.
pub fn png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, OsError> {
    png_at(rgba, width, height, PNG_LEVEL)
}

/// RGBA to a PNG that is not compressed at all (deflate's stored
/// blocks): what a preview frame is, decoded once and thrown away.
/// Measured at 640×480: about 6 ms a frame with the `data:` URL around
/// it; level 1 through flate2 cost several times that.
pub fn png_stored(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, OsError> {
    png_at(rgba, width, height, 0)
}

fn png_at(rgba: &[u8], width: u32, height: u32, level: u32) -> Result<Vec<u8>, OsError> {
    use std::io::Write;
    let row = width as usize * 4;
    if rgba.len() != row * height as usize || width == 0 || height == 0 {
        return Err(OsError::Failed(format!(
            "{} bytes are not a {width}×{height} RGBA image",
            rgba.len()
        )));
    }
    let idat = if level == 0 {
        stored_zlib(rgba, row)
    } else {
        let mut zlib = flate2::write::ZlibEncoder::new(
            Vec::with_capacity(rgba.len() / 2),
            flate2::Compression::new(level),
        );
        for line in rgba.chunks_exact(row) {
            // Filter type 0 (none) before every row.
            let written = zlib.write_all(&[0]).and_then(|()| zlib.write_all(line));
            written
                .map_err(|error| OsError::Failed(format!("a PNG could not be made: {error}")))?;
        }
        zlib.finish()
            .map_err(|error| OsError::Failed(format!("a PNG could not be made: {error}")))?
    };

    let mut out = Vec::with_capacity(idat.len() + 64);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    // Eight bits a channel, colour type 6 (RGBA), deflate, adaptive, not interlaced.
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &idat);
    chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

/// The rows, each behind filter byte 0, as a zlib stream of stored
/// (uncompressed) deflate blocks: copies and two checksums, no search.
fn stored_zlib(rgba: &[u8], row: usize) -> Vec<u8> {
    let mut raw = Vec::with_capacity(rgba.len() + rgba.len() / row);
    for line in rgba.chunks_exact(row) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    let blocks = raw.len().div_ceil(65_535).max(1);
    let mut out = Vec::with_capacity(raw.len() + blocks * 5 + 6);
    // CMF/FLG: deflate, 32K window, no dictionary, fastest; a multiple of 31.
    out.extend_from_slice(&[0x78, 0x01]);
    let mut pieces = raw.chunks(65_535).peekable();
    if pieces.peek().is_none() {
        out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(piece) = pieces.next() {
        let length = piece.len() as u16;
        out.push(u8::from(pieces.peek().is_none()));
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(piece);
    }
    // Adler-32, summed in runs short enough not to overflow.
    let (mut a, mut b) = (1u32, 0u32);
    for run in raw.chunks(5552) {
        for &byte in run {
            a += u32::from(byte);
            b += a;
        }
        a %= 65_521;
        b %= 65_521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = flate2::Crc::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.sum().to_be_bytes());
}

/// `data:<mime>;base64,<bytes>`: what an `<img src>` loads with no file.
pub fn data_url(mime: &str, bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(mime.len() + 13 + bytes.len().div_ceil(3) * 4);
    out.extend_from_slice(b"data:");
    out.extend_from_slice(mime.as_bytes());
    out.extend_from_slice(b";base64,");
    let whole = bytes.len() / 3 * 3;
    for three in bytes[..whole].as_chunks::<3>().0 {
        let n = (u32::from(three[0]) << 16) | (u32::from(three[1]) << 8) | u32::from(three[2]);
        out.extend_from_slice(&[
            ALPHABET[(n >> 18) as usize & 63],
            ALPHABET[(n >> 12) as usize & 63],
            ALPHABET[(n >> 6) as usize & 63],
            ALPHABET[n as usize & 63],
        ]);
    }
    let rest = &bytes[whole..];
    if !rest.is_empty() {
        let n = (u32::from(rest[0]) << 16) | (u32::from(*rest.get(1).unwrap_or(&0)) << 8);
        out.push(ALPHABET[(n >> 18) as usize & 63]);
        out.push(ALPHABET[(n >> 12) as usize & 63]);
        out.push(if rest.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63]
        } else {
            b'='
        });
        out.push(b'=');
    }
    // Only ASCII went in.
    String::from_utf8(out).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yuyv_black_white_and_grey_are_what_they_say() {
        // Y=16 is black, Y=235 white, U=V=128 no colour.
        let data = [16, 128, 235, 128, 126, 128, 126, 128];
        let rgba = yuyv_to_rgba(&data, 4, 1, 8).unwrap();
        assert_eq!(&rgba[0..4], &[0, 0, 0, 255]);
        assert_eq!(&rgba[4..8], &[255, 255, 255, 255]);
        // Y=126 is mid-grey: (126-16)*298/256 = 128.
        assert_eq!(&rgba[8..12], &[128, 128, 128, 255]);
        assert_eq!(&rgba[8..12], &rgba[12..16]);
    }

    #[test]
    fn yuyv_red_is_red() {
        // BT.601 limited-range pure red: Y=81, U=90, V=240.
        let rgba = yuyv_to_rgba(&[81, 90, 81, 240], 2, 1, 4).unwrap();
        let [r, g, b, a] = [rgba[0], rgba[1], rgba[2], rgba[3]];
        assert!(r >= 250 && g <= 3 && b <= 3 && a == 255, "{r} {g} {b}");
    }

    #[test]
    fn yuyv_rows_follow_the_stride_not_the_width() {
        // Two rows of one pixel pair, with four bytes of padding each.
        let data = [16, 128, 16, 128, 9, 9, 9, 9, 235, 128, 235, 128, 9, 9, 9, 9];
        let rgba = yuyv_to_rgba(&data, 2, 2, 8).unwrap();
        assert_eq!(
            rgba,
            [
                0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255
            ]
        );
    }

    #[test]
    fn a_short_yuyv_frame_is_refused_not_read_past() {
        assert!(yuyv_to_rgba(&[0; 7], 2, 2, 4).is_err());
        assert!(
            yuyv_to_rgba(&[0; 6], 3, 1, 6).is_err(),
            "an odd width has no pairs"
        );
    }

    #[test]
    fn bgrx_is_swapped_and_bottom_up_is_flipped() {
        let data = [1, 2, 3, 0, 4, 5, 6, 0];
        assert_eq!(
            bgrx_to_rgba(&data, 1, 2, 4).unwrap(),
            [3, 2, 1, 255, 6, 5, 4, 255]
        );
        assert_eq!(
            bgrx_to_rgba(&data, 1, 2, -4).unwrap(),
            [6, 5, 4, 255, 3, 2, 1, 255]
        );
        assert_eq!(rgb_to_rgba(&[1, 2, 3], 1, 1, 3).unwrap(), [1, 2, 3, 255]);
    }

    #[test]
    fn a_jpeg_without_tables_gets_the_standard_ones_once() {
        // SOI, APP0 of 4 bytes, SOS: no DHT.
        let bare = [
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0, 0, 0xFF, 0xDA, 0x00, 0x02,
        ];
        let completed = complete_jpeg(&bare);
        assert_eq!(completed.len(), bare.len() + 420);
        assert_eq!(&completed[2..4], &[0xFF, 0xC4]);
        assert_eq!(u16::from_be_bytes([completed[4], completed[5]]), 418);
        // Already complete: untouched, not copied.
        assert!(matches!(complete_jpeg(&completed), Cow::Borrowed(_)));
        // Not a JPEG at all: untouched.
        assert!(matches!(complete_jpeg(b"hello"), Cow::Borrowed(_)));
    }

    /// A 16×16 red JPEG made by ffmpeg's MJPEG encoder, its DHT segment
    /// cut out the way a UVC camera sends it.
    const RED_NO_DHT: &[u8] = include_bytes!("red-16x16-no-dht.jpg");

    #[test]
    fn a_camera_jpeg_says_its_size_and_lacks_its_tables() {
        assert_eq!(jpeg_size(RED_NO_DHT), Some((16, 16)));
        assert_eq!(complete_jpeg(RED_NO_DHT).len(), RED_NO_DHT.len() + 420);
    }

    #[cfg(feature = "camera")]
    #[test]
    fn a_jpeg_without_tables_decodes_to_its_colour() {
        let (width, height, rgba) = jpeg_to_rgba(RED_NO_DHT).unwrap();
        assert_eq!((width, height, rgba.len()), (16, 16, 16 * 16 * 4));
        let [r, g, b, a] = [rgba[0], rgba[1], rgba[2], rgba[3]];
        assert!(r > 230 && g < 25 && b < 25 && a == 255, "{r} {g} {b} {a}");
    }

    #[test]
    fn the_size_of_a_jpeg_is_read_from_its_frame_header() {
        // SOF0: length 17, precision 8, height 480, width 640.
        let jpeg = [
            0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 8, 0x01, 0xE0, 0x02, 0x80, 3,
        ];
        assert_eq!(jpeg_size(&jpeg), Some((640, 480)));
        assert_eq!(jpeg_size(&[0xFF, 0xD8]), None);
    }

    #[test]
    fn a_png_has_its_signature_its_size_and_valid_checksums() {
        let rgba = [255, 0, 0, 255, 0, 255, 0, 128];
        let file = png(&rgba, 2, 1).unwrap();
        assert_eq!(&file[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&file[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes(file[16..20].try_into().unwrap()), 2);
        assert_eq!(u32::from_be_bytes(file[20..24].try_into().unwrap()), 1);
        // The IHDR CRC, recomputed.
        let mut crc = flate2::Crc::new();
        crc.update(&file[12..29]);
        assert_eq!(
            u32::from_be_bytes(file[29..33].try_into().unwrap()),
            crc.sum()
        );
        // The pixels come back out of the IDAT.
        let idat_len = u32::from_be_bytes(file[33..37].try_into().unwrap()) as usize;
        assert_eq!(&file[37..41], b"IDAT");
        let mut inflated = Vec::new();
        use std::io::Read;
        flate2::read::ZlibDecoder::new(&file[41..41 + idat_len])
            .read_to_end(&mut inflated)
            .unwrap();
        assert_eq!(inflated, [0, 255, 0, 0, 255, 0, 255, 0, 128]);
        assert!(file.ends_with(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]));
        assert!(png(&rgba, 3, 1).is_err());
    }

    #[test]
    fn shrinking_keeps_every_nth_pixel() {
        // 3×2, pixels numbered 0..6.
        let rgba: Vec<u8> = (0..6u8).flat_map(|i| [i, i, i, 255]).collect();
        let (w, h, small) = shrink(&rgba, 3, 2, 2);
        assert_eq!((w, h), (2, 1));
        assert_eq!(small, [0, 0, 0, 255, 2, 2, 2, 255]);
        assert_eq!(shrink(&rgba, 3, 2, 1).2, rgba);
    }

    #[test]
    fn a_stored_png_inflates_to_the_same_rows() {
        use std::io::Read;
        // Big enough for three stored blocks.
        let rgba: Vec<u8> = (0..200 * 100 * 4).map(|i| (i * 7 % 251) as u8).collect();
        let file = png_stored(&rgba, 200, 100).unwrap();
        let idat_len = u32::from_be_bytes(file[33..37].try_into().unwrap()) as usize;
        let mut inflated = Vec::new();
        flate2::read::ZlibDecoder::new(&file[41..41 + idat_len])
            .read_to_end(&mut inflated)
            .unwrap();
        let mut expected = Vec::new();
        for line in rgba.as_chunks::<800>().0 {
            expected.push(0);
            expected.extend_from_slice(line);
        }
        assert_eq!(
            inflated, expected,
            "the zlib checksum is checked by the decoder too"
        );
    }

    #[test]
    fn data_urls_are_standard_base64() {
        assert_eq!(data_url("text/plain", b"hi"), "data:text/plain;base64,aGk=");
        assert_eq!(data_url("a/b", b"foob"), "data:a/b;base64,Zm9vYg==");
        assert_eq!(data_url("a/b", b"foobar"), "data:a/b;base64,Zm9vYmFy");
        assert_eq!(data_url("a/b", b""), "data:a/b;base64,");
    }
}
