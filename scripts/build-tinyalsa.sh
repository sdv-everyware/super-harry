#!/bin/bash
set -euo pipefail

# Copyright (C) 2024 The Android Open Source Project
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
#
# Build tinyalsa in cargo build-script, ensuring consistent lib name between platforms.
# See build.rs for use (not recommended to run this file directly).

TARGET=$1
DESTDIR=$2

if [ -z "$TARGET" ]
then
      echo "Target required when building tinyalsa"
      exit 1
fi

echo "Building tinyalsa for target $TARGET"

SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" &> /dev/null && pwd)
ROOT=$(cd -- "${SCRIPT_DIR}/../../../.." &> /dev/null && pwd)

# Declares a map of what compiler to use for Android NDK cross compiled targets.
declare -A androidndkcrosscompile
androidndkcrosscompile["aarch64-linux-android"]="aarch64-linux-android21-clang"
androidndkcrosscompile["armv7-linux-androideabi"]="armv7a-linux-androideabi21-clang"
androidndkcrosscompile["i686-linux-android"]="i686-linux-android21-clang"
androidndkcrosscompile["x86_64-linux-android"]="x86_64-linux-android21-clang"

ANDROID_NDK_CROSS_COMPILER=${androidndkcrosscompile["$TARGET"]:-}

if [ -n "$ANDROID_NDK_CROSS_COMPILER" ]; then
      if [ -z "$ANDROID_NDK_HOME" ]
      then
            echo "Environment variable ANDROID_NDK_HOME has to be set up"
            exit 1
      fi
      echo "Creating symlink for ${TARGET}gcc and ${TARGET}ar"
      # Since tinyalsa makefiles assume CC=${CROSS_COMPILE}gcc we create symlinks for the relevant targets.
      export CROSS_COMPILE="$TARGET"

      ANDROID_NDK_BIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
      export PATH="$ANDROID_NDK_BIN:$PATH"
      ln -sfn  "$ANDROID_NDK_BIN/$ANDROID_NDK_CROSS_COMPILER" "$ANDROID_NDK_BIN/${TARGET}gcc"
      ln -sfn  "$ANDROID_NDK_BIN/llvm-ar" "$ANDROID_NDK_BIN/${TARGET}ar"
fi

mkdir -p $DESTDIR
cd "${ROOT}/external/tinyalsa_new"
CC_VAL="${CC:-}"
if [ -z "$CC_VAL" ]; then
  if [ -n "${CROSS_COMPILE:-}" ]; then
    CC_VAL="${CROSS_COMPILE}gcc"
  else
    CC_VAL="gcc"
  fi
fi

AR_VAL="${AR:-}"
if [ -z "$AR_VAL" ]; then
  if [ -n "${CROSS_COMPILE:-}" ]; then
    AR_VAL="${CROSS_COMPILE}ar"
  else
    AR_VAL="ar"
  fi
fi

LD_VAL="${LD:-}"
if [ -z "$LD_VAL" ]; then
  if [ -n "${CROSS_COMPILE:-}" ]; then
    LD_VAL="${CROSS_COMPILE}gcc"
  else
    LD_VAL="gcc"
  fi
fi

make CC="$CC_VAL" AR="$AR_VAL" LD="$LD_VAL" LDFLAGS="${LDFLAGS:-}" DESTDIR=$DESTDIR PREFIX="" install

# Rename libraries to tinyalsav2 to match soong build output (see Android.bp file).
mv  $DESTDIR/lib/libtinyalsa.a $DESTDIR/lib/libtinyalsav2.a
mv  $DESTDIR/lib/libtinyalsa.so.2.0.0 $DESTDIR/lib/libtinyalsav2.so.2.0.0
ln -sf $DESTDIR/lib/libtinyalsav2.so.2.0.0 $DESTDIR/lib/libtinyalsav2.so.2
ln -sf $DESTDIR/lib/libtinyalsav2.so.2 $DESTDIR/lib/libtinyalsav2.so

# Link the original "libtinyalsa.so" libraries to the v2 versions, for
# compatibility on Linux.
ln -sf $DESTDIR/lib/libtinyalsav2.so.2.0.0 $DESTDIR/lib/libtinyalsa.so.2
ln -sf $DESTDIR/lib/libtinyalsa.so.2 $DESTDIR/lib/libtinyalsa.so

make clean
