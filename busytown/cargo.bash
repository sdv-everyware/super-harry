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

set -ex
set -o pipefail

# Parse arguments in KEY=VALUE format
TARGET_PRODUCT=""
TARGET_BUILD_VARIANT=""
DIST_DIR_ENV="${DIST_DIR:-}"
DIST_DIR=""
TARGET_RELEASE=""
RUST_TOOLCHAIN_ARCH=""
RUST_TOOLCHAIN_VERSION=""
for arg in "$@"; do
  case $arg in
    TARGET_RELEASE=*)
      TARGET_RELEASE="${arg#*=}"
      ;;
    TARGET_PRODUCT=*)
      TARGET_PRODUCT="${arg#*=}"
      ;;
    TARGET_BUILD_VARIANT=*)
      TARGET_BUILD_VARIANT="${arg#*=}"
      ;;
    DIST_DIR=*)
      DIST_DIR="${arg#*=}"
      ;;
    RUST_TOOLCHAIN_ARCH=*)
      RUST_TOOLCHAIN_ARCH="${arg#*=}"
      ;;
    RUST_TOOLCHAIN_VERSION=*)
      RUST_TOOLCHAIN_VERSION="${arg#*=}"
      ;;
    *)
      echo "Unknown argument: $arg"
      exit 1
      ;;
  esac
done

# Fall back to environment variable if DIST_DIR is empty or set to GCL literal placeholder %dist%
if [ -z "$DIST_DIR" ] || [ "$DIST_DIR" = "%dist%" ]; then
  DIST_DIR="$DIST_DIR_ENV"
fi

# Set defaults if not provided
if [ -z "$TARGET_PRODUCT" ]; then
  TARGET_PRODUCT="display_safety_cargo_bin_linux_x86_64"
fi

if [ -z "$TARGET_BUILD_VARIANT" ]; then
  TARGET_BUILD_VARIANT="userdebug"
fi

if [ -z "$RUST_TOOLCHAIN_ARCH" ]; then
  RUST_TOOLCHAIN_ARCH="linux-x86"
fi

if [ -z "$RUST_TOOLCHAIN_VERSION" ]; then
  RUST_TOOLCHAIN_VERSION="1.95.0"
fi

SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" &> /dev/null && pwd)
if [ -f "${SCRIPT_DIR}/../../../../build/envsetup.sh" ]; then
  source "${SCRIPT_DIR}/../../../../build/envsetup.sh"
fi
ROOT_DIR=$(cd -- "${SCRIPT_DIR}/../../../.." &> /dev/null && pwd)
export ANDROID_BUILD_TOP="${ROOT_DIR}"
export SOONG_OUT_DIR="${OUT_DIR:-${ROOT_DIR}/out}"
OUT_DIR_PATH="${SOONG_OUT_DIR}"
cd "${ROOT_DIR}"

export CLANG_DIR="${ROOT_DIR}/prebuilts/clang/host/linux-x86/clang-r584948b"

