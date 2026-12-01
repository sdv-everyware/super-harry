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
 * A list of camera parameters supported by HAR Camera API.
 */
@VintfStability
@Backing(type="int")
enum CameraParameter {
    BRIGHTNESS = 0,
    CONTRAST = 1,
    SHARPNESS = 2,
    SATURATION = 3,
    HUE = 4,
    AUTO_WHITE_BALANCE = 5,
    WHITE_BALANCE_TEMPERATURE = 6,
    AUTO_EXPOSURE = 7,
    EXPOSURE = 8,
    GAIN = 9,
    GAMMA = 10,
}
