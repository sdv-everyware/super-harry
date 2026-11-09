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

# Restores SDV assets folder to what is loaded in APEX

set -e

show_help() {
  echo "This is a utility script for facilitating restoring the existing assets"
  echo "from the SDV file system."
  echo "Simply run the script to restore the assets in the SDV VM."
  echo "It is not recommended to modify the source and dest paths in this script."
}

while [[ $# -gt 0 ]]; do
  case "$1" in
      --help)
      show_help
      exit 0
      ;;
    *)
      echo "Unknown option: $1"
      show_help
      exit 1
      ;;
  esac
done

ip_address="${OSPREY_IP_ADDR}"
port="5556"
src_dest="/apex/com.google.display_safety.har/etc/harry/assets"
copy_dest="/data/vendor/com.google.display_safety.har/assets"

# Check if OSPREY_IP_ADDR is set
if [ -z "$ip_address" ]; then
  echo "Error: OSPREY_IP_ADDR environment variable is not set."
  exit 1
fi

adb connect "$ip_address":"$port"
adb root

adb shell rm -rf $copy_dest/*

sleep 1

echo "Copying '$src_dest' to '$copy_dest'"

adb shell cp -r $src_dest/* $copy_dest

adb shell sync

sleep 1

echo "Setting permissions for '$copy_dest'"

adb shell chmod -R 700 $copy_dest

sleep 1

echo "Rebooting..."

sleep 3

ssh root@${OSPREY_IP_ADDR} "/scripts/reboot"

