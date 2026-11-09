#!/bin/bash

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

# FFmpeg Android Build Script
#
# This script clones the FFmpeg repository from GitHub, checks out a specific commit,
# and builds it for either 'aarch64' or 'x86_64' architecture using the Android NDK.
#
# Usage:
#   ./clone_and_build_ffmpeg.sh [aarch64|x86_64]
#
# Example:
#   ./clone_and_build_ffmpeg.sh aarch64
#
# The built binaries and libraries will be installed in:
#   - /tmp/ffmpeg_android/android/aarch64 (for aarch64)
#   - /tmp/ffmpeg_android/android/x86_64 (for x86_64)
#
# Requirements:
#   - Android NDK r25b (path: $HOME/Android/Sdk/ndk/25.2.9519653)
#   - build-essential (make, gcc, etc.)
#   - git

set -e

# Get the absolute path of the script directory and project root before we start moving around
SCRIPT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
PROJECT_ROOT=$(cd "$SCRIPT_DIR/.." && pwd)

# Validate input argument
ARCH=$1
if [[ "$ARCH" != "aarch64" && "$ARCH" != "x86_64" ]]; then
    echo "Error: Invalid or missing architecture."
    echo "Usage: $0 [aarch64|x86_64]"
    exit 1
fi

REPO_URL="https://github.com/FFmpeg/FFmpeg.git"
COMMIT_ID="fe18ed3f2a9221af0beaec7b04b7804849db1f2f"
BASE_DIR="/tmp/ffmpeg_android"
CLONE_DIR="$BASE_DIR/ffmpeg_source"

mkdir -p "$BASE_DIR"

# 1. Clone or update the repository
if [ -d "$CLONE_DIR" ]; then
    echo "Directory $CLONE_DIR already exists. Checking commit hash..."
    cd "$CLONE_DIR"
    CURRENT_HASH=$(git rev-parse HEAD 2>/dev/null || echo "none")
    if [ "$CURRENT_HASH" == "$COMMIT_ID" ]; then
        echo "Correct commit $COMMIT_ID is already checked out."
    else
        echo "Incorrect commit ($CURRENT_HASH). Fetching and checking out $COMMIT_ID..."
        git fetch origin
        git checkout $COMMIT_ID
        # Remove built binaries since source changed
        rm -rf "$BASE_DIR/android" 2>/dev/null || true
    fi
else
    echo "Cloning FFmpeg repository from $REPO_URL..."
    git clone $REPO_URL $CLONE_DIR
    cd $CLONE_DIR
    git checkout $COMMIT_ID
fi

# 2. Set up environment variables for Android NDK
# Adjust the NDK path if necessary
export NDK=$HOME/Android/Sdk/ndk/25.2.9519653

if [ ! -d "$NDK" ]; then
    echo "Error: Android NDK not found at $NDK"
    echo "Please install it using:"
    echo "  \$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager --install \"ndk;25.2.9519653\""
    exit 1
fi

export TOOLCHAIN=$NDK/toolchains/llvm/prebuilt/linux-x86_64
export SYSROOT=$TOOLCHAIN/sysroot

if [ "$ARCH" == "aarch64" ]; then
    export API=21
    export TARGET=aarch64-linux-android
    export ARCH_FLAGS="--arch=aarch64"
    export PREFIX="$BASE_DIR/android/aarch64"
    export EXTRA_FLAGS=""
    export HARRY_PREBUILT_ARCH="arm64"
elif [ "$ARCH" == "x86_64" ]; then
    export API=33
    export TARGET=x86_64-linux-android
    export ARCH_FLAGS="--arch=x86_64"
    export PREFIX="$BASE_DIR/android/x86_64"
    export EXTRA_FLAGS="--disable-x86asm"
    export HARRY_PREBUILT_ARCH="x86_64"
fi

# 3. Check for existing binary
if [ -f "$PREFIX/bin/ffmpeg" ]; then
    echo "FFmpeg binary already exists at $PREFIX/bin/ffmpeg. Skipping build."
else
    # Define toolchain paths
    export CC=$TOOLCHAIN/bin/$TARGET$API-clang
    export CXX=$TOOLCHAIN/bin/$TARGET$API-clang++
    export AR=$TOOLCHAIN/bin/llvm-ar
    export AS=$CC
    export NM=$TOOLCHAIN/bin/llvm-nm
    export RANLIB=$TOOLCHAIN/bin/llvm-ranlib
    export STRIP=$TOOLCHAIN/bin/llvm-strip

    # 4. Configure the build
    echo "Configuring FFmpeg for $ARCH..."
    make distclean || true
    ./configure --prefix=$PREFIX \
                --enable-cross-compile \
                --target-os=android \
                $ARCH_FLAGS \
                --sysroot=$SYSROOT \
                --enable-shared \
                --enable-static \
                --cc=$CC \
                --cxx=$CXX \
                --ar=$AR \
                --as=$AS \
                --nm=$NM \
                --ranlib=$RANLIB \
                --strip=$STRIP \
                --extra-cflags="-O3 -fPIC" \
                --extra-ldexeflags="-static" \
                $EXTRA_FLAGS

    # 5. Build and Install
    echo "Building with $(nproc) cores..."
    make -j$(nproc)

    echo "Installing to $PREFIX..."
    make install
fi

# 6. Copy ffmpeg binary to harry-prebuilt
TARGET_DIR="$PROJECT_ROOT/service/harry-prebuilt/$HARRY_PREBUILT_ARCH/bin"

echo "Copying ffmpeg binary to $TARGET_DIR/"
mkdir -p "$TARGET_DIR"
cp "$PREFIX/bin/ffmpeg" "$TARGET_DIR/"

echo "Build complete for $ARCH."
echo "Binaries are located in: $PREFIX/bin/"
echo "Libraries are located in: $PREFIX/lib/"
echo "FFmpeg binary copied successfully to $TARGET_DIR/"
