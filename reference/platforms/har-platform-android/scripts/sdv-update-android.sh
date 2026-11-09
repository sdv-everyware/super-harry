#!/usr/bin/bash

set -e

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

# This script will copy a number of artifacts to known locations in an Android `Repo` tree.
# This is meant to update an SDVM target with arm64 artifacts.
# The location of the target tree is identified by the ANDROID_BUILD_TOP env variable,
# which must be provided.
# For example: `export ANDROID_BUILD_TOP=${HOME}/code/android/udc-swcar-dev`
# where `udc-swcar-dev` is an aae workspace.

# Always work from the repository root (no matter where this script was invoked from).
SCRIPT_DIR=$( cd -- "$( dirname -- "${BASH_SOURCE[0]}" )" &> /dev/null && pwd )
REPO_ROOT=${SCRIPT_DIR}/../../../
cd $REPO_ROOT

# Bail if ANDROID_BUILD_TOP is not defined
if [[ -z "${ANDROID_BUILD_TOP}" ]]; then
  echo "Environment variable ANDROID_BUILD_TOP is not set. Provide this variable, pointing to \
the destination Android repo tree we will update."
  exit -1
else
  echo "Updating android tree at ${ANDROID_BUILD_TOP}."
fi

# Bail if we haven't separately built the sdv Android harry binary.
# I'm not hooking it into this script.
HARRY_APP_BIN="./target/aarch64-linux-android/release/harry-app"
if [ ! -f "${HARRY_APP_BIN}" ]; then
	echo "Can't find SDV harry-app binary. Please build via:"
	echo "./scripts/build-harry-android.sh -t sdv -a arm64"
  exit -1
fi

# Copy artifacts and binaries over to the (already patched)
HARRY_PREBUILT_DEST=${ANDROID_BUILD_TOP}/packages/services/display_safety/service/harry-prebuilt/
HARRY_APP_DATA_SRC="assets/"

# Copy our artifacts into the local Android tree
cp ${HARRY_APP_BIN} ${HARRY_PREBUILT_DEST}/arm64/harry
cp ${HARRY_APP_DATA_SRC}/common/config/harry-config.json \
  ${HARRY_PREBUILT_DEST}/data/assets/common/config/
cp ${HARRY_APP_DATA_SRC}/common/figma/CuF1b1eAIukB6YszX6B5OZ \
  ${HARRY_PREBUILT_DEST}/data/assets/common/figma/
