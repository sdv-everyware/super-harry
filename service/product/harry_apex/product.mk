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

# This will package the HAR reference implementation as an APEX.
# The used SDV services are also packaged as part of the HAR APEX or
# in separate SDV Service Bundle(s).

# Enable APEX updates for this product.
$(call inherit-product, $(SRC_TARGET_DIR)/product/updatable_apex.mk)

# Add product specific sepolicies
BOARD_PRODUCT_SEPOLICY_DIRS += \
    packages/services/display_safety/service/product/sepolicy \

# Allow HAR SDV Service Bundles to use sockets.
SYSTEM_EXT_PUBLIC_SEPOLICY_DIRS += \
    packages/services/display_safety/service/product/har_sdv_service_bundle_apex/lifecycle/sepolicy/public \

SYSTEM_EXT_PRIVATE_SEPOLICY_DIRS += \
    packages/services/display_safety/service/product/har_sdv_service_bundle_apex/lifecycle/sepolicy \

SOONG_CONFIG_NAMESPACES += HARRY_PREBUILT
SOONG_CONFIG_HARRY_PREBUILT += USE_PREBUILT_HARRY_APP

# Set this to true to use the prebuilt harry app.
USE_PREBUILT_HARRY_APP ?= false
SOONG_CONFIG_HARRY_PREBUILT_USE_PREBUILT_HARRY_APP := ${USE_PREBUILT_HARRY_APP}

# Add Harry APEX bundle with all required packages.
PRODUCT_PACKAGES += com.google.display_safety.har

ifeq ($(HARRY_CONFIG_FILES_LIST),)
HARRY_CONFIG_FILES_LIST ?= \
    data/assets/sdv/config/harry-camera-config-android.json \
    data/assets/sdv/config/harry-audio-device-config.json \
    data/assets/sdv/config/harry-chimes-config.json

ifeq ($(USE_PREBUILT_HARRY_APP), true)
    HARRY_CONFIG_FILES_LIST += data/assets/sdv/config/cluster_display_prebuilt/harry-config.json
else
    HARRY_CONFIG_FILES_LIST += data/assets/sdv/config/cluster_display/harry-config.json
    HARRY_CONFIG_FILES_LIST += data/assets/sdv/config/cluster_display/safety-config.json
endif # ifeq ($(USE_PREBUILT_HARRY_APP), true)
endif # ifeq ($(HARRY_CONFIG_FILES_LIST),)


$(call soong_config_set_string_list, HARRY, HARRY_CONFIG_FILES, ${HARRY_CONFIG_FILES_LIST})

# Add SDV Services
PRODUCT_PACKAGES += \
    com.sdv.google.display_safety.services_bundle.apex \

# Add tools/utils
PRODUCT_PACKAGES += \
    harry_rpc_client \
