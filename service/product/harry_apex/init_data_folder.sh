#!/system/bin/sh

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

SOURCE_DIR="/apex/com.google.sdv.display_safety.har/etc/harry"
DATA_DIR="/data/com.google.sdv.display_safety.har"

# Generate fingerprint of the source assets using file names and sizes.
# Timestamps are ignored because they are stable (1970-01-01) in APEX.
if [ -d "$SOURCE_DIR" ]; then
  CURRENT_FINGERPRINT=$(ls -lR $SOURCE_DIR | md5sum | cut -d' ' -f1)
else
  CURRENT_FINGERPRINT="source_missing"
fi

INSTALLED_FINGERPRINT=""
if [ -f "$DATA_DIR/.installed" ]; then
  INSTALLED_FINGERPRINT=$(cat $DATA_DIR/.installed)
fi

if [ "$CURRENT_FINGERPRINT" != "$INSTALLED_FINGERPRINT" ]; then
  echo "HAR assets update detected (old: $INSTALLED_FINGERPRINT, new: $CURRENT_FINGERPRINT). Installing..."

  # Create the data folder if it doesn't exist.
  if [ ! -d "$DATA_DIR" ]; then
    mkdir -p ${DATA_DIR}
  fi

  # Clean up old assets to avoid stale files
  rm -rf $DATA_DIR/assets

  # Copy all resources
  cp -rf $SOURCE_DIR/* $DATA_DIR

  # Store the new fingerprint in the .installed file
  echo "$CURRENT_FINGERPRINT" > $DATA_DIR/.installed
  echo "${DATA_DIR} was installed with fingerprint ${CURRENT_FINGERPRINT}."
else
  echo "HAR resources are already up-to-date (fingerprint: ${INSTALLED_FINGERPRINT})."
fi
