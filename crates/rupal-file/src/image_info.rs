//! The image facts that PHP's GD toolkit reads with `getimagesize()`:
//! width, height and type of PNG, GIF, JPEG and WebP files. Used for `FileIsImage` and `ImageItem::preSave()` (width, height).

/// Width, height and MIME type of an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageInfo {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `image/png`, `image/gif`, `image/jpeg`, `image/webp`.
    pub mime: &'static str,
}

fn be16(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?])))
}

fn le16(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?])))
}

fn be32(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *b.get(i)?,
        *b.get(i + 1)?,
        *b.get(i + 2)?,
        *b.get(i + 3)?,
    ]))
}

fn le24(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(i)?,
        *b.get(i + 1)?,
        *b.get(i + 2)?,
        0,
    ]))
}

/// `getimagesize()` for the types above; `None` for anything else.
pub fn image_info(b: &[u8]) -> Option<ImageInfo> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") && b.get(12..16) == Some(b"IHDR") {
        return Some(ImageInfo {
            width: be32(b, 16)?,
            height: be32(b, 20)?,
            mime: "image/png",
        });
    }
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        return Some(ImageInfo {
            width: le16(b, 6)?,
            height: le16(b, 8)?,
            mime: "image/gif",
        });
    }
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        let (width, height) = match b.get(12..16)? {
            b"VP8 " => (le16(b, 26)? & 0x3fff, le16(b, 28)? & 0x3fff),
            b"VP8L" => {
                let bits = u32::from_le_bytes([*b.get(21)?, *b.get(22)?, *b.get(23)?, *b.get(24)?]);
                ((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1)
            }
            b"VP8X" => (le24(b, 24)? + 1, le24(b, 27)? + 1),
            _ => return None,
        };
        return Some(ImageInfo {
            width,
            height,
            mime: "image/webp",
        });
    }
    if b.starts_with(&[0xff, 0xd8]) {
        let mut i = 2;
        while i + 4 <= b.len() {
            if b[i] != 0xff {
                return None;
            }
            let marker = b[i + 1];
            if marker == 0xff {
                i += 1;
                continue;
            }
            let len = usize::try_from(be16(b, i + 2)?).ok()?;
            // SOF0..SOF15 without DHT (C4), JPG (C8) and DAC (CC).
            if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                return Some(ImageInfo {
                    height: be16(b, i + 5)?,
                    width: be16(b, i + 7)?,
                    mime: "image/jpeg",
                });
            }
            i += 2 + len;
        }
        return None;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_gif_jpeg_webp_headers() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&120u32.to_be_bytes());
        png.extend_from_slice(&80u32.to_be_bytes());
        assert_eq!(
            image_info(&png),
            Some(ImageInfo {
                width: 120,
                height: 80,
                mime: "image/png"
            })
        );
        let gif = b"GIF89a\x0a\x00\x05\x00";
        assert_eq!(image_info(gif).map(|i| (i.width, i.height)), Some((10, 5)));
        // SOI, APP0 (len 4), SOF0 (height 7, width 9).
        let jpeg = [
            0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00, 0xff, 0xc0, 0x00, 0x11, 0x08, 0x00,
            0x07, 0x00, 0x09,
        ];
        assert_eq!(
            image_info(&jpeg).map(|i| (i.width, i.height, i.mime)),
            Some((9, 7, "image/jpeg"))
        );
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\0\0\0\0\0\0\0\0".to_vec();
        webp.extend_from_slice(&[99, 0, 0, 49, 0, 0]);
        assert_eq!(
            image_info(&webp).map(|i| (i.width, i.height)),
            Some((100, 50))
        );
        assert_eq!(image_info(b"not an image"), None);
    }
}
