#!/bin/sh
# Use the same Tear revision for the host and the project-local runner.
set -eu
cd "$(dirname "$0")/.."
rev=$(sed -n 's/^tear-host = .*rev = "\([0-9a-f]*\)".*/\1/p' Cargo.toml)
[ "${#rev}" -eq 40 ] || { echo "Missing tear-host revision in Cargo.toml" >&2; exit 3; }
root=target/tear-tools
if ! grep -Fq "$rev" "$root/.crates.toml" 2>/dev/null || [ ! -x "$root/bin/tear" ]; then
    cargo install --locked --git https://github.com/anomalyco/tear --rev "$rev" --root "$root" tear-cli
fi
# Build before Tear starts its host timeout. libtest writes to stdout, Tear uses its own channel.
cargo test --locked --bin write-open --no-run
exec "$root/bin/tear" test --host 'cargo test --locked --quiet --bin write-open -- --ignored --exact app::tear::serve' "$@"
