#!/bin/bash

# Copyright (C) 2023 The Android Open Source Project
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

function start_harry() {
  adb shell start harry
}

echo "Device fingerprint"
# In case of multiple devices, this will fail and exit the script.
adb shell getprop ro.build.fingerprint

ARCH=${1}
case "$ARCH" in
    "arm64")
    CARGO_ARCH="aarch64"
    ;;
    "x86_64")
    CARGO_ARCH="x86_64"
    ;;
    *)
    echo "Invalid arch: '$ARCH'"
    echo "Usage $(0) arm64|x86_64"
    exit 1
    ;;
esac
echo "Building arch: $ARCH"
./scripts/build-playground-android.sh -a $ARCH -t sdv
# Root the device
adb root
adb wait-for-device
# Find and deploy libimpeller.so
find $(realpath target/${CARGO_ARCH}-linux-android/release/) -name 'libimpeller.so' -exec adb push {} /data/local/tmp/ ';'
# Push the app binary
adb push $(realpath target/${CARGO_ARCH}-linux-android/release/gui-playground) /data/local/tmp/
# Push resources
adb push ./utils/gui-playground-app/data/gui-playground-app-doc /data/local/tmp/
adb push ./utils/gui-playground-app/data/icons/* /data/local/tmp/
# Stop harry to free up the display
adb shell stop harry
# Catch Ctrl + C and restart harry
trap start_harry INT
# launch the app. Close it with Ctrl+C
adb shell LD_LIBRARY_PATH=/data/local/tmp/ /data/local/tmp/gui-playground -d /data/local/tmp/
