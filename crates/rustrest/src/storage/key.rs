//! Nama objek dibuat server; nama asli client hanya untuk `Content-Disposition`.

use chrono::{DateTime, Datelike, Utc};
use uuid::Uuid;

use super::Visibility;

/// `public/YYYY/MM/<uuid>.<ext>` atau `private/YYYY/MM/<uuid>.<ext>`.
pub fn object_key(v: Visibility, ext: &str, now: DateTime<Utc>, id: Uuid) -> String {
    format!(
        "{}/{:04}/{:02}/{id}.{ext}",
        v.as_str(),
        now.year(),
        now.month()
    )
}

/// Nama tampilan yang aman: tanpa path, karakter kontrol, `<` `>` `"` `\`;
/// maksimal 255 karakter; kosong → `"file"`.
pub fn sanitize_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | '"' | '\\'))
        .take(255)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "file".into()
    } else {
        cleaned.to_string()
    }
}

/// Nilai `Content-Disposition` (RFC 6266/5987): fallback ASCII + `filename*` UTF-8.
pub fn content_disposition(inline: bool, name: &str) -> String {
    let kind = if inline { "inline" } else { "attachment" };
    // `name` sudah disanitasi (tanpa `"` dan `\\`), jadi aman di dalam tanda kutip.
    let ascii: String = name
        .chars()
        .map(|c| {
            if c.is_ascii() && !c.is_ascii_control() {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = name
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("{kind}; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn object_key_format() {
        let id = Uuid::parse_str("0b3c4f0e-8d3e-4c55-9d6f-0a1b2c3d4e5f").unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 1, 10, 0, 0).unwrap();
        assert_eq!(
            object_key(Visibility::Public, "png", now, id),
            "public/2026/12/0b3c4f0e-8d3e-4c55-9d6f-0a1b2c3d4e5f.png"
        );
        let jan = Utc.with_ymd_and_hms(2027, 1, 5, 0, 0, 0).unwrap();
        assert!(object_key(Visibility::Private, "pdf", jan, id).starts_with("private/2027/01/"));
    }

    #[test]
    fn content_disposition_ascii_and_utf8() {
        assert_eq!(
            content_disposition(false, "laporan akhir.pdf"),
            "attachment; filename=\"laporan akhir.pdf\"; filename*=UTF-8''laporan%20akhir.pdf"
        );
        assert_eq!(
            content_disposition(true, "foto ñ.png"),
            "inline; filename=\"foto _.png\"; filename*=UTF-8''foto%20%C3%B1.png"
        );
    }

    #[test]
    fn sanitize_name_cases() {
        assert_eq!(sanitize_name("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_name(r"C:\Users\a\foto.png"), "foto.png");
        assert_eq!(sanitize_name("a<b>\"c.png"), "abc.png");
        assert_eq!(sanitize_name("x\u{0}\ny.png"), "xy.png");
        assert_eq!(sanitize_name(&"a".repeat(300)).chars().count(), 255);
        assert_eq!(sanitize_name(""), "file");
        assert_eq!(sanitize_name("../"), "file");
        assert_eq!(sanitize_name("  laporan akhir.pdf  "), "laporan akhir.pdf");
    }
}
