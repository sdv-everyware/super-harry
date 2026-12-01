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
 * A container for camera parameter values of different types.
 */
@VintfStability
union CameraParameterValue {
    boolean boolValue;
    byte byteValue;      // For single 8-bit values (matches Rust U8)
    int intValue;
    float floatValue;
    String stringValue;
    boolean[] boolArray;
    byte[] byteArray;    // For binary blobs (matches Rust Binary/byte[])
    int[] intArray;
    float[] floatArray;
    String[] stringArray;
}
