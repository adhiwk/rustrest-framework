use bytes::Bytes;
use futures_util::{StreamExt, stream};
use rustrest::{
    error::AppError,
    storage::{Storage, StorageConfig, UploadPolicy, Visibility},
};

const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, b'I', b'H', b'D', b'R', 0, 0, 0,
    1,
];

fn chunks(
    parts: Vec<Vec<u8>>,
) -> impl futures_util::Stream<Item = Result<Bytes, AppError>> + Unpin {
    stream::iter(parts.into_iter().map(|p| Ok(Bytes::from(p))))
}

fn png_of(len: usize) -> Vec<u8> {
    let mut v = PNG.to_vec();
    v.resize(len.max(PNG.len()), 0);
    v
}

#[tokio::test]
async fn put_png_ok() {
    let s = Storage::in_memory("/storage", 1024 * 1024);
    let data = png_of(5000);
    // pecah di tengah signature agar deteksi harus menunggu beberapa chunk
    let stored = s
        .put_stream(
            chunks(vec![data[..3].to_vec(), data[3..].to_vec()]),
            &UploadPolicy::images(),
        )
        .await
        .unwrap();
    assert_eq!(stored.mime, "image/png");
    assert_eq!(stored.size, 5000);
    assert!(stored.key.starts_with("private/"), "{}", stored.key);
    assert!(stored.key.ends_with(".png"));
    assert_eq!(s.list_keys("").await.unwrap(), vec![stored.key.clone()]);
}

#[tokio::test]
async fn public_policy_uses_public_prefix() {
    let s = Storage::in_memory("/storage", 1024 * 1024);
    let stored = s
        .put_stream(chunks(vec![png_of(100)]), &UploadPolicy::images().public())
        .await
        .unwrap();
    assert!(stored.key.starts_with("public/"), "{}", stored.key);
}

#[tokio::test]
async fn html_disguised_as_png_rejected_415() {
    let s = Storage::in_memory("/storage", 1024 * 1024);
    let err = s
        .put_stream(
            chunks(vec![b"<html><script>alert(1)</script></html>".to_vec()]),
            &UploadPolicy::images(),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::UnsupportedMediaType(_)), "{err:?}");
    assert!(s.list_keys("").await.unwrap().is_empty());
}

#[tokio::test]
async fn pdf_not_allowed_by_images_policy_415() {
    let s = Storage::in_memory("/storage", 1024 * 1024);
    let err = s
        .put_stream(
            chunks(vec![b"%PDF-1.7\n%....".to_vec()]),
            &UploadPolicy::images(),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::UnsupportedMediaType(_)), "{err:?}");
}

#[tokio::test]
async fn three_byte_file_rejected_415_without_panic() {
    let s = Storage::in_memory("/storage", 1024 * 1024);
    let err = s
        .put_stream(
            chunks(vec![vec![0x89, b'P', b'N']]),
            &UploadPolicy::images(),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::UnsupportedMediaType(_)), "{err:?}");
}

#[tokio::test]
async fn over_policy_limit_413_and_no_object_left() {
    let s = Storage::in_memory("/storage", 1024 * 1024);
    let data = png_of(10_000);
    let err = s
        .put_stream(
            chunks(data.chunks(1000).map(<[u8]>::to_vec).collect()),
            &UploadPolicy::images().max_bytes(4096),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::PayloadTooLarge(_)), "{err:?}");
    assert!(s.list_keys("").await.unwrap().is_empty());
}

#[tokio::test]
async fn policy_max_clamped_to_global() {
    let s = Storage::in_memory("/storage", 1024);
    let err = s
        .put_stream(
            chunks(vec![png_of(2048)]),
            &UploadPolicy::images().max_bytes(10 * 1024 * 1024),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::PayloadTooLarge(_)), "{err:?}");
}

#[tokio::test]
async fn stream_error_aborts_and_no_object_left() {
    let s = Storage::in_memory("/storage", 1024 * 1024);
    let parts: Vec<Result<Bytes, AppError>> = vec![
        Ok(Bytes::from(png_of(600))),
        Err(AppError::BadRequest("koneksi putus".into())),
    ];
    let err = s
        .put_stream(stream::iter(parts), &UploadPolicy::images())
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::BadRequest(_)), "{err:?}");
    assert!(s.list_keys("").await.unwrap().is_empty());
}

#[tokio::test]
async fn empty_stream_400() {
    let s = Storage::in_memory("/storage", 1024 * 1024);
    let err = s
        .put_stream(chunks(vec![]), &UploadPolicy::images())
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::BadRequest(_)), "{err:?}");
}

