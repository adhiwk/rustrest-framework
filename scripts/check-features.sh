#!/usr/bin/env sh
# Cek setiap kombinasi feature rustrest agar tidak ada yang hanya lolos dengan default.
# Jalankan setelah menambah/mengubah feature (lihat bagian "Feature" di crates/rustrest/README.md).
# Tidak butuh database: memakai cache query .sqlx/.
set -eu
cd "$(dirname "$0")/.."
export SQLX_OFFLINE=true
# Warning sering hanya muncul di kombinasi non-default (import/field khusus feature).
export RUSTFLAGS="${RUSTFLAGS:--D warnings}"
check() {
    echo "==> rustrest $*"
    cargo check -q -p rustrest --all-targets "$@"
}
check                                   # default
check --no-default-features             # minimal
check --no-default-features --features s3
# Tambahkan baris untuk setiap feature baru, sendiri-sendiri di atas --no-default-features.
echo "semua kombinasi feature lolos"
