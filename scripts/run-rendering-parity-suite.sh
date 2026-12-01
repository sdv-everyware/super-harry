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
#
# Execution modes:
# 1. Offline Mode (Default): Runs hermetically using cached assets in 'test_data/'.
#    No FIGMA_ACCESS_TOKEN is required.
#    Example: ./scripts/run-rendering-parity-suite.sh
#
# 2. Online Mode: Downloads latest Figma layout docs and reference screenshots.
#    Requires a valid FIGMA_ACCESS_TOKEN environment variable.
#    Example: ./scripts/run-rendering-parity-suite.sh --online

# We enforce the use of Rust `stable` toolchain for native builds.
CARGO="cargo"

# Work from the repository root (no matter where this script was invoked from).
SCRIPT_DIR=$( cd -- "$( dirname -- "${BASH_SOURCE[0]}" )" &> /dev/null && pwd )
REPO_ROOT=${SCRIPT_DIR}/..
cd $REPO_ROOT

OUTPUT_DIR=./build/parity-tests
mkdir -p $OUTPUT_DIR

# Only require FIGMA_ACCESS_TOKEN if --online is specified in arguments
if [[ " $* " =~ " --online " ]]; then
    if [[ -z "$FIGMA_ACCESS_TOKEN" ]]; then
        echo "Error: FIGMA_ACCESS_TOKEN must be defined to run in --online mode." 1>&2
        exit 1
    fi
fi

# Run the test suite
${CARGO} run \
    --bin har-rendering-parity \
    --features headless \
    -- \
    -o "${OUTPUT_DIR}" \
    "$@"
