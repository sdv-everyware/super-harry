#!/bin/bash

# Copyright (C) 2026 The Android Open Source Project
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
set -o pipefail

# Usage: dcf_info_gen.sh <dcf_info_tool> <output_file> <input_files...>

DCF_INFO_TOOL="$1"
OUTPUT_FILE="$2"
shift 2
INPUT_FILES="$@"

if [[ -z "$DCF_INFO_TOOL" ]] || [[ -z "$OUTPUT_FILE" ]]; then
  echo "Usage: $0 <dcf_info_tool> <output_file> <input_files...>"
  exit 1
fi

if [[ -z "$OUTPUT_FILE" ]]; then
  echo "Usage: $0 <output_file> <input_files...>"
  exit 1
fi

# Ensure output directory exists
mkdir -p "$(dirname "$OUTPUT_FILE")"

# Initialize an empty array for JSON objects
JSON_ENTRIES=()

echo "DEBUG: Processing files..." >&2

for f in $INPUT_FILES; do
  # Skip JSON config files
  if [[ "$f" == *.json ]]; then
    continue
  fi

  FILENAME=$(basename "$f")
  DCF_FILENAME="$FILENAME"

  TEMP_JSON_OUT="${OUTPUT_FILE}.tmp"
  # Run tool, redirecting stdout/stderr to null as we use --output
  if "$DCF_INFO_TOOL" --json "$f" --output "$TEMP_JSON_OUT" >/dev/null 2>&1; then
      if [[ -f "$TEMP_JSON_OUT" ]]; then
          DCF_INFO_RAW_OUTPUT=$(cat "$TEMP_JSON_OUT")
          rm -f "$TEMP_JSON_OUT"
          DCF_INFO_OUTPUT="\"dcf_info\":${DCF_INFO_RAW_OUTPUT}"
          echo "DEBUG: Successfully processed $FILENAME" >&2
      else
          DCF_INFO_OUTPUT="\"dcf_info\":{\"error\": \"Output file not created\"}"
          echo "Error: Output file not created for $f" >&2
      fi
  else
      # If tool failed (non-zero exit), check if it wrote error json to file anyway
      if [[ -f "$TEMP_JSON_OUT" ]]; then
          DCF_INFO_RAW_OUTPUT=$(cat "$TEMP_JSON_OUT")
          rm -f "$TEMP_JSON_OUT"
          DCF_INFO_OUTPUT="\"dcf_info\":${DCF_INFO_RAW_OUTPUT}"
      else
           DCF_INFO_OUTPUT="\"dcf_info\":{\"error\": \"Tool execution failed\"}"
      fi
      echo "Error processing $f" >&2
  fi

  JSON_ENTRY="{\"dcf_filename\":\"${DCF_FILENAME}\", ${DCF_INFO_OUTPUT}}"
  JSON_ENTRIES+=("$JSON_ENTRY")

done

# Join JSON entries with commas
IFS=, # Internal Field Separator set to comma
FINAL_JSON="{\"documents\":[${JSON_ENTRIES[*]}]}"

echo "$FINAL_JSON" > "$OUTPUT_FILE"

echo "DEBUG: Generated merged JSON: $OUTPUT_FILE" >&2
