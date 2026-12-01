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

import com.google.displaysafety.camera.CameraColorFormat;
import com.google.displaysafety.camera.Framerate;

/**
 * Configuration parameters for a camera stream.
 * Defines the resolution, framerate, and pixel format of the stream.
 */
@VintfStability
parcelable CameraStreamConfig {
    /** The width of the camera frames in pixels. */
    int width;

    /** The height of the camera frames in pixels. */
    int height;

    /** The framerate of the camera stream. */
    Framerate framerate;

    /** The pixel color format of the camera frames. */
    CameraColorFormat colorFormat;
}
