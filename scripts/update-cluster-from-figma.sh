#!/usr/bin/env bash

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

set -e

# This script updates the local serialized Figma documents necessary to support
# the cluster prototype.

# Function: download_figma_doc
# Download a given figma doc to a serialized local file
# Argument 1: The figma doc ID to download. Can be a branch ID.
# Argument 2: The name of the root node of the figma doc (i.e. "#Stage" or other)
# Argument 3: The output serialized document.
# Argument 4: The version ID of the figma doc to download
download_figma_doc() {
    local FIGMA_DOC_ID=$1
    local FIGMA_ROOT_NODE=$2
    local OUTPUT_BINARY_FIGMA_FILE=$3
    local FIGMA_DOC_VERSION_ID=$4
    local HTTP_PROXY_ARG=""
    local VERSION_ARG=""

    if [[ ! -z "${HTTP_PROXY}" ]]; then
        HTTP_PROXY_ARG="--http-proxy=${HTTP_PROXY}"
    fi
    echo -n "  doc_id=${FIGMA_DOC_ID}"
    if [ "$FIGMA_DOC_VERSION_ID" != null ] && [ -n "$FIGMA_DOC_VERSION_ID" ]; then
        echo -n "  version_id=${FIGMA_DOC_VERSION_ID}"
        OUTPUT_BINARY_FIGMA_FILE="${OUTPUT_BINARY_FIGMA_FILE}_${FIGMA_DOC_VERSION_ID}"
        VERSION_ARG="--version-id=$FIGMA_DOC_VERSION_ID"
    fi
    echo
    echo "  output ${OUTPUT_BINARY_FIGMA_FILE}"

    error_if_blank "doc_or_branch_id" $FIGMA_DOC_ID

    cargo run \
        --bin fetch-figma-doc -- \
        --version-id $FIGMA_DOC_VERSION_ID -- \
        --doc-id="$FIGMA_DOC_ID" \
        ${VERSION_ARG} \
        --api-key=$FIGMA_ACCESS_TOKEN \
        ${HTTP_PROXY_ARG} \
        --nodes="$FIGMA_ROOT_NODE" \
        --output=$OUTPUT_BINARY_FIGMA_FILE
}

# Function: download_figma_cluster_doc
# Download a given CLUSTER SPECIFIC figma doc to a serialized local file.
# Clusters MUST have specific stages defined (#harry/heartbeat, #harry/noheartbeat)
# Argument 1: The figma doc ID to download. Can be a branch ID.
# Argument 2: The path of the output serialized document. Filename is the Document ID.
# Argument 3: The version ID of the figma doc to download
download_figma_cluster_doc() {
    local FIGMA_DOC_ID=$1
    local OUTPUT_BINARY_FIGMA_PATH=$2
    local FIGMA_DOC_VERSION_ID=$3
    local FIGMA_DOC_NAME=${4:-$FIGMA_DOC_ID}
    local OUTPUT_BINARY_FIGMA_FILE="${OUTPUT_BINARY_FIGMA_PATH}/${FIGMA_DOC_NAME}"
    local HTTP_PROXY_ARG=""
    local VERSION_ARG=""
    if [[ ! -z "${HTTP_PROXY}" ]]; then
        HTTP_PROXY_ARG="--http-proxy=${HTTP_PROXY}"
    fi

    echo -n "  doc_id=${FIGMA_DOC_ID}"
    if [ "$FIGMA_DOC_VERSION_ID" != null ] && [ -n "$FIGMA_DOC_VERSION_ID" ]; then
        echo -n "  version_id=${FIGMA_DOC_VERSION_ID}"
        OUTPUT_BINARY_FIGMA_FILE="${OUTPUT_BINARY_FIGMA_FILE}_${FIGMA_DOC_VERSION_ID}"
        VERSION_ARG="--version-id=$FIGMA_DOC_VERSION_ID"
    fi
    echo
    echo "  output ${OUTPUT_BINARY_FIGMA_FILE}"

    error_if_blank "doc_or_branch_id" $FIGMA_DOC_ID

    #TODO: We should be able to extract all the telltale nodes in the UiModel.
    cargo run \
        --bin fetch-figma-doc -- \
        --doc-id="$FIGMA_DOC_ID" \
        ${VERSION_ARG} \
        --api-key=$FIGMA_ACCESS_TOKEN \
        ${HTTP_PROXY_ARG} \
        --nodes="#Stage" \
        --nodes="#HAR-stage" \
        --nodes="#HAR-stage-display-ivi" \
        --nodes="#HAR-UI-display-ivi" \
        --nodes="#HAR-UI-Wrapper" \
        --nodes="Homologation UI" \
        --nodes="Homologation/ UI" \
        --nodes="Homologation\ UI" \
        --nodes="#android-stage" \
        --nodes="#telltale/abs" \
        --nodes="#telltale/airbag" \
        --nodes="#telltale/brake" \
        --nodes="#telltale/traction" \
        --nodes="#telltale/low-tire-pressure" \
        --nodes="#telltale/park-lights" \
        --nodes="#telltale/fog-lights" \
        --nodes="#telltale/low-beam" \
        --nodes="#telltale/hi-beam" \
        --nodes="#telltale/no-seatbelt" \
        --nodes="#telltale/traction" \
        --nodes="#android/encoded-data" \
        --nodes="TelltalesLayer" \
         --nodes="Component" \
        --nodes="root/display_1" \
        --nodes="root/display_2" \
        --nodes="ListItemOne" \
        --nodes="ListItemTwo" \
        --nodes="Button" \
        --nodes="Telltale" \
        --output=${OUTPUT_BINARY_FIGMA_FILE}
}

