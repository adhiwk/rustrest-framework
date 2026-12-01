use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

use rustrest::validation::{ValidatedRequest, plain_text};

use super::domain::Post;

/// Dipakai untuk create dan update (PUT = ganti penuh).
#[derive(Debug, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct PostRequest {
    #[validate(
        length(min = 1, max = 200, message = "panjang 1-200 karakter"),
        custom(function = "plain_text")
    )]
    pub title: String,
    #[validate(length(min = 1, max = 20000, message = "panjang 1-20000 karakter"))]
    pub body: String,
}

impl ValidatedRequest for PostRequest {
    fn normalize(mut self) -> Self {
        self.title = self.title.trim().to_string();
        // Body boleh berisi HTML terbatas; tag/atribut berbahaya (script, on*, javascript:) dibuang.
        self.body = ammonia::clean(self.body.trim());
        self
    }
}

#[derive(Debug, Serialize)]
pub struct PostResponse {
    pub id: Uuid,
    pub author_id: Uuid,
    pub title: String,
    pub body: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<Post> for PostResponse {
    fn from(p: Post) -> Self {
        Self {
            id: p.id,
            author_id: p.author_id,
            title: p.title,
            body: p.body,
            created_at: p.created_at,
            updated_at: p.updated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_script_and_rejects_html_title() {
        let req = PostRequest {
            title: "  Halo  ".into(),
            body: "<p>ok</p><script>alert(1)</script><a href=\"javascript:x\">l</a>".into(),
        }
        .into_valid()
        .unwrap();
        assert_eq!(req.title, "Halo");
        assert!(!req.body.contains("script"));
        assert!(!req.body.contains("javascript"));

        let bad = PostRequest {
            title: "<b>x</b>".into(),
            body: "y".into(),
        }
        .into_valid();
        assert!(bad.is_err());
    }
}
