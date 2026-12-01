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
            "AB_TARGET": "aosp_cf_x86_64_sdv_media-trunk_staging-userdebug",
            "LOCAL_TARGET": "aosp_cf_x86_64_sdv_media",
        },
        "SDV_IVI": {
            "AB_TARGET": "cluster_cf_x86_64_auto_ds-trunk_staging-userdebug",
            "LOCAL_TARGET": "sdv_ivi_cf",
        },
    },
    "FLASH": {
        "SDV_MEDIA": {
            "AB_TARGET": "aosp_cf_arm64_sdv_media-trunk_staging-userdebug",
            "LOCAL_TARGET": "aosp_cf_arm64_sdv_media",
            "CONFIG_FILE": "sdv_8255/sdv-media-har-dual.json",
            "CONFIG_FILE_TEST_HARNESS": "sdv_8255/sdv-media-har-dual_test-harness.json",
            "CONFIG_FILE_DEV": "sdv_8255/sdv-media-har-dual_dev.json",
        },
        "SDV_IVI": {
            "AB_TARGET": "cluster_sdv_ivi_qc8255_ds-trunk_staging-userdebug",
            "LOCAL_TARGET": "sdv_ivi_arm64",
            "CONFIG_FILE": "sdv_8255/sdv-ivi-1.json",
        },
    },
}

# Bootconfig constants for locked mode
HBK_INSTANCE1 = "799da7577efd41d5b27810c5952fcec0291cbcfd687e77ac9a6cec8370651b1d"
HBK_INSTANCE2 = "a3b876291ff7341d861e325406b96a0b58d0a3daf6b030681b8afc24b84d1160"
HBK_INSTANCE3 = "c1e9daeff3917170e81ea6fe9157ebbc95982462b6c7e622082c22db71972e83"
FACTORY_TRUST = "c779a73d0595a6814ba0414a419e99ad4026ad0feb603f2ad80ee6a9e4d1adb7"
