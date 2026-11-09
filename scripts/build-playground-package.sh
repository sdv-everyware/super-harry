#!/bin/bash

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

# A mini, self-contained packaging script for the playground app
# that supports Linux, Cuttlefish and Osprey.

# crash on errors
set -e

CURRENT_DIR=$(dirname "$0")
PROJECT_BASE=$(realpath $CURRENT_DIR/../)
echo "Project dir: $PROJECT_BASE"

WORKSPACE=$(mktemp -d -t gui-playground-XXXXXXXX)
echo "Workspace output: $WORKSPACE"

DATA_DIR=$WORKSPACE/data
LINUX_DIR=$WORKSPACE/linux
SDV_x86_64_DIR=$WORKSPACE/sdv-x86_64-cuttlefish
SDV_ARM64_DIR=$WORKSPACE/sdv-arm64-osprey

mkdir $DATA_DIR
mkdir $LINUX_DIR
mkdir $SDV_x86_64_DIR
mkdir $SDV_ARM64_DIR

PACKAGE_ZIP=$(mktemp -t gui-playground-package-XXXXXXXX.zip)
OUT_ZIP="$1"

##### Resources
cp $PROJECT_BASE/utils/gui-playground-app/data/gui-playground-app-doc $DATA_DIR/
cp $PROJECT_BASE/utils/gui-playground-app/data/icons/* $DATA_DIR/

ANDROID_LAUNCH_SCRIPT=$(cat <<EOF
#/bin/bash
CURRENT_DIR=\$(dirname "\$0")
set -e

adb root
adb wait-for-device
adb push \$CURRENT_DIR/* /data/local/tmp/
adb push \$CURRENT_DIR/../data /data/local/tmp/
adb shell stop harry
trap "adb shell start harry" INT
adb shell LD_LIBRARY_PATH=/data/local/tmp/ /data/local/tmp/gui-playground -d /data/local/tmp/data
EOF
)

##### Linux
echo "Building the Linux package"
#cargo clean
cargo b --package gui-playground-app --release
cp $PROJECT_BASE/target/release/gui-playground $LINUX_DIR/
find $PROJECT_BASE/target/release/ -name 'libimpeller.so' -exec cp {} $LINUX_DIR/ ';'
cat <<EOF > $LINUX_DIR/launch-gui-playground.sh
#/bin/bash
CURRENT_DIR=\$(dirname "\$0")
LD_LIBRARY_PATH=\$CURRENT_DIR \$CURRENT_DIR/gui-playground -d \$CURRENT_DIR/../data
EOF

##### SDV x86_64 (Cuttlefish)
echo "Building the SDV x86_64 (Cuttlefish) package"
#cargo clean
$PROJECT_BASE/scripts/build-playground-android.sh -a x86_64 -t sdv
cp $PROJECT_BASE/target/x86_64-linux-android/release/gui-playground $SDV_x86_64_DIR/
find $PROJECT_BASE/target/x86_64-linux-android/release/ -name 'libimpeller.so' -exec cp {} $SDV_x86_64_DIR/ ';'
echo "$ANDROID_LAUNCH_SCRIPT" > $SDV_x86_64_DIR/launch-gui-playground.sh

##### SDV arm64 (Osprey)
echo "Building the SDV arm64 (Osprey) package"
#cargo clean
$PROJECT_BASE/scripts/build-playground-android.sh -a arm64 -t sdv
cp $PROJECT_BASE/target/aarch64-linux-android/release/gui-playground $SDV_ARM64_DIR/
find $PROJECT_BASE/target/aarch64-linux-android/release/ -name 'libimpeller.so' -exec cp {} $SDV_ARM64_DIR/ ';'
echo "$ANDROID_LAUNCH_SCRIPT" > $SDV_ARM64_DIR/launch-gui-playground.sh

####### Set permissions
chmod +x $LINUX_DIR/launch-gui-playground.sh
chmod +x $SDV_x86_64_DIR/launch-gui-playground.sh
chmod +x $SDV_ARM64_DIR/launch-gui-playground.sh

###### Complete
echo "Launch on Linux: $LINUX_DIR/launch-gui-playground.sh"
echo "Launch on x86_64 SDV Cuttlefish: $SDV_x86_64_DIR/launch-gui-playground.sh"
echo "Launch on arm64 SDV Osprey: $SDV_ARM64_DIR/launch-gui-playground.sh"

# Package the workspace into $PACKAGE_ZIP
rm $PACKAGE_ZIP
cd $WORKSPACE
zip -r $PACKAGE_ZIP ./
echo "Package was created in $PACKAGE_ZIP"

# Automated scripts can specify the output path for the created package.
if [ ! -z "${OUT_ZIP}" ]; then
    cp $PACKAGE_ZIP $OUT_ZIP
    echo "Copied the output zip file to $OUT_ZIP"
fi
