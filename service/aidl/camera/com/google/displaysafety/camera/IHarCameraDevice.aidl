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
import com.google.displaysafety.camera.CameraFrameDesc;
import com.google.displaysafety.camera.CameraStreamConfig;
import com.google.displaysafety.camera.ICameraStreamListener;
import com.google.displaysafety.camera.CameraParameterValue;

/**
 * Interface representing a specific opened camera device.
 * Used for starting streams, managing buffers, and setting parameters.
 */
@VintfStability
interface IHarCameraDevice {
    /**
     * Gets the static metadata and capabilities for this camera device.
     * @return the CameraDescriptor corresponding to this camera device.
     */
    CameraDescriptor getCameraInfo();

    /**
     * Starts a data stream matching the given config.
     * @param config the requested stream configuration.
     * @param listener the framework callback listener for frames and stream events.
     * @return the actual configuration negotiated by the vendor HAL. Throws ServiceSpecificException on error.
     */
    CameraStreamConfig startStream(in CameraStreamConfig config, ICameraStreamListener listener);

    /**
     * Stops the data stream from this camera device.
     */
    void stopStream();

    /**
     * Returns a consumed buffer back to the camera device queue.
     * @param buffer the frame descriptor containing the handle to return.
     */
    void doneWithFrame(in CameraFrameDesc buffer);

    /** Parameter management. */
    /**
     * Sets a vendor-specific custom parameter.
     * @param customId the string identifier of the parameter to set.
     * @param value the parameter value.
     * @return the resulting value reflecting any modifications applied by the vendor HAL.
     */
    CameraParameterValue setParameter(String customId, in CameraParameterValue value);

    /**
     * Gets a vendor-specific custom parameter.
     * @param customId the string identifier of the parameter to fetch.
     * @return the parameter value.
     */
    CameraParameterValue getParameter(String customId);
}