# Function: Download the Figma document IDs specified in data file at `figma-document-ids.json`.
# Sample JSON:
# {
# "figma_docs": [
#   { "doc_id" : "DocOrBranchId" },
#   { "doc_id" : "DocOrBranchId", "version_id": "99999999" }
#  ]
# }
# Argument 1: JSON file path
# Argument 2: The path of the output serialized document. Filename is the Document ID.
read_json_file_and_download() {
    local INPUT_JSON_IDS_PATH=$1
    local OUTPUT_BINARY_FIGMA_PATH=$2
    local IDX=0
    if [ -e $INPUT_JSON_IDS_PATH ]; then
        echo "Using input file: $(readlink -f $INPUT_JSON_IDS_PATH)"
    else
        echo "File not found: $INPUT_JSON_IDS_PATH"
        print_help
        exit 1
    fi

    echo "Download location: $(readlink -f $OUTPUT_BINARY_FIGMA_PATH)"
    jq -c '.figma_docs | .[]' $INPUT_JSON_IDS_PATH | while read i; do
        IDX=$((IDX + 1))
        local FIGMA_DOC_ID=$(echo ${i} | jq -r -c '.doc_id')
        local FIGMA_DOC_NAME=$(echo ${i} | jq -r -c 'if has("name") then .name else .doc_id end')
        local FIGMA_DOC_VERSION_ID
        if [ $(echo ${i} | jq -r -c 'has("version_id")') == "true" ]; then
            FIGMA_DOC_VERSION_ID=$(echo ${i} | jq -r -c '.version_id')
        else
            FIGMA_DOC_VERSION_ID="null"
        fi
        error_if_blank "doc_or_branch_id" $FIGMA_DOC_ID
        echo -e "\\nStarting download #${IDX} (${FIGMA_DOC_NAME})"
        download_figma_cluster_doc ${FIGMA_DOC_ID} ${OUTPUT_BINARY_FIGMA_PATH} ${FIGMA_DOC_VERSION_ID} ${FIGMA_DOC_NAME}
    done
}

error_if_blank() {
    if [[ -z "$2" ]]; then
        echo "Missing: $1" 1>&2
        print_help
        exit 1
    fi
}

print_help() {
    cat <<'EOF'
    Usage:

    update-cluster-from-figma
        No args: Read figma-document-ids.json
        JSON structure:
            { "figma_docs": [
                { "doc_id" : "DocOrBranchId" },
                { "doc_id" : "DocOrBranchId", "version_id" : "99999999" }
            ] }

    update-cluster-figma <doc_or_branch_id> <output_path> [version_id]
        doc_or_branch_id: REQUIRED - Document id OR branch id of the figma doc to be downloaded
        output_path:      REQUIRED - Directory path to download the figma doc into
        version_id:       OPTIONAL - Version id of the figma doc to be downloaded. Latest version is downloaded if this is not specified

    REQUIRED:
        Set the FIGMA_ACCESS_TOKEN environment variable
        To get one:
        Open Figma --> Figma icon at top left --> Help and Account --> Account Settings
        Create a new API access token on that page
        https://help.figma.com/hc/en-us/articles/8085703771159-Manage-personal-access-tokens

    OPTIONAL:
        To use a HTTP Proxy, set the HTTP_PROXY environment variable
        Example: HTTP_PROXY="proxy.example.com:3218"
EOF
}


# Regardless of the PWD, we always run this from the repo root.
SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" &>/dev/null && pwd)
REPO_ROOT=${SCRIPT_DIR}/..
cd $REPO_ROOT

# To use a HTTP Proxy, set the HTTP_PROXY environment variable.
# Example: HTTP_PROXY="proxy.example.com:3218"

FIGMA_DOC_IDS_FILE_PATH="scripts/figma-document-ids.json"

echo "Documentation: update-cluster-from-figma.sh help"
echo "Directory: ${REPO_ROOT}"

# We need a figma access token exported to the env to do this.
# To get one, go to
# "figma icon at top left" --> Help and Account --> account settings
# Then create a new API access token on that page.
if [[ -z "$FIGMA_ACCESS_TOKEN" ]]; then
    echo "Please define an FIGMA_ACCESS_TOKEN env variable to run this script." 1>&2
    exit 1
fi

case "${1}" in
# Run script without any arguments to see usage.
help | usage)
    print_help
    ;;

*)
    # Run script without any arguments to download from default json file path
    if [ -z "$1" ]; then
        OUTPUT_PATH="./service/harry-prebuilt/data/assets/common/figma"
        # Download the Figma document IDs specified in our data file at `figma-document-ids.json`.
        # TODO: I'd rather that data were captured here, so dependencies elsewhere should be removed.
        read_json_file_and_download $FIGMA_DOC_IDS_FILE_PATH $OUTPUT_PATH
    elif [ -z "$2" ]; then
        print_help
    else
        download_figma_cluster_doc "$1" "$2" "$3" "$1"
    fi
    ;;

esac
