//! `Storage`: satu API untuk local, S3, dan in-memory (test) di atas `object_store`.

use std::sync::Arc;

use bytes::{Bytes, BytesMut};
use chrono::Utc;
use futures_util::{Stream, StreamExt, TryStreamExt, stream::BoxStream};
use object_store::{
    Attribute, Attributes, ObjectStore, ObjectStoreExt, PutMultipartOptions, WriteMultipart,
    local::LocalFileSystem, memory::InMemory, path::Path,
};
use uuid::Uuid;

use super::{
    config::{StorageConfig, StorageDriver},
    detect::{SNIFF_LEN, detect},
    key::object_key,
    policy::UploadPolicy,
};
use crate::error::{AppError, AppResult};

/// Handle S3 untuk presigned URL dan atribut objek. Tanpa feature `s3` tipenya
/// `Infallible`: `Option<S3Handle>` selalu `None`, sehingga kode di bawah tetap satu
/// alur tanpa `cfg` di setiap pemakaian.
#[cfg(feature = "s3")]
type S3Handle = Arc<object_store::aws::AmazonS3>;
#[cfg(not(feature = "s3"))]
type S3Handle = std::convert::Infallible;

/// Jumlah part multipart yang boleh di-upload paralel per file.
const MAX_CONCURRENT_PARTS: usize = 4;

/// Hasil upload yang sudah tersimpan.
#[derive(Debug, Clone)]
pub struct Stored {
    pub key: String,
    pub mime: &'static str,
    pub size: u64,
}

#[derive(Clone)]
pub struct Storage {
    inner: Arc<Inner>,
}

struct Inner {
    store: Arc<dyn ObjectStore>,
    /// Ada hanya untuk driver S3 (presigned URL + atribut objek).
    s3: Option<S3Handle>,
    driver: &'static str,
    public_base_url: String,
    global_max: u64,
    #[cfg_attr(not(feature = "s3"), allow(dead_code))]
    ttl: std::time::Duration,
    idle: std::time::Duration,
}

impl Storage {
    pub fn from_config(c: &StorageConfig) -> Result<Self, String> {
        let (store, s3, driver): (Arc<dyn ObjectStore>, _, _) = match &c.driver {
            StorageDriver::Local { root } => {
                std::fs::create_dir_all(root)
                    .map_err(|e| format!("STORAGE_LOCAL_ROOT {}: {e}", root.display()))?;
                let fs = LocalFileSystem::new_with_prefix(root)
                    .map_err(|e| format!("STORAGE_LOCAL_ROOT {}: {e}", root.display()))?
                    .with_automatic_cleanup(true);
                (Arc::new(fs), None, "local")
            }
            #[cfg(not(feature = "s3"))]
            StorageDriver::S3 { .. } => {
                return Err(
                    "STORAGE_DRIVER=s3 butuh rustrest dengan feature `s3` (aktif secara default)"
                        .into(),
                );
            }
            #[cfg(feature = "s3")]
            StorageDriver::S3 {
                bucket,
                region,
                endpoint,
            } => {
                let mut b = object_store::aws::AmazonS3Builder::from_env()
                    .with_bucket_name(bucket)
                    .with_region(region);
                if let Some(ep) = endpoint {
                    b = b
                        .with_endpoint(ep)
                        .with_allow_http(ep.starts_with("http://"))
                        .with_virtual_hosted_style_request(false);
                }
                let s3 = Arc::new(b.build().map_err(|e| format!("konfigurasi S3: {e}"))?);
                (s3.clone() as Arc<dyn ObjectStore>, Some(s3), "s3")
            }
        };
        Ok(Self::build(store, s3, driver, c))
    }

