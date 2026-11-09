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

# Push an SDV asset folder to the target directory and reboot so HAR can take the change.

set -e

if [ -z "$1" ]; then
  echo "Usage: $0 <folder_name>"
  exit 1
fi

folder_name="$1"
ip_address="${OSPREY_IP_ADDR}"
port="5556"
push_dest="/data/local/tmp/"
copy_dest="/data/vendor/com.google.display_safety.har/assets"
temp_folder="/tmp"/"$folder_name"

# Check if OSPREY_IP_ADDR is set
if [ -z "$ip_address" ]; then
  echo "Error: OSPREY_IP_ADDR environment variable is not set."
  exit 1
fi

if [ ! -d "$folder_name"/sdv ] || [ ! -d "$folder_name"/common ] || [ ! -f resources.tar ]; then
  echo "Error: Missing required files or directories in '$folder_name'."
  exit 1
fi

mkdir -p $temp_folder

cp -r "$folder_name"/sdv "$temp_folder"
cp -r "$folder_name"/common "$temp_folder"
cp resources.tar "$temp_folder"

adb connect "$ip_address":"$port"
adb root

adb push $temp_folder $push_dest/$folder_name

adb shell rm -rf $copy_dest/*

echo "Copying '$push_dest/$folder_name' to '$copy_dest'"

adb shell cp -r $push_dest/$folder_name/* $copy_dest

adb shell sync

sleep 5

#adb shell rm -rf $push_dest/$folder_name

sleep 1

echo "Setting permissions for '$copy_dest'"

adb shell chmod -R 700 $copy_dest/*

sleep 1

rm -rf "$temp_folder"

echo "Folder '$folder_name' pushed, copied, and permissions set."

echo "Restarting Harry..."

sleep 3

adb shell stop harry

sleep 5

adb shell start harry

