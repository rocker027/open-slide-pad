#!/bin/zsh
# 單一驗證入口，CI 與本機共用。加 --smoke 另跑原生 smoke（需要視窗伺服器與網路）。
set -euo pipefail
cd "${0:A:h:h}"
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
node scripts/test-shortcut-ui.cjs
if [[ "${1:-}" == "--smoke" ]]; then
  cargo build --locked -p sliderust
  python3 scripts/test-native.py "${CARGO_TARGET_DIR:-target}/debug/sliderust"
fi
print "驗證通過"
