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

import com.google.displaysafety.camera.IHarCameraDevice;
import com.google.displaysafety.camera.OpenCameraError;

/**
 * Result of attempting to open a camera device.
 */
@VintfStability
union OpenCameraResult {
    /** The handle to the opened camera device on success. */
    IHarCameraDevice device;
    /** The error details if the operation failed. */
    OpenCameraError error;
}
