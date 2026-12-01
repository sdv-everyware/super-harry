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
 * Represents an event occurring on the camera stream.
 */
@VintfStability
parcelable CameraStreamEvent {
    /** The type of the stream event. */
    @Backing(type="int")
    enum EventType {
        UNKNOWN = -1,
        STARTED = 1,
        STOPPED = 2,
        ERROR = 3,
        FRAME_DROPPED = 4,
    }

    EventType type;

    /**
     * Vendor-specific error code if type == ERROR.
     */
    int errorCode;

    /**
     * Optional human-readable message, particularly for ERROR.
     */
    String message;

    /**
     * Optional event payload to convey additional details.
     */
    byte[] payload;
}
