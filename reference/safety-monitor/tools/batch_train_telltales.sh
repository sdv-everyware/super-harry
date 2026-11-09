#!/bin/bash

# Copyright (C) 2025 The Android Open Source Project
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

# Script to batch generate TFLite models for all PNGs in a directory.

# Determine the directory where this script is located
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TRAINER_SCRIPT="${SCRIPT_DIR}/train_telltale_model.py"

# Check dependencies
if [ ! -f "$TRAINER_SCRIPT" ]; then
    echo "Error: Training script not found at $TRAINER_SCRIPT"
    exit 1
fi

INPUT_DIR="$1"
OUTPUT_DIR="${2:-$INPUT_DIR}" # Default to input dir if 2nd arg not provided

if [ -z "$INPUT_DIR" ]; then
    echo "Usage: $0 <input_directory_with_pngs> [output_directory]"
    exit 1
fi

if [ ! -d "$INPUT_DIR" ]; then
    echo "Error: Input directory '$INPUT_DIR' does not exist."
    exit 1
fi

# Create output directory if it doesn't exist
mkdir -p "$OUTPUT_DIR"

echo "Processing images in '$INPUT_DIR'..."
echo "Outputting models to '$OUTPUT_DIR'..."

count=0
# Loop through all png files in the input directory
for img in "$INPUT_DIR"/*.png; do
    # Check if the glob expansion failed (no files found)
    if [ ! -e "$img" ]; then
        echo "No .png files found in $INPUT_DIR"
        break
    fi

    filename=$(basename -- "$img")
    name="${filename%.*}"
    outfile="$OUTPUT_DIR/${name}.tflite"

    echo "----------------------------------------------------------------"
    echo "Generating model for: $filename"

    # Run the python training script
    # You can adjust --margin if needed here, or pass it as another arg to this script
    python3 "$TRAINER_SCRIPT" --input "$img" --output "$outfile" --negatives_dir "$INPUT_DIR"

    if [ $? -eq 0 ]; then
        echo "Successfully generated: ${name}.tflite"
        ((count++))
    else
        echo "FAILED to generate model for $filename"
    fi
done

echo "----------------------------------------------------------------"
echo "Batch processing complete. Generated $count TFLite models."
