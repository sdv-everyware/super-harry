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
set -e

# Run platform tests for linux.
# NOTE: We currently only support this in HEADLESS configuration.

# regardless of the PWD, we always run this from the repo root.
SCRIPT_DIR=$( cd -- "$( dirname -- "${BASH_SOURCE[0]}" )" &> /dev/null && pwd )
REPO_ROOT=${SCRIPT_DIR}/../../..
cd $REPO_ROOT

CARGO="cargo"
# DEBUG: Enable this to run tests sequentially and with debug output.
#TEST_OPTIONS="-- --test-threads=1 --nocapture"

# DEBUG: Uncomment this if you want to run specific tests
#RUN_SPECIFIC_TESTS="--test looper_tests"

${CARGO} test \
    ${RUN_SPECIFIC_TESTS} \
    --features "headless,har-platform-api/platform-test-support,har-platform-linux/platform-test-support" \
    ${TEST_OPTIONS}
