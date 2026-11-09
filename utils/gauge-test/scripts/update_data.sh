#!/bin/sh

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

# Regardless of the PWD, we always run this from the repo root.
SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" &>/dev/null && pwd)
REPO_ROOT=$(git rev-parse --show-toplevel)
cd $REPO_ROOT

# We need a figma access token exported to the env to do this.
# To get one, go to
# "figma icon at top left" --> Help and Account --> account settings
# Then create a new API access token on that page.
if [[ -z "$FIGMA_ACCESS_TOKEN" ]]; then
    echo "Please define an FIGMA_ACCESS_TOKEN env variable to run this script." 1>&2
    exit 1
fi


cargo run \
    --bin fetch-figma-doc -- \
    --doc-id="LLJtuJldSDcOexRyhmXodq" \
    --api-key="$FIGMA_ACCESS_TOKEN" \
    --nodes="#root" \
    --output="${REPO_ROOT}/crates/utils/gauge-test/data/gauge-test-doc"