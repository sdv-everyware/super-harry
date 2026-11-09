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

# TODO: Load config from RO folder, documents from another folder.
# This needs a Harry-prebuild update.

SOURCE_DIR="/apex/com.google.display_safety.har/etc/harry"
DATA_DIR="/data/vendor/com.google.display_safety.har"

# This script is executed at boot by init.rc.
# Copy all files first, then create a .installed file to flag
# the installation process was successful.
# File creation is atomic in terms of creating the .installed file
# will either succeed and be persisted at a reboot or it will not exist.
# This rules out the possibility for a reboot to break the installation.
if [ ! -f "$DATA_DIR/.installed" ]; then
  # Create the data folder if it doesn't exist.
  if [ ! -d "$DATA_DIR" ]; then
    mkdir -p ${DATA_DIR}
  fi
  # Create a directory for sockets with access for the graphics group.
  mkdir -p ${DATA_DIR}/sockets
  chown root:graphics ${DATA_DIR}/sockets
  chmod 770 ${DATA_DIR}/sockets
  chcon u:object_r:vendor_harplatform_socket:s0 ${DATA_DIR}/sockets
  # Copy all resources
  cp -rf $SOURCE_DIR/* $DATA_DIR
  # Create the .installed file to mark the installation as successful.
  touch $DATA_DIR/.installed
  echo "${DATA_DIR} was installed."
else
  echo "${DATA_DIR/.installed} was found, HAR resources are already installed."
fi
