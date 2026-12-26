#!/usr/bin/env bash
set -euo pipefail

# Portable release build script for W.I.S.T. OS (Rust + ESP-IDF).
# Eliminates any hardcoded absolute partition-table path from git-tracked files.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RUST_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$RUST_DIR"

if [ -f "$HOME/export-esp.sh" ]; then
  # shellcheck disable=SC1090
  . "$HOME/export-esp.sh"
fi

mkdir -p target
PART_CFG="$RUST_DIR/target/sdkconfig.partitions.defaults"
cat > "$PART_CFG" <<EOF
CONFIG_PARTITION_TABLE_CUSTOM=y
CONFIG_PARTITION_TABLE_CUSTOM_FILENAME="$RUST_DIR/partitions.csv"
CONFIG_PARTITION_TABLE_OFFSET=0x8000
EOF

export ESP_IDF_SDKCONFIG_DEFAULTS="$RUST_DIR/sdkconfig.defaults;$PART_CFG"
exec cargo build --locked --release "$@"
