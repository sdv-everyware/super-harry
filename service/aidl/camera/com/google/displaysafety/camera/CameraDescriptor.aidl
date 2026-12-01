/*
 * Copyright (C) 2026 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.google.displaysafety.camera;

import com.google.displaysafety.camera.CameraStaticMetadata;
import com.google.displaysafety.camera.CameraParameterInfo;

/**
 * Describes a camera device available on the system.
 */
@VintfStability
parcelable CameraDescriptor {
    /** The unique string identifier for this camera device. */
    String cameraId;

    /**
     * The strongly-typed hardware characteristics and static metadata.
     */
    CameraStaticMetadata staticMetadata;

    /**
     * Discoverable controls and their capabilities.
     */
    CameraParameterInfo[] controlCapabilities;

    /**
     * Vendor-specific opaque extensions, if any.
     * Provides an escape hatch without compromising the strongly-typed core.
     */
    byte[] vendorExtensions;
}
