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

# This script generates an "update package" for the Impeller prebuilts.
# It downloads the latest SDKs and updates the Rust wrapper source code,
# creating a partial directory structure. This package should be overlaid
# onto an existing Android source tree, preserving static files like
# Android.bp and the pre-generated impeller_api_bindings.rs.
#
# Usage: ./update-impeller-prebuilts.sh [IMPELLER_COMMIT_HASH]
# If IMPELLER_COMMIT_HASH is not provided, it defaults to a known-good version.

set -e

# --- Configuration ---
FLUTTER_INFRA_STORAGE="https://storage.googleapis.com/flutter_infra_release/flutter"
ARCHS=("arm64" "arm" "x86_64" "x86")
SDK_FILENAME="impeller_sdk.zip"

# Use the first command-line argument as the version, or the default (v. 3.35)
# if not provided.
IMPELLER_VERSION=${1:-"20f82749394e68bcfbbeee96bad384abaae09c13"}

echo "Using Impeller version: ${IMPELLER_VERSION}"

# Use the script's directory as the base for finding source files.
SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" &> /dev/null && pwd)
REPO_ROOT="${SCRIPT_DIR}/.."

# Set up output directory
OUTPUT_DIR="$(mktemp -d)/impeller_prebuilts_update"
echo "Creating prebuilts update package at: ${OUTPUT_DIR}"

IMPELLER_DEST_BASE="${OUTPUT_DIR}/impeller"
BINDGEN_DEST_BASE="${OUTPUT_DIR}/impeller-rs-bindgen"
WRAPPER_DEST_BASE="${OUTPUT_DIR}/impeller-rs-bindgen-wrapper"
BINDGEN_SRC_BASE="${REPO_ROOT}/framework/graphics/impeller-rs-bindgen"

mkdir -p "${IMPELLER_DEST_BASE}/android"
mkdir -p "${BINDGEN_DEST_BASE}/src"
mkdir -p "${WRAPPER_DEST_BASE}/src"

# --- Download Impeller SDKs ---
for arch in "${ARCHS[@]}"; do
    echo "Processing architecture: ${arch}..."

    flutter_arch="${arch}"
    if [ "${arch}" == "x86_64" ]; then
        flutter_arch="x64"
        echo "Translating arch ${arch} to ${flutter_arch} for download."
    fi

    DEST_DIR="${IMPELLER_DEST_BASE}/android/${arch}"
    mkdir -p "${DEST_DIR}"

    URL="${FLUTTER_INFRA_STORAGE}/${IMPELLER_VERSION}/android-${flutter_arch}/${SDK_FILENAME}"
    OUTPUT_PATH="${DEST_DIR}/${SDK_FILENAME}"

    echo "Downloading from ${URL} to ${OUTPUT_PATH}"
curl --fail -L -o "${OUTPUT_PATH}" "${URL}"

    echo "Successfully downloaded ${SDK_FILENAME} for ${arch}"
done

echo "Extracting required files from SDK..."
ZIP_FOR_EXTRACTION="${IMPELLER_DEST_BASE}/android/arm64/${SDK_FILENAME}"

echo "Extracting LICENSE.sdk.md..."
unzip -p "${ZIP_FOR_EXTRACTION}" LICENSE.sdk.md > "${IMPELLER_DEST_BASE}/LICENSE.sdk.md"

echo "Extracting impeller.h..."
mkdir -p "${BINDGEN_DEST_BASE}/src/out/include"
unzip -p "${ZIP_FOR_EXTRACTION}" include/impeller.h > "${BINDGEN_DEST_BASE}/src/out/include/impeller.h"

echo "Copying impeller-rs-bindgen static source files..."
cp "${BINDGEN_SRC_BASE}/Cargo.toml" "${BINDGEN_DEST_BASE}/"
cp "${BINDGEN_SRC_BASE}/README.md" "${BINDGEN_DEST_BASE}/"
echo "Copied static bindgen crate files."

echo "Generating canonical lib.rs for prebuilts..."
TEMP_LIB_RS=$(mktemp)
cp "${BINDGEN_SRC_BASE}/src/lib.rs" "${TEMP_LIB_RS}"

# Use a temporary file for sed on macOS compatibility
sed -i.bak 's/include!(concat!(env!(\"OUT_DIR\"), "\/impeller-bindgen.rs"));/mod impeller_api_bindings;\npub use impeller_api_bindings::*;/' "${TEMP_LIB_RS}"
rm "${TEMP_LIB_RS}.bak"

echo "Copying canonical lib.rs to both crates..."
cp "${TEMP_LIB_RS}" "${BINDGEN_DEST_BASE}/src/lib.rs"
cp "${TEMP_LIB_RS}" "${WRAPPER_DEST_BASE}/src/lib.rs"

rm "${TEMP_LIB_RS}"
echo "Done."

# Create update tarball.
echo "Creating compressed tarball..."
TARBALL_PATH="$(dirname "${OUTPUT_DIR}")/$(basename "${OUTPUT_DIR}").tar.gz"
tar -czf "${TARBALL_PATH}" -C "${OUTPUT_DIR}" .
echo "Tarball created successfully."

# Output final message and tarball location.
echo ""
echo "Update package successfully created at: ${TARBALL_PATH}"
echo "Extract this tarball over packages/services/display_safety/prebuilts in"
echo "the Android source repo"
