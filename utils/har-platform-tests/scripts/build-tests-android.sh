#!/usr/bin/bash

# Copyright (C) 2025 The Android Open Source Project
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

# NOTE: we use `-e` above to exit this script on any error (unless we explicitly swallow the error).
set -e
set -x

# We enforce the use of Rust `stable` toolchain for native builds.
CARGO="cargo"
ARCH_TYPE=""

while getopts "a:?" opt; do
  case $opt in
    a) ARCH_TYPE=$OPTARG;;
    [?])
      echo "Unexpected option: $opt"
      echo "Supported CPU ABIs (-a ABI): x86_64, arm64"
      exit
      ;;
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

# Work from the repository root (no matter where this script was invoked from).
SCRIPT_DIR=$( cd -- "$( dirname -- "${BASH_SOURCE[0]}" )" &> /dev/null && pwd )
REPO_ROOT=${SCRIPT_DIR}/..
cd $REPO_ROOT

# Make sure the $ANDROID_NDK_HOME is defined.
if [[ -z "$ANDROID_NDK_HOME" ]]; then
    echo "Please define an ANDROID_NDK_HOME env variable to run this script. Typically this will be like '~/Android/Sdk/ndk/<Version number>/'" 1>&2
    exit 1
fi

# Add unstable option to build std lib from source if necessary. Please note that "-Z" build
# option is supported only by the nightly version so requires configuring cargo to use it e.g.:
# > cargo +nightly-2025-01-30 [more arguments].
BUILD_OPTIONS="--no-default-features"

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
export V4L2R_VIDEODEV2_H_PATH=""

# Specify features required to build test binaries.
FEATURES="android,har-platform-api/platform-test-support,har-platform-android/platform-test-support,har-platform-android/tracing-android,har-platform-android/android-shared-looper"

echo "Rust target: ${RUST_TARGET}"

${CARGO} test --no-run \
    -p har-platform-tests \
    --features "${FEATURES}" \
    ${BUILD_FLAG} \
    ${BUILD_OPTIONS} \
    --target=${CARGO_BUILD_TARGET}
