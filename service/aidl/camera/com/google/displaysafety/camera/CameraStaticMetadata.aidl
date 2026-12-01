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

import com.google.displaysafety.camera.CameraLocation;
import com.google.displaysafety.camera.CameraLensFacing;
import com.google.displaysafety.camera.CameraIntrinsicParameters;
import com.google.displaysafety.camera.CameraLensDistortionModel;
import com.google.displaysafety.camera.CameraRect;
import com.google.displaysafety.camera.Orientation;
import com.google.displaysafety.camera.CameraStreamConfig;
import com.google.displaysafety.camera.CameraFieldOfView;
import com.google.displaysafety.camera.CameraSizeF;
import com.google.displaysafety.camera.CameraSize;

/**
 * Basic hardware characteristics and static metadata for a camera device.
 */
@VintfStability
parcelable CameraStaticMetadata {
    CameraLocation location;
    CameraLensFacing lensFacing;
    float[] lensInfoAvailableApertures;
    float[] lensInfoAvailableFocalLengths;
    boolean lensInfoAvailableOpticalStabilization;
    CameraIntrinsicParameters lensIntrinsicCalibration;
    float[] lensPoseRotation;
    float[] lensPoseTranslation;
    CameraLensDistortionModel lensDistortion;
    CameraFieldOfView lensFieldOfView;
    CameraSizeF sensorInfoPhysicalSize;
    CameraSize sensorInfoPixelArraySize;
    CameraRect sensorInfoPreCorrectionActiveArraySize;
    CameraRect sensorInfoActiveArraySize;
    Orientation sensorOrientation;
    CameraStreamConfig[] supportedStreamConfigurations;
}
