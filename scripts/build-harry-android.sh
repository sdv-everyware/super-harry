#!/usr/bin/bash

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

# This script takes one optional command line argument describing the target architecture to build for.
# for example to build for x86_64 running on Android:
# `./build-harry-android.sh -t android -a x86_64`
# And to build for `arm64` that runs on SDV Media:
# `./build-harry-android.sh -t sdv -a arm64`
# If no arguments are provided, all targets are built.

# NOTE: we use `-e` above to exit this script on any error (unless we explicitly swallow the error).
set -e
set -x

# We enforce the use of Rust `stable` toolchain for native builds.
CARGO="cargo"

ARCH_TYPE=""
OS_TYPE=""
BINARY_TARGET="--bin harry-app"

while getopts "a:t:f:b:?" opt; do
  case $opt in
    a) ARCH_TYPE=$OPTARG;;
    t) OS_TYPE=$OPTARG;;
    [?])
      echo "Unexpected option: $opt"
      echo "Supported CPU ABIs (-a ABI): x86_64, arm64"
      echo "Supported OS types (-t OS_TYPE): android, sdv"
      echo "Features to be enabled (-f EXTRA_FEATURES): e.g. use-emulated-camera"
      echo "example: $0 -a x86_64 -t android -f use-emulated-camera"
      exit
      ;;
    b) BINARY_TARGET=$OPTARG;;
    f) EXTRA_FEATURES=$OPTARG;;
  esac
done

# Process CPU architecture
if [ -z "$ARCH_TYPE" ]
then
  echo "Architecture isn't set. Building all architectures. (supported architectures: x86_64, arm64"
  $0 -a x86_64
  $0 -a arm64
  exit 0
else
  if ! [[ "$ARCH_TYPE" =~ ^(x86_64|arm64)$ ]]; then
    echo "Unexpected architecture $ARCH_TYPE"
    exit 1
  fi
  echo "Building architecture=$ARCH_TYPE"
fi

# Process CPU architecture
if [ -z "$OS_TYPE" ]
then
  echo "OS_TYPE isn't set. Building all supported OS types. (supported OS types: android, sdv"
  $0 -a "$ARCH_TYPE" -t android
  $0 -a "$ARCH_TYPE" -t sdv
  exit 0
else
  if ! [[ "$OS_TYPE" =~ ^(android|sdv)$ ]]; then
    echo "Unexpected OS type $ARCH_TYPE"
    exit 1
  fi
  echo "Building OS_TYPE=$OS_TYPE"
fi

# Work from the repository root (no matter where this script was invoked from).
SCRIPT_DIR=$( cd -- "$( dirname -- "${BASH_SOURCE[0]}" )" &> /dev/null && pwd )
REPO_ROOT=${SCRIPT_DIR}/..
cd $REPO_ROOT

# Make sure the $ANDROID_NDK_HOME is defined.
if [[ -z "$ANDROID_NDK_HOME" ]]; then
    echo "Please define an ANDROID_NDK_HOME env variable to run this script. Typically this will be like '~/Android/Sdk/ndk/25.2.9519653/'" 1>&2
    exit 1
fi

# add unstable option to build std lib from source
BUILD_OPTIONS="--no-default-features"

# Select the correct build feature for the OS type.
FEATURES=$(
  case "$OS_TYPE" in
    ("android") echo "harry-android" ;;
    ("sdv") echo "harry-sdv,driverui-grpc" ;;
    (*) exit 2 ;;
  esac)

# Left over from the impeller-cmake days. Some of our submodules seemed to
# need this.
export CC="${CC:-clang-16}"
export CXX="${CXX:-clang++-16}"

echo "************** Android Build Start ******************** "

# Provide CMake and other build tooling in our path for the android build
export NDK=${ANDROID_NDK_HOME}
export NDK_TOOLCHAIN_ROOT=${NDK}/toolchains/llvm/prebuilt/linux-x86_64
export PATH=${NDK_TOOLCHAIN_ROOT}/bin/:${PATH}

export ANDROID_NDK=${NDK}

# Provide an additional flag for `ring` so it doesn't use ASM.
# TODO: it might be possible to configure things so this isn't needed.
export CCFLAGS="${CCFLAGS} -DOPENSSL_NO_ASM"
export AR=llvm-ar

if [ "$ARCH_TYPE" = "x86_64" ]
then
  export CARGO_BUILD_TARGET=x86_64-linux-android
  export CC=x86_64-linux-android33-clang
  export CXX=x86_64-linux-android33-clang
  export ANDROID_ABI=x86_64
  export CXXSTDLIB_x86_64_linux_android=c++_static
elif [ "$ARCH_TYPE" = "arm64" ]
then
  export CARGO_BUILD_TARGET=aarch64-linux-android
  export CC=aarch64-linux-android33-clang
  export CXX=aarch64-linux-android33-clang
  export ANDROID_ABI=arm64-v8a
  export CXXSTDLIB_aarch64_linux_android=c++_static
fi

# Below is necessary to avoid v4l2r crate build errors due to missing size_t and
# sigset64_t definitions.
export V4L2R_VIDEODEV2_H_PATH="${REPO_ROOT}/../../../bionic/libc/kernel/uapi"

echo "Rust target: ${RUST_TARGET}"

# Support debug/release build
# Default to `debug`
# To specify a build, invoke this script as:
# `BUILD=release ./build-harry-qnx.sh`
# NOTE: Cargo is pretty bad in this area, and doesn't
# support explicitly setting `debug`. Instead:
# * no build target flag means "debug"
# * specify `--release` is release.
# This is overly complex.
BUILD=${BUILD:=release}
BUILD_FLAG=""
if [ "$BUILD" = "release" ]; then
    echo "release build specified."
    BUILD_FLAG="--release"
else
    echo "Defaulting to debug build."
fi

${CARGO} build \
    ${BINARY_TARGET} \
    --features="${FEATURES} ${EXTRA_FEATURES}" \
    ${BUILD_FLAG} \
    ${BUILD_OPTIONS} \
    --target=${CARGO_BUILD_TARGET}
