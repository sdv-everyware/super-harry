#!/bin/bash
set -e

# Copyright (C) 2026 The Android Open Source Project
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

# This script builds the ADAS visualization for the web (WASM).
# It requires wasm-bindgen-cli to be installed:
# cargo install wasm-bindgen-cli

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
DIST_DIR="$SCRIPT_DIR/dist"

echo "Building WASM..."
cargo build --target wasm32-unknown-unknown -p adas-viz-web --release

echo "Preparing dist directory..."
rm -rf "$DIST_DIR"
mkdir -p "$DIST_DIR"

# Note: we use wasm-bindgen to generate the JS glue.
# If you don't have it, install it with: cargo install wasm-bindgen-cli
if command -v wasm-bindgen >/dev/null 2>&1; then
    echo "Running wasm-bindgen..."
    wasm-bindgen "$ROOT_DIR/target/wasm32-unknown-unknown/release/adas_viz_web.wasm" --out-dir "$DIST_DIR" --target web
else
    echo "Warning: wasm-bindgen not found. Please install it to generate JS glue."
    echo "cargo install wasm-bindgen-cli"
    cp "$ROOT_DIR/target/wasm32-unknown-unknown/release/adas_viz_web.wasm" "$DIST_DIR/"
fi

echo "Copying static files..."
cp "$SCRIPT_DIR/static/index.html" "$DIST_DIR/"
cp "$SCRIPT_DIR/static/index.js" "$DIST_DIR/"

echo "Copying assets..."
# We use the pre-built assets from the tree
ASSETS_DIR="$ROOT_DIR/service/harry-prebuilt/data/assets/common/adas/run/road_scene"
cp "$ASSETS_DIR/field/ggx/specular.ktx2" "$DIST_DIR/"
cp "$ASSETS_DIR/field/lambertian/diffuse.ktx2" "$DIST_DIR/"
cp "$ASSETS_DIR/lut_ggx.bin" "$DIST_DIR/"
cp "$ASSETS_DIR/visualization.modelcollection" "$DIST_DIR/"
cp "$ASSETS_DIR/asset_metadata.json" "$DIST_DIR/"

# Patch index.js to use local assets (flattened)
sed -i "s|await WebDemo.new('canvas', '/resources/run/road_scene')|await WebDemo.new('canvas', '.', true)|" "$DIST_DIR/index.js"
sed -i "s|from '../pkg/demo_web.js'|from './adas_viz_web.js'|" "$DIST_DIR/index.js"

echo "✅ WASM build prepared in $DIST_DIR"
