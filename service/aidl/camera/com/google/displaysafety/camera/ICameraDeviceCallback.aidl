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

/**
 * Callback for camera device state changes.
 */
@VintfStability
interface ICameraDeviceCallback {
    /**
     * Called when the camera device has been disconnected.
     * @param cameraId the unique string identifier of the camera that was disconnected.
     */
    void onDisconnected(String cameraId);

    /**
     * Called when a device error has occurred.
     * @param cameraId the unique string identifier of the camera encountering errors.
     * @param errorCode a vendor-defined error code.
     * @param message an optional human-readable error description.
     */
    void onError(String cameraId, int errorCode, String message);

    /**
     * Called when the camera device has been closed.
     * @param cameraId the unique string identifier of the camera that was closed.
     */
    void onClosed(String cameraId);
}
