#!/bin/bash
set -e

echo "znet installer for Linux"
echo "========================"

SCRIPT_DIR="$(cd "$(dirname "$0")/.." && pwd)"

if ! command -v rustc &> /dev/null; then
    echo "Installing Rust..."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    source "$HOME/.cargo/env"
fi

if ! command -v wasm-pack &> /dev/null; then
    echo "Installing wasm-pack..."
    curl https://rustwasm.github.io/wasm-pack/installer/init.sh -sSf | sh
fi

cd "$SCRIPT_DIR"

echo "Building WASM frontend..."
wasm-pack build --target web --out-dir dist frontend/
cp frontend/style.css frontend/dist/style.css

echo "Building backend..."
cargo build --release

echo "Installing..."
sudo cp target/release/znet /usr/local/bin/
sudo setcap cap_net_raw+ep /usr/local/bin/znet

echo ""
echo "Done.  znet scan  or  znet serve"
