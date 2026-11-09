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

# This script zips up a number of android build artifacts into a package that
# can be downloaded and installed into an SDV instance running on osprey.
# The primary purpose is to make the number of SDV artifacts managable, but
# this also allows storing and sharing the artifacts easier.

# The location of the target tree is identified by the ANDROID_BUILD_TOP env variable, which must be provided.
# For example: `export ANDROID_BUILD_TOP=${HOME}/code/android/udc-swcar-dev` where `udc-swcar-dev` is an aae workspace.

# Always work from the repository root (no matter where this script was invoked from).
SCRIPT_DIR=$( cd -- "$( dirname -- "${BASH_SOURCE[0]}" )" &> /dev/null && pwd )
REPO_ROOT=${SCRIPT_DIR}/../../../
cd $REPO_ROOT

# Bail if ANDROID_BUILD_TOP is not defined
if [[ -z "${ANDROID_BUILD_TOP}" ]]; then
  echo "Environment variable ANDROID_BUILD_TOP is not set. Provide this variable, pointing to the destination Android repo tree we will update."
  exit -1
else
  echo "Updating android tree at ${ANDROID_BUILD_TOP}."
fi

# Bail if the expected artifacts are not present, and prompt the developer to do an android build.
ANDROID_ARTIFACTS_DIR="${ANDROID_BUILD_TOP}/out/target/product/sdv_har_arm64"
if [ ! -d "${ANDROID_ARTIFACTS_DIR}" ]; then
	echo "Can't find android build artifcts directory. Please properly patch, update, and build `m -j` the android repo and re-run this script."
  exit -1
fi

# make a destination to put the zip
mkdir -p build/sdv
BUILD_DIR=$(realpath ./build/sdv)

# give the zip a unique and understandable filename
DATE=$(date +"%Y.%m.%d-%I.%M.%p")
PACKAGE_ZIP=${BUILD_DIR}/sdv-media-arm64-${DATE}.zip

# Zip up the artifacts (non-recursively)
pushd ${ANDROID_ARTIFACTS_DIR}
zip ${PACKAGE_ZIP} *
