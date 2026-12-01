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

package com.google.displaysafety.audio;

@VintfStability
@Backing(type="int")
enum PcmFormat {
    /** Unknown or invalid format. */
    UNKNOWN = 0,
    PCM_FORMAT_S16_LE = 1,
    PCM_FORMAT_S32_LE = 2,
    PCM_FORMAT_S8 = 3,
    PCM_FORMAT_S24_LE = 4,
    PCM_FORMAT_S24_3LE = 5,
    PCM_FORMAT_S16_BE = 6,
    PCM_FORMAT_S24_BE = 7,
    PCM_FORMAT_S24_3BE = 8,
    PCM_FORMAT_S32_BE = 9,
    PCM_FORMAT_FLOAT_LE = 10,
    PCM_FORMAT_FLOAT_BE = 11,
}