    /// Storage di memori untuk test.
    pub fn in_memory(public_base_url: &str, global_max: u64) -> Self {
        let c = StorageConfig {
            driver: StorageDriver::Local {
                root: Default::default(),
            },
            public_base_url: public_base_url.trim_end_matches('/').to_string(),
            upload_max_bytes: global_max,
            download_url_ttl: std::time::Duration::from_secs(300),
            upload_idle_timeout: std::time::Duration::from_secs(30),
        };
        Self::build(Arc::new(InMemory::new()), None, "memory", &c)
    }

    fn build(
        store: Arc<dyn ObjectStore>,
        s3: Option<S3Handle>,
        driver: &'static str,
        c: &StorageConfig,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                store,
                s3,
                driver,
                public_base_url: c.public_base_url.clone(),
                global_max: c.upload_max_bytes,
                ttl: c.download_url_ttl,
                idle: c.upload_idle_timeout,
            }),
        }
    }

    /// `local` | `s3` | `memory`.
    pub fn driver(&self) -> &'static str {
        self.inner.driver
    }

    /// Batas global ukuran upload (`UPLOAD_MAX_BYTES`).
    pub fn max_bytes(&self) -> u64 {
        self.inner.global_max
    }

    /// Tulis stream sebagai objek baru. Tipe dideteksi dari isi; ukuran dibatasi
    /// `min(policy, global)` selama streaming. Gagal di tengah → upload di-abort.
    pub async fn put_stream<S>(&self, mut body: S, policy: &UploadPolicy) -> AppResult<Stored>
    where
        S: Stream<Item = Result<Bytes, AppError>> + Unpin,
    {
        let limit = policy.max_bytes.min(self.inner.global_max);
        let too_large =
            || AppError::PayloadTooLarge(format!("Ukuran file melebihi batas {limit} byte"));

        let mut head = BytesMut::new();
        // Stream (mis. field multipart) tidak boleh di-poll lagi setelah selesai.
        let mut ended = false;
        while head.len() < SNIFF_LEN {
            match self.next_chunk(&mut body).await? {
                Some(chunk) => head.extend_from_slice(&chunk?),
                None => {
                    ended = true;
                    break;
                }
            }
        }
        if head.is_empty() {
            return Err(AppError::BadRequest("File kosong".into()));
        }
        if head.len() as u64 > limit {
            return Err(too_large());
        }
        let (mime, ext) = detect(&head)
            .filter(|(mime, _)| policy.allows(mime))
            .ok_or_else(|| AppError::UnsupportedMediaType("Tipe file tidak diizinkan".into()))?;

        let key = object_key(policy.visibility, ext, Utc::now(), Uuid::new_v4());
        let mut opts = PutMultipartOptions::default();
        if self.inner.s3.is_some() {
            // LocalFileSystem menolak atribut; S3 menyimpannya sebagai metadata objek.
            let mut attrs = Attributes::new();
            attrs.insert(Attribute::ContentType, mime.into());
            opts.attributes = attrs;
        }
        let upload = self
            .inner
            .store
            .put_multipart_opts(&Path::from(key.as_str()), opts)
            .await
            .map_err(internal)?;
        let mut writer = WriteMultipart::new(upload);
        let mut size = head.len() as u64;
        writer.put(head.freeze());

        while !ended {
            let next = match self.next_chunk(&mut body).await {
                Ok(next) => next,
                Err(e) => return Err(abort(writer, e).await),
            };
            let chunk = match next {
                None => {
                    ended = true;
                    continue;
                }
                Some(Ok(chunk)) => chunk,
                Some(Err(e)) => return Err(abort(writer, e).await),
            };
            size += chunk.len() as u64;
            if size > limit {
                return Err(abort(writer, too_large()).await);
            }
            if let Err(e) = writer.wait_for_capacity(MAX_CONCURRENT_PARTS).await {
                return Err(abort(writer, internal(e)).await);
            }
            writer.put(chunk);
        }
        writer.finish().await.map_err(internal)?;
        Ok(Stored { key, mime, size })
    }

    /// Chunk berikutnya; error bila client diam lebih lama dari `UPLOAD_IDLE_TIMEOUT_SECS`.
    async fn next_chunk<S>(&self, body: &mut S) -> AppResult<Option<Result<Bytes, AppError>>>
    where
        S: Stream<Item = Result<Bytes, AppError>> + Unpin,
    {
        tokio::time::timeout(self.inner.idle, body.next())
            .await
            .map_err(|_| AppError::BadRequest("Upload terhenti: tidak ada data diterima".into()))
    }

    pub async fn delete(&self, key: &str) -> AppResult<()> {
        match self.inner.store.delete(&Path::from(key)).await {
            Ok(()) | Err(object_store::Error::NotFound { .. }) => Ok(()),
            Err(e) => Err(internal(e)),
        }
    }

    /// Stream isi objek + ukurannya (untuk unduhan driver local).
    pub async fn open(
        &self,
        key: &str,
    ) -> AppResult<(BoxStream<'static, Result<Bytes, AppError>>, u64)> {
        let res = self
            .inner
            .store
            .get(&Path::from(key))
            .await
            .map_err(not_found_or_internal)?;
        let size = res.meta.size;
        Ok((res.into_stream().map_err(internal).boxed(), size))
    }

    pub async fn read_all(&self, key: &str) -> AppResult<Vec<u8>> {
        let res = self
            .inner
            .store
            .get(&Path::from(key))
            .await
            .map_err(not_found_or_internal)?;
        Ok(res.bytes().await.map_err(internal)?.to_vec())
    }

    /// Daftar key dengan prefix tertentu (`""` = semua).
    pub async fn list_keys(&self, prefix: &str) -> AppResult<Vec<String>> {
        let prefix = (!prefix.is_empty()).then(|| Path::from(prefix));
        let mut keys: Vec<String> = self
            .inner
            .store
            .list(prefix.as_ref())
            .map_ok(|m| m.location.to_string())
            .try_collect()
            .await
            .map_err(internal)?;
        keys.sort();
        Ok(keys)
    }

    pub fn public_url(&self, key: &str) -> String {
        format!("{}/{key}", self.inner.public_base_url)
    }

    /// Presigned URL unduhan (S3) dengan `Content-Disposition: attachment`.
    /// `None` untuk driver tanpa presigning (local/memory): unduh lewat [`Storage::open`].
    pub async fn signed_get_url(
        &self,
        key: &str,
        download_name: &str,
    ) -> AppResult<Option<String>> {
        let Some(s3) = &self.inner.s3 else {
            return Ok(None);
        };
        #[cfg(not(feature = "s3"))]
        {
            let _ = (key, download_name);
            match *s3 {}
        }
        #[cfg(feature = "s3")]
        self.presign(s3, key, download_name).await.map(Some)
    }

    #[cfg(feature = "s3")]
    async fn presign(&self, s3: &S3Handle, key: &str, download_name: &str) -> AppResult<String> {
        use super::key::content_disposition;
        use object_store::signer::{Method, SignedUrlOptions, Signer};
        let mut opts = SignedUrlOptions::default();
        opts.extra_query.push((
            "response-content-disposition".into(),
            content_disposition(false, download_name),
        ));
        let url = s3
            .signed_url_opts(Method::GET, &Path::from(key), self.inner.ttl, &opts)
            .await
            .map_err(internal)?;
        Ok(url.to_string())
    }
}

async fn abort(writer: WriteMultipart, cause: AppError) -> AppError {
    if let Err(e) = writer.abort().await {
        tracing::warn!(error = %e, "gagal membatalkan upload multipart");
    }
    cause
}

fn internal(e: object_store::Error) -> AppError {
    AppError::Internal(format!("storage: {e}"))
}

fn not_found_or_internal(e: object_store::Error) -> AppError {
    match e {
        object_store::Error::NotFound { .. } => AppError::NotFound("File tidak ditemukan".into()),
        e => internal(e),
    }
}
