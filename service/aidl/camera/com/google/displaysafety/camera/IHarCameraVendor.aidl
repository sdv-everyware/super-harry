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

import com.google.displaysafety.camera.CameraDescriptor;
import com.google.displaysafety.camera.ICameraDeviceCallback;
import com.google.displaysafety.camera.IHarCameraDevice;
import com.google.displaysafety.camera.OpenCameraResult;

/**
 * Interface for Display Safety Camera Vendor Platform Abstraction Layer (PAL).
 * Responsible for device enumeration and opening specific camera devices.
 */
@VintfStability
interface IHarCameraVendor {
    // ---- ICameraManager mappings ----
    /**
     * Returns a list of supported camera devices and their static metadata.
     * @return an array of available CameraDescriptor objects.
     */
    CameraDescriptor[] getCameraList();

    /**
     * Opens a camera device.
     * @param cameraId the unique string identifier of the camera.
     * @param callback the framework callback listener for device state and errors.
     * @return a union containing either the device handle or a structured error.
     */
    OpenCameraResult openCamera(String cameraId, ICameraDeviceCallback callback);

    /**
     * Closes an opened camera device.
     * @param device the specific camera device interface to close.
     */
    void closeCamera(in IHarCameraDevice device);
}