#[tokio::test]
async fn delete_and_read_back() {
    let s = Storage::in_memory("/storage", 1024 * 1024);
    let data = png_of(700);
    let stored = s
        .put_stream(chunks(vec![data.clone()]), &UploadPolicy::images())
        .await
        .unwrap();
    assert_eq!(s.read_all(&stored.key).await.unwrap(), data);
    s.delete(&stored.key).await.unwrap();
    assert!(s.list_keys("").await.unwrap().is_empty());
}

#[test]
fn public_url_joins_base() {
    let s = Storage::in_memory("https://cdn.example.com/", 1024);
    assert_eq!(
        s.public_url("public/2026/12/a.png"),
        "https://cdn.example.com/public/2026/12/a.png"
    );
}

#[test]
fn s3_config_without_bucket_is_error() {
    let vars = |k: &str| match k {
        "STORAGE_DRIVER" => Some("s3".to_string()),
        "STORAGE_PUBLIC_BASE_URL" => Some("https://cdn.example.com".to_string()),
        _ => None,
    };
    let err = StorageConfig::from_vars(vars).unwrap_err();
    assert!(err.contains("S3_BUCKET"), "{err}");
}

#[test]
fn s3_config_without_public_base_url_is_error() {
    let vars = |k: &str| match k {
        "STORAGE_DRIVER" => Some("s3".to_string()),
        "S3_BUCKET" => Some("b".to_string()),
        _ => None,
    };
    let err = StorageConfig::from_vars(vars).unwrap_err();
    assert!(err.contains("STORAGE_PUBLIC_BASE_URL"), "{err}");
}

/// Varian `S3` selalu ada (feature aditif); tanpa feature `s3` ditolak saat start.
#[test]
fn s3_driver_follows_s3_feature() {
    let vars = |k: &str| match k {
        "STORAGE_DRIVER" => Some("s3".to_string()),
        "S3_BUCKET" => Some("b".to_string()),
        "S3_ENDPOINT" => Some("http://localhost:9000".to_string()),
        "STORAGE_PUBLIC_BASE_URL" => Some("https://cdn.example.com".to_string()),
        _ => None,
    };
    let result = Storage::from_config(&StorageConfig::from_vars(vars).unwrap());
    #[cfg(feature = "s3")]
    assert_eq!(result.map(|s| s.driver()).unwrap(), "s3");
    #[cfg(not(feature = "s3"))]
    assert!(result.err().unwrap().contains("feature `s3`"));
}

#[test]
fn local_is_default_driver() {
    let cfg = StorageConfig::from_vars(|_| None).unwrap();
    assert_eq!(cfg.public_base_url, "/storage");
    assert_eq!(cfg.upload_max_bytes, 10_485_760);
    assert_eq!(Visibility::Public.as_str(), "public");
}

#[tokio::test]
async fn short_stream_is_not_polled_after_completion() {
    // Sebagian stream (mis. field multipart) panik bila di-poll lagi setelah selesai; `fuse` di sini
    // tidak dipakai agar perilaku itu tetap terlihat.
    struct Once(Option<Bytes>, bool);
    impl futures_util::Stream for Once {
        type Item = Result<Bytes, AppError>;
        fn poll_next(
            mut self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Self::Item>> {
            assert!(!self.1, "di-poll setelah selesai");
            match self.0.take() {
                Some(b) => std::task::Poll::Ready(Some(Ok(b))),
                None => {
                    self.1 = true;
                    std::task::Poll::Ready(None)
                }
            }
        }
    }
    let s = Storage::in_memory("/storage", 1024 * 1024);
    let stored = s
        .put_stream(
            Once(Some(Bytes::from(png_of(100))), false),
            &UploadPolicy::images(),
        )
        .await
        .unwrap();
    assert_eq!(stored.size, 100);
}

#[tokio::test(start_paused = true)]
async fn stalled_upload_times_out_and_leaves_nothing() {
    let s = Storage::in_memory("/storage", 1024 * 1024);
    let body =
        stream::iter(vec![Ok::<_, AppError>(Bytes::from(png_of(600)))]).chain(stream::pending());
    let err = s
        .put_stream(Box::pin(body), &UploadPolicy::images())
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::BadRequest(_)), "{err:?}");
    assert!(s.list_keys("").await.unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn stalled_before_first_byte_times_out() {
    let s = Storage::in_memory("/storage", 1024 * 1024);
    let err = s
        .put_stream(
            Box::pin(stream::pending::<Result<Bytes, AppError>>()),
            &UploadPolicy::images(),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::BadRequest(_)), "{err:?}");
}

#[test]
fn idle_timeout_default_30s() {
    let cfg = StorageConfig::from_vars(|_| None).unwrap();
    assert_eq!(cfg.upload_idle_timeout, std::time::Duration::from_secs(30));
}
