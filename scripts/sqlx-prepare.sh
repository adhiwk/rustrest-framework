#!/usr/bin/env sh
# Perbarui cache query sqlx (.sqlx/) setelah mengubah query atau migration.
# Butuh database development yang migration-nya sudah terbaru.
# Setara `cargo sqlx prepare` tanpa perlu memasang sqlx-cli.
set -eu
cd "$(dirname "$0")/.."
: "${DATABASE_URL:=$(sed -n 's/^DATABASE_URL=//p' .env.development)}"
export DATABASE_URL
rm -rf .sqlx && mkdir .sqlx
cargo clean -p backend-rust -p rustrest
SQLX_OFFLINE_DIR="$PWD/.sqlx" cargo check --all-targets
echo "cache diperbarui: $(ls .sqlx | wc -l) query"
