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
elif adb devices | grep "127.0.0.1:6520" | grep -q -w "device"; then
  DEVICE_SERIAL="127.0.0.1:6520"
fi

if [ -n "$DEVICE_SERIAL" ]; then
  echo "Targeting ADB device: $DEVICE_SERIAL"
  ADB_CMD="adb -s $DEVICE_SERIAL"
else
  echo "No default Cuttlefish Media VM (127.0.0.1:6520) detected. Using default adb."
  ADB_CMD="adb"
fi

# 2. Validate environment
if [ -z "$ANDROID_BUILD_TOP" ] || [ -z "$ANDROID_PRODUCT_OUT" ]; then
  echo "Error: Android build environment not initialized."
  echo "Please initialize your environment first:"
  echo "  source build/envsetup.sh && lunch <target>"
  exit 1
fi

# 3. Build the verifier app using Soong
echo "Building har_tflite_verify using Soong..."
"${ANDROID_BUILD_TOP}/build/soong/soong_ui.bash" --make-mode har_tflite_verify

# 4. Locate built binary
BINARY_PATH="${ANDROID_PRODUCT_OUT}/system/bin/har_tflite_verify"
if [ ! -f "$BINARY_PATH" ]; then
  echo "Error: Built binary not found at $BINARY_PATH"
  exit 1
fi

# 5. Prepare target device
echo "Rooting device..."
$ADB_CMD root
$ADB_CMD wait-for-device

# 6. Push binary and model assets to /data/local/tmp/
echo "Pushing binary to device..."
$ADB_CMD push "$BINARY_PATH" /data/local/tmp/
$ADB_CMD shell chmod +x /data/local/tmp/har_tflite_verify

echo "Pushing local model assets to device..."
LOCAL_ASSETS_DIR="${ANDROID_BUILD_TOP}/packages/services/display_safety/service/harry-prebuilt/data/assets/common/artifacts/display-2"
$ADB_CMD shell mkdir -p /data/local/tmp/display-2
$ADB_CMD push "$LOCAL_ASSETS_DIR/." /data/local/tmp/display-2/

# 7. Run the verifier on target
echo "Running har_tflite_verify on target..."
# Note: --telltale takes a relative name/ID which is resolved relative to --models-dir
$ADB_CMD shell /data/local/tmp/har_tflite_verify \
  --telltale telltale/no-seatbelt \
  --models-dir /data/local/tmp/display-2 \
  --data-json /data/local/tmp/display-2/data.json \
  --output /data/local/tmp/seatbelt_capture.png

