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

include packages/services/display_safety/service/ivi/sepolicy/ds_ivi_sepolicy.mk

# Set cluster display settings
PRODUCT_COPY_FILES += \
    packages/services/display_safety/service/ivi/files/vendor/etc/display_settings.xml:$(TARGET_COPY_OUT_VENDOR)/etc/display_settings.xml

# TODO: b/380354610
# Set default RRO config
#PRODUCT_COPY_FILES += \
#    packages/services/display_safety/service/ivi/files/product/overlay/config/config.xml:$(TARGET_COPY_OUT_PRODUCT)/overlay/config/config.xml

# Include DriverUI app and enable it using RROs
$(call inherit-product, packages/services/Car/car_product/driverui/driverui_app_and_rros.mk)

# Include SdvCameraPreviewApp, related RROs and configs
$(call inherit-product, packages/services/display_safety/service/ivi/sdv_camera_preview.mk)

PRODUCT_PACKAGES += \
    DriverUILegacyDesignRRO \
    DriverUIStubApp \
    DriverUIPrebuilt \
    AutoVoipTestApp \
    com.android.car.driverui.HarSdvServiceBundle.textproto
