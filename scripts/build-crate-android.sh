#!/usr/bin/bash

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

# This script builds the GUI playground app.
# For more information see scripts/build-harry-android.sh.

script_dir=$(dirname "$0")

ARCH_TYPE=""
OS_TYPE=""
PACKAGE_NAME=""

while getopts "a:t:f:b:p:?" opt; do
  case $opt in
    a) ARCH_TYPE=$OPTARG;;
    t) OS_TYPE=$OPTARG;;
    p) PACKAGE_NAME=$OPTARG;;
    [?])
      echo "Unexpected option: $opt"
      echo "Supported CPU ABIs (-a ABI): x86_64, arm64"
      echo "Supported OS types (-t OS_TYPE): android, sdv"
      echo "Features to be enabled (-f EXTRA_FEATURES): e.g. use-emulated-camera"
      echo "example: $0 -a x86_64 -t android -f use-emulated-camera"
      exit
      ;;
    f) EXTRA_FEATURES=$OPTARG;;
  esac
done

${script_dir}/build-harry-android.sh -a "$ARCH_TYPE" -t "$OS_TYPE" -f "$EXTRA_FEATURES" -b "--package ${PACKAGE_NAME}"
