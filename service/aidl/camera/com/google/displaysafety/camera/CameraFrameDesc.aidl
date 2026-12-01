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

import android.hardware.common.NativeHandle;
import com.google.displaysafety.camera.CameraColorFormat;

/**
 * Descriptor for a camera frame buffer.
 */
@VintfStability
parcelable CameraFrameDesc {
    /** A unique identifier for the buffer provided by the vendor. */
    int bufferId;

    /** The shared memory or graphic buffer handle. */
    NativeHandle bufferHandle;

    /** Width of output of this stream in pixels. */
    int width;

    /** Height of output of this stream in pixels. */
    int height;

    /** The number of bytes from one row of pixels in memory to the next row. */
    int stride;

    /** A format of this stream's output. A client may infer a byte-per-pixel from this field. */
    CameraColorFormat format;

    /** The presentation timestamp of the frame in nanoseconds. */
    long timestampNanos;

    /**
     * Serialized dynamic metadata for this specific frame.
     * Allows passing per-frame statistics, exposure times, etc.
     */
    byte[] frameMetadata;
}
