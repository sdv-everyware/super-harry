#!/usr/bin/env bash

# Copyright (C) 2026 The Android Open Source Project
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#      http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

# Exit on errors
set -e

# 1. Determine target device serial and wrap ADB command
DEVICE_SERIAL=""
if [ -n "$ANDROID_SERIAL" ]; then
  DEVICE_SERIAL="$ANDROID_SERIAL"
elif adb devices | grep -q "127.0.0.1:6520"; then
  DEVICE_SERIAL="127.0.0.1:6520"
fi

if [ -n "$DEVICE_SERIAL" ]; then
  echo "Targeting ADB device: $DEVICE_SERIAL"
  ADB_CMD="adb -s $DEVICE_SERIAL"
else
  echo "No default Cuttlefish Media VM (127.0.0.1:6520) detected. Using default adb."
  ADB_CMD="adb"
fi

function start_harry() {
  echo "Restoring main cluster renderer (harry)..."
  $ADB_CMD shell start harry
}

# 2. Validate environment
if [ -z "$ANDROID_PRODUCT_OUT" ]; then
  echo "Error: ANDROID_PRODUCT_OUT is not set."
  echo "Please initialize your environment first:"
  echo "  source build/envsetup.sh && lunch <target>"
  exit 1
fi

# 3. Determine architecture
ARCH=""
DEVICE_ABI=$($ADB_CMD shell getprop ro.product.cpu.abi | tr -d '\r')

case "$DEVICE_ABI" in
  "x86_64")
    ARCH="x86_64"
    ;;
  "arm64-v8a"|"aarch64")
    ARCH="arm64"
    ;;
  "")
    echo "Error: No device connected or ADB is not running."
    exit 1
    ;;
  *)
    echo "Warning: Unknown device ABI '$DEVICE_ABI'. Defaulting to x86_64."
    ARCH="x86_64"
    ;;
esac

echo "Detected device architecture: $ARCH"

# Allow manual overrides via command line
NO_BUILD=false

for arg in "$@"; do
  case "$arg" in
    --no-build)
      NO_BUILD=true
      ;;
    arm64|x86_64)
      ARCH="$arg"
      echo "Overriding architecture to: $ARCH"
      ;;
    -h|--help)
      echo "Usage: $0 [--no-build] [arm64|x86_64]"
      exit 0
      ;;
    *)
      echo "Error: Unknown argument '$arg'"
      echo "Usage: $0 [--no-build] [arm64|x86_64]"
      exit 1
      ;;
  esac
done

# 4. Build the playground app using Soong
if [ "$NO_BUILD" = false ]; then
  echo "Building har_gui_playground_app using Soong..."
  m har_gui_playground_app
else
  echo "Skipping Soong build (--no-build active)..."
fi

# 5. Locate built binary
BINARY_PATH="${ANDROID_PRODUCT_OUT}/system/bin/har_gui_playground_app"
if [ ! -f "$BINARY_PATH" ]; then
  echo "Error: Built binary not found at $BINARY_PATH"
  exit 1
fi

# 6. Prepare target device
echo "Rooting device..."
$ADB_CMD root
$ADB_CMD wait-for-device

# 7. Push binary and assets to /data/local/tmp/
echo "Pushing binary and assets to device..."
$ADB_CMD push "$BINARY_PATH" /data/local/tmp/

# Push Figma document, icons, and fonts
SCRIPT_DIR=$(dirname "$0")
UTILS_DIR="${SCRIPT_DIR}/../utils/gui-playground-app"

$ADB_CMD push "${UTILS_DIR}/data/gui-playground-app-doc" /data/local/tmp/
$ADB_CMD push "${UTILS_DIR}/data/icons" /data/local/tmp/
$ADB_CMD push "${UTILS_DIR}/data/inter_black.otf" /data/local/tmp/
$ADB_CMD push "${UTILS_DIR}/data/inter_bold.otf" /data/local/tmp/
$ADB_CMD push "${UTILS_DIR}/data/inter_regular.otf" /data/local/tmp/

# 8. Stop harry to free up the display
echo "Stopping main cluster renderer (harry) to release display..."
$ADB_CMD shell stop harry

# Catch Ctrl + C and restore harry
trap start_harry INT TERM EXIT

# 9. Launch the playground app
echo "Launching GUI Playground App. Press Ctrl+C to exit and restore harry."
$ADB_CMD shell LD_LIBRARY_PATH=/apex/com.google.sdv.display_safety.har/lib64/ \
  /data/local/tmp/har_gui_playground_app \
  --document-id gui-playground-app-doc \
  --data-path /data/local/tmp/
