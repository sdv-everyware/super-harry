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

PRODUCT_PACKAGES += \
    SdvCameraPreviewApp \
    CarServiceSdvCameraPreviewAppRRO \

SOONG_CONFIG_NAMESPACES += sdvcamerapreviewapp
SOONG_CONFIG_sdvcamerapreviewapp += enabled
SOONG_CONFIG_sdvcamerapreviewapp_enabled := true

# TODO(b/380467672): Temporarily, we are using a mock EVS HAL and its emulated cameras
#                    on CF-based targets for display-safety.
ENABLE_MOCK_EVSHAL ?= true
ENABLE_EVS_SAMPLE ?= false
