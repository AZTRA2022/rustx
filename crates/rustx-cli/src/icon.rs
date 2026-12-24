//! A logo given as a PNG, put into the two formats that are not one.
//!
//! Both `.ico` (since Windows Vista) and `.icns` (since macOS 10.7) can
//! hold a PNG as it is, so converting means writing a directory in front
//! of the same bytes: no image is decoded, scaled or re-encoded.

/// The width and height a PNG says in its first chunk, or `None` for
/// bytes that are not a PNG.
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || &bytes[..8] != SIGNATURE || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let word =
        |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    Some((word(16), word(20)))
}

/// An `.icns` holding the PNG at the one size it is.
pub fn icns_from_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let (width, height) = png_size(bytes).ok_or("the logo is not a PNG")?;
    let kind: &[u8; 4] = match (width, height) {
        (16, 16) => b"icp4",
        (32, 32) => b"icp5",
        (64, 64) => b"icp6",
        (128, 128) => b"ic07",
        (256, 256) => b"ic08",
        (512, 512) => b"ic09",
        (1024, 1024) => b"ic10",
        _ => {
            return Err(format!(
                "the logo is {width}x{height}; an .icns made from a PNG needs a square \
                 of 16, 32, 64, 128, 256, 512 or 1024"
            ));
        }
    };
    let mut out = Vec::with_capacity(bytes.len() + 16);
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&((bytes.len() + 16) as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(&((bytes.len() + 8) as u32).to_be_bytes());
    out.extend_from_slice(bytes);
    Ok(out)
}

/// An `.ico` holding the PNG, for a logo of 256x256 or less.
pub fn ico_from_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let (width, height) = png_size(bytes).ok_or("the logo is not a PNG")?;
    if width > 256 || height > 256 {
        return Err(format!(
            "the logo is {width}x{height}; an .ico holds at most 256x256"
        ));
    }
    // A size of 256 is written 0: the field is one byte.
    let side = |n: u32| if n == 256 { 0 } else { n as u8 };
    let mut out = Vec::with_capacity(bytes.len() + 22);
    out.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
    out.extend_from_slice(&[side(width), side(height), 0, 0]);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(bytes);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes.extend_from_slice(&[8, 6, 0, 0, 0]);
        bytes
    }

    #[test]
    fn an_icns_names_the_size_and_carries_the_png() {
        let image = png(256, 256);
        let icns = icns_from_png(&image).expect("an icns");
        assert_eq!(&icns[0..4], b"icns");
        assert_eq!(
            u32::from_be_bytes(icns[4..8].try_into().unwrap()) as usize,
            icns.len()
        );
        assert_eq!(&icns[8..12], b"ic08");
        assert_eq!(&icns[16..], &image[..]);
        assert!(icns_from_png(&png(300, 300)).is_err());
    }

    #[test]
    fn an_ico_writes_256_as_zero_and_points_at_the_png() {
        let image = png(256, 256);
        let ico = ico_from_png(&image).expect("an ico");
        assert_eq!(&ico[0..6], &[0, 0, 1, 0, 1, 0]);
        assert_eq!((ico[6], ico[7]), (0, 0));
        assert_eq!(u32::from_le_bytes(ico[18..22].try_into().unwrap()), 22);
        assert_eq!(&ico[22..], &image[..]);
        assert!(ico_from_png(&png(512, 512)).is_err());
        assert!(ico_from_png(b"not a png at all, no").is_err());
    }
}
