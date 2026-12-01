//! Deteksi tipe file dari isi (magic bytes). Header `Content-Type` dan ekstensi
//! dari client tidak pernah dipercaya.

/// Jumlah byte awal yang cukup untuk mengenali semua tipe yang didukung.
pub const SNIFF_LEN: usize = 262;

/// Tipe yang dikenali: `(mime, ext)`. Sengaja tidak memuat SVG/HTML/XML atau
/// apa pun yang bisa dieksekusi browser.
pub const KNOWN: &[(&str, &str)] = &[
    ("image/jpeg", "jpg"),
    ("image/png", "png"),
    ("image/webp", "webp"),
    ("image/gif", "gif"),
    ("application/pdf", "pdf"),
];

pub fn detect(head: &[u8]) -> Option<(&'static str, &'static str)> {
    let mime = infer::get(head)?.mime_type();
    KNOWN.iter().copied().find(|(m, _)| *m == mime)
}

/// Mime dari ekstensi yang dibuat server (untuk menyajikan file publik local).
pub fn mime_for_ext(ext: &str) -> Option<&'static str> {
    KNOWN.iter().find(|(_, e)| *e == ext).map(|(m, _)| *m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_png_jpeg_webp_gif_pdf() {
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];
        let jpg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F', 0];
        let webp = *b"RIFF\x24\x00\x00\x00WEBPVP8 ";
        let gif = *b"GIF89a\x01\x00\x01\x00";
        let pdf = *b"%PDF-1.7\n";
        assert_eq!(detect(&png), Some(("image/png", "png")));
        assert_eq!(detect(&jpg), Some(("image/jpeg", "jpg")));
        assert_eq!(detect(&webp), Some(("image/webp", "webp")));
        assert_eq!(detect(&gif), Some(("image/gif", "gif")));
        assert_eq!(detect(&pdf), Some(("application/pdf", "pdf")));
    }

    #[test]
    fn detect_svg_html_returns_none() {
        assert_eq!(
            detect(br#"<svg xmlns="http://www.w3.org/2000/svg"></svg>"#),
            None
        );
        assert_eq!(detect(b"<!DOCTYPE html><html></html>"), None);
        assert_eq!(detect(b"PK\x03\x04zip"), None);
    }

    #[test]
    fn detect_three_bytes_returns_none() {
        assert_eq!(detect(&[0x89, b'P', b'N']), None);
        assert_eq!(detect(&[]), None);
    }

    #[test]
    fn mime_for_known_ext_only() {
        assert_eq!(mime_for_ext("png"), Some("image/png"));
        assert_eq!(mime_for_ext("svg"), None);
    }
}