# Create a dynamic symlink directory to consolidate prebuilt EGL/GLES software rendering drivers
# and resolve deep runtime dependencies (such as libLLVM.so, libxcb-aemu.so, and libgbm.so.1)
# without relying on any system-wide graphics libraries inside headless CI containers.
mkdir -p "${OUT_DIR_PATH}/gles_libs"
ln -sf "${ROOT_DIR}/prebuilts/android-emulator/linux-x86_64/lib64/gles_llvmpipe"/* "${OUT_DIR_PATH}/gles_libs/"
ln -sf "${ROOT_DIR}/prebuilts/android-emulator/linux-x86_64/lib64/vulkan"/* "${OUT_DIR_PATH}/gles_libs/"
ln -sf libgbm.so "${OUT_DIR_PATH}/gles_libs/libgbm.so.1"

export PATH="${ROOT_DIR}/packages/services/display_safety/busytown/bin:${ROOT_DIR}/prebuilts/build-tools/linux-x86/bin:${CLANG_DIR}/bin:${ROOT_DIR}/prebuilts/rust-toolchain/${RUST_TOOLCHAIN_ARCH}/${RUST_TOOLCHAIN_VERSION}/bin:$PATH"
export LD_LIBRARY_PATH="${OUT_DIR_PATH}/gles_libs${LD_LIBRARY_PATH:+:${LD_LIBRARY_PATH}}"
echo "LD_LIBRARY_PATH is: ${LD_LIBRARY_PATH}"

# Force software rendering and use the prebuilt software rasterizer from the emulator prebuilts.
# This prevents permission errors/crashes when querying hardware device nodes in sandboxed CI environments.
export LIBGL_ALWAYS_SOFTWARE=1
export LIBGL_DRIVERS_PATH="${OUT_DIR_PATH}/gles_libs/dri"
export GBM_DRIVERS_PATH="${OUT_DIR_PATH}/gles_libs/dri"

export GCC_TOOLCHAIN="${ROOT_DIR}/prebuilts/gcc/linux-x86/host/x86_64-linux-glibc2.17-4.8"
export SYSROOT="${GCC_TOOLCHAIN}/sysroot"

export WAYLAND_CLIENT_NO_PKG_CONFIG=1

# SOONG_OUT_DIR and OUT_DIR_PATH defined earlier
export CARGO_TARGET_DIR="${OUT_DIR_PATH}/cargo_target/packages/services/display_safety"

# Create isolated directory for v4l2r to find videodev2.h without hijacking standard headers
# We copy videodev2.h from bionic (Android) to get modern definitions that v4l2r expects
mkdir -p "${OUT_DIR_PATH}/v4l2r_include"
cp "${ROOT_DIR}/bionic/libc/kernel/uapi/linux/videodev2.h" "${OUT_DIR_PATH}/v4l2r_include/"

if [ ! -f "${OUT_DIR_PATH}/soong/host/linux-x86/bin/aprotoc" ] && [ ! -f "${OUT_DIR_PATH}/host/linux-x86/bin/aprotoc" ]; then
  echo "aprotoc not found. Compiling aprotoc using Soong..."
  TARGET_PRODUCT=aosp_x86 TARGET_RELEASE="${TARGET_RELEASE:-trunk_staging}" TARGET_BUILD_VARIANT="${TARGET_BUILD_VARIANT:-eng}" "${ROOT_DIR}/build/soong/soong_ui.bash" --make-mode aprotoc
fi

export RUSTFLAGS="-L ${ROOT_DIR}/prebuilts/rust-toolchain/${RUST_TOOLCHAIN_ARCH}/${RUST_TOOLCHAIN_VERSION}/lib/rustlib/x86_64-unknown-linux-gnu/lib -C link-arg=--sysroot=${SYSROOT} -C link-arg=-B${GCC_TOOLCHAIN}/lib/gcc/x86_64-linux/4.8.3/ -C link-arg=-B${GCC_TOOLCHAIN}/x86_64-linux/lib64/ -C link-arg=-B${SYSROOT}/usr/lib/ -C link-arg=-L${GCC_TOOLCHAIN}/lib/gcc/x86_64-linux/4.8.3/ -C link-arg=-L${GCC_TOOLCHAIN}/x86_64-linux/lib64/ -C link-arg=-L${SYSROOT}/usr/lib/ -C link-arg=-L${SYSROOT}/lib/ -C link-arg=-L${ROOT_DIR}/device/google/cuttlefish_vmm/x86_64-linux-gnu/bin/"
export CC="${CLANG_DIR}/bin/clang --sysroot=${SYSROOT}"
export CXX="${CLANG_DIR}/bin/clang++ --sysroot=${SYSROOT}"
export LDFLAGS="-L${GCC_TOOLCHAIN}/lib/gcc/x86_64-linux/4.8.3/ -L${GCC_TOOLCHAIN}/x86_64-linux/lib64/ -L${SYSROOT}/usr/lib/ -L${SYSROOT}/lib/ -B${GCC_TOOLCHAIN}/lib/gcc/x86_64-linux/4.8.3/ -B${GCC_TOOLCHAIN}/x86_64-linux/lib64/ -B${SYSROOT}/usr/lib/"
export AR="${CLANG_DIR}/bin/llvm-ar"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="${CLANG_DIR}/bin/clang"

export V4L2R_VIDEODEV2_H_PATH="${OUT_DIR_PATH}/v4l2r_include"
export CFLAGS=""
export CXXFLAGS=""
export BINDGEN_EXTRA_CLANG_ARGS="-isystem ${ROOT_DIR}/bionic/libc/kernel/uapi -isystem ${ROOT_DIR}/bionic/libc/kernel/android/uapi --sysroot=${SYSROOT}"

# Determine build mode based on TARGET_BUILD_VARIANT
BUILD_MODE=""
if [ "$TARGET_BUILD_VARIANT" = "user" ]; then
  BUILD_MODE="--release"
fi

case "$TARGET_PRODUCT" in
  display_safety_cargo_test_linux_x86_64)
    echo "Running Cargo tests..."
    if [ -n "$DIST_DIR" ]; then
      mkdir -p "$DIST_DIR/test_results"
      TEST1_EXIT_CODE=0
      TEST2_EXIT_CODE=0

      # 1. Run standard workspace tests. The parity tests are ignored here because
      # we do not enable the 'headless' feature flag for the workspace.
      cargo test --manifest-path=packages/services/display_safety/Cargo.toml --workspace --all-targets $BUILD_MODE -- -Z unstable-options --format json \
        | python3 packages/services/display_safety/scripts/cargo_to_junit.py > "$DIST_DIR/test_results/test.xml" || TEST1_EXIT_CODE=$?

      # 2. Run HAR rendering parity tests in isolation. These tests run hermetically
      # using local cached files, but require EGL headless graphics context features.
      echo "Running HAR rendering parity tests..."
      cargo test --manifest-path=packages/services/display_safety/Cargo.toml -p har-rendering-parity --all-targets --features headless $BUILD_MODE -- -Z unstable-options --format json \
        | python3 packages/services/display_safety/scripts/cargo_to_junit.py > "$DIST_DIR/test_results/parity_tests.xml" || TEST2_EXIT_CODE=$?

      # 3. Generate the visual HTML report as a debug artifact. This compiles
      # the HTML report to Sponge/Kokoro's distribution directory so that developers
      # can visually check any regressions if the test suite failed.
      mkdir -p "$DIST_DIR/rendering_parity_report"
      echo "Building and running HAR rendering parity report..."
      cargo run --manifest-path=packages/services/display_safety/Cargo.toml --bin har-rendering-parity --features headless $BUILD_MODE -- --output "$DIST_DIR/rendering_parity_report"

      # 4. Check for failures
      if [ $TEST1_EXIT_CODE -ne 0 ]; then
        echo "Standard Cargo tests failed with exit code $TEST1_EXIT_CODE"
        exit $TEST1_EXIT_CODE
      fi
      if [ $TEST2_EXIT_CODE -ne 0 ]; then
        echo "Rendering parity tests failed with exit code $TEST2_EXIT_CODE"
        exit $TEST2_EXIT_CODE
      fi
    else
      # Local test runs: run standard followed by parity tests
      cargo test --manifest-path=packages/services/display_safety/Cargo.toml --workspace --all-targets $BUILD_MODE
      cargo test --manifest-path=packages/services/display_safety/Cargo.toml -p har-rendering-parity --all-targets --features headless $BUILD_MODE
    fi
    ;;
  display_safety_cargo_bin_linux_x86_64)
    echo "Building Cargo binary (harry-app)..."
    cargo build --manifest-path=packages/services/display_safety/Cargo.toml --bin harry-app $BUILD_MODE

    if [ -n "$DIST_DIR" ]; then
      mkdir -p "$DIST_DIR/bin"
      SUB_DIR="debug"
      if [ "$BUILD_MODE" = "--release" ]; then
        SUB_DIR="release"
      fi
      echo "Copying binary to $DIST_DIR/bin..."
      cp "${CARGO_TARGET_DIR}/${SUB_DIR}/harry-app" "$DIST_DIR/bin/"
    fi
    ;;
  *)
    echo "Error: Unknown TARGET_PRODUCT: $TARGET_PRODUCT"
    exit 1
    ;;
esac
