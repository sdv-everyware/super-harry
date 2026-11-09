# Copyright 2025 The Android Open Source Project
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

# Constants for instance indexing
SDV_MEDIA_INDEX = 0
SDV_IVI_INDEX = 1

# Default local build output directory
DEFAULT_LOCAL_BUILD_DIR = "out/target/product"

# Mode-specific build targets and configurations.
# LAUNCH targets are for Cuttlefish Virtual Devices (CVDs).
# FLASH targets are for physical hardware (e.g., qc8255).
MODES = {
    "LAUNCH": {
        "SDV_MEDIA": {
            "AB_TARGET": "sdv_media_har_cf-trunk_staging-userdebug",
            "LOCAL_TARGET": "sdv_har_cf",
        },
        "SDV_IVI": {
            "AB_TARGET": "cluster_cf_x86_64_auto_ds-trunk_staging-userdebug",
            "LOCAL_TARGET": "sdv_ivi_cf",
        },
    },
    "FLASH": {
        "SDV_MEDIA": {
            "AB_TARGET": "sdv_media_har_qc8255-trunk_staging-userdebug",
            "LOCAL_TARGET": "sdv_har_arm64",
            "CONFIG_FILE": "sdv_8255/sdv-media-har-dual.json",
        },
        "SDV_IVI": {
            "AB_TARGET": "cluster_sdv_ivi_qc8255_ds-trunk_staging-userdebug",
            "LOCAL_TARGET": "sdv_ivi_qc8255",
            "CONFIG_FILE": "sdv_8255/sdv-ivi-1.json",
        },
    },
}
