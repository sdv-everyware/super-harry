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

TARGET_DEVICE_SERIAL=""
TEST_DIR=""
TEST_BUILD_SCRIPT="./crates/utils/har-platform-tests/scripts/build-tests-android.sh"
SEARCH_STRING="Executable " # A string token to extract a path to test binaires from the output of a build script.
ARCH_TYPE=""
ADB_COMMAND="adb"

# --- Color Variables ---
BOLD_RED='\033[1;31m' # Optional: for bold/bright red
NC='\033[0m' # No Color (reset)

while getopts "a:s:t:?" opt; do
  case $opt in
    a) ARCH_TYPE=$OPTARG;;
    s) TARGET_DEVICE_SERIAL=$OPTARG;;
    t) TEST_DIR=$OPTARG;;
    [?])
      printf "${BOLD_RED}ERROR:${NC} Unexpected option: $opt\n"
      printf "\tTarget device serial (-s identifier): a serial / identifier of a device under test, DUT.\n"
      printf "\tTest dir (-t path to the directory): a location where test binaries will be placed.\n"
      printf "\tSupported CPU ABIs (-a ABI): x86_64, arm64\n"
      exit
      ;;
  esac
done

# Check mandatory conditions.
if ! [[ "$ARCH_TYPE" =~ ^(x86_64|arm64)$ ]]; then
    printf "${BOLD_RED}ERROR:${NC} Unexpected architecture $ARCH_TYPE.\n"
    exit 1
fi

if [[ -z "$TARGET_DEVICE_SERIAL" ]]; then
    printf "${BOLD_RED}ERROR:${NC} A target device is not specified, please pass the serial of a DUT with -s option." 1>&2
    exit 1
fi

if [[ -z "$TEST_DIR" ]]; then
    printf "${BOLD_RED}ERROR:${NC} A location of test binaries on a target device is not specified, please set it with -t option." 1>&2
    exit 1
fi

if ! "$ADB_COMMAND" devices | grep -q -- "$TARGET_DEVICE_SERIAL"; then
    printf "${BOLD_RED}ERROR:${NC} $TARGET_DEVICE_SERIAL does not exist.\n" >&2
    exit 1
fi

# Become a root user.
"$ADB_COMMAND" -s "$TARGET_DEVICE_SERIAL" root

if ! "$ADB_COMMAND" -s "$TARGET_DEVICE_SERIAL" shell ls "$TEST_DIR" | grep -q -- "No such file"; then
    # Create a test directory if it does not exist yet.
    printf "Create $TEST_DIR on $TARGET_DEVICE_SERIAL"
    "$ADB_COMMAND" -s "$TARGET_DEVICE_SERIAL" shell mkdir -p "$TEST_DIR"
fi

# Regardless of the PWD, we always run this from the repo root.
SCRIPT_DIR=$( cd -- "$( dirname -- "${BASH_SOURCE[0]}" )" &> /dev/null && pwd )
REPO_ROOT=${SCRIPT_DIR}/../../../..
cd $REPO_ROOT

# Build test binaries and upload them to a given location.
if [ ! -f $TEST_BUILD_SCRIPT ]; then
    printf "${BOLD_RED}ERROR:${NC} Script '$TEST_BUILD_SCRIPT' not found.\n" >&2
    exit 1
fi

if [ ! -x $TEST_BUILD_SCRIPT ]; then
    printf "${BOLD_RED}ERROR:${NC} Script '$TEST_BUILD_SCRIPT' is not executable.\n" >&2
    exit 1
fi

printf "Start building test binaries for Android.\n"
declare -a all_paths
while IFS= read -r line; do
    # Check if the current line contains the search string.
    if [[ "$line" == *"$SEARCH_STRING"* ]]; then
        #printf "DEBUG: Found matching line: $line"
        marker=".rs ("
        extracted_path="${line#*$marker}"
        extracted_path=$(printf "$extracted_path" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//') # More portable trim
        cleaned_path="${extracted_path%\)}"

        if [ -n "$extracted_path" ]; then
            all_paths+=("$cleaned_path")
        fi
    fi
done < <("$TEST_BUILD_SCRIPT" -a arm64 2>&1)

if [ ${#all_paths[@]} -gt 0 ]; then
  # Use printf to print each element on a new line, sort uniquely,
  # and read back into a new array. Handles spaces in paths correctly.
  mapfile -t unique_paths < <(printf "%s\n" "${all_paths[@]}" | sort -u)

  printf "Total test binaries found: ${#unique_paths[@]}.\n"

  # Iterate over the unique paths
  for path in "${unique_paths[@]}"; do
    printf "\tUploading "$path" to "$TARGET_DEVICE_SERIAL".\n"
    "$ADB_COMMAND" -s "$TARGET_DEVICE_SERIAL" push $path "$TEST_DIR"
  done
else
    printf "${BOLD_RED}ERROR:${NC}No paths matching the criteria were found.\n"
    exit 1
fi

# Execute tests
while IFS= read -r -d $'\0' test_file; do
    printf "Execute: %s\n" "$test_file"
    if ( "$ADB_COMMAND" -s "$TARGET_DEVICE_SERIAL" shell "$test_file" < /dev/null ); then
        status=$? # Capture the subshell's exit status.
        printf "Test execution was SUCCESSFUL.\n"
    else
        status=$? # Capture the subshell's exit status.
        printf "Test execution was ${BOLD_RED}FAILED${NC}.\n"
    fi
done < <("$ADB_COMMAND" -s "$TARGET_DEVICE_SERIAL" shell find "$TEST_DIR" -maxdepth 1 -type f -executable -print0)

printf "Done\n"
exit 0