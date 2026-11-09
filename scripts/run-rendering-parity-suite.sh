#!/usr/bin/bash
set -e
#set -x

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

# Run the HAR rendering parity suite and generate a comparison report.

# We enforce the use of Rust `stable` toolchain for native builds.
CARGO="cargo"

# Work from the repository root (no matter where this script was invoked from).
SCRIPT_DIR=$( cd -- "$( dirname -- "${BASH_SOURCE[0]}" )" &> /dev/null && pwd )
REPO_ROOT=${SCRIPT_DIR}/..
cd $REPO_ROOT

OUTPUT_DIR=./build/parity-tests
mkdir -p $OUTPUT_DIR

# $FIGMA_ACCESS_TOKEN
if [[ -z "$FIGMA_ACCESS_TOKEN" ]]; then
    echo "Please define get a figma API key and define a FIGMA_ACCESS_TOKEN environment variable to run this toolset." 1>&2
    exit 1
fi

# Run the test suite
${CARGO} run \
    --bin har-rendering-parity \
    --features headless \
    -- \
    -o "${OUTPUT_DIR}"
