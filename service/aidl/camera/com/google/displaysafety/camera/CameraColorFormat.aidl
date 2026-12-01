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

@Backing(type="int")
@VintfStability
enum CameraColorFormat {
    /** Unknown or invalid format. */
    UNKNOWN = -1,
    /** 8-bit per channel RGB format that stores pixels in RGBA order (AB24). */
    RGBA32 = 0,
    /** 8-bit per channel RGB format that stores pixels in ARGB order (BA24). */
    ARGB32 = 1,
    /** 8-bit per channel RGB format that stores pixels in BGRA order (AR24). */
    ABGR32 = 2,
    /** Semi-Planar YUV420 format that has the luminance plane followed by U/V interleaved plane. */
    NV12 = 3,
    /** Semi-planar YUV420 format that has the luminance plane followed by V/U interleaved plane. */
    NV21 = 4,
    /** Full-planar YUV420 format that has the luminance plane followed by the V plane and then the U plane. */
    YV12 = 5,
    /** YUV422 format that stores pixels in YUYV order. */
    YUY2 = 6,
    /** YUV422 format that stores pixels in UYVY order. */
    UYVY = 7,
    /** Bayer RAW format such as RGGB. */
    RAW = 8,
    /** Grayscale / monochome format. */
    Y8 = 9,
    /** Legacy ARGB8888 */
    ARGB8888 = 10,
    /** Legacy ABGR8888 */
    ABGR8888 = 11,
    /** Flexible 8-bit YUV 4:2:0 format. */
    YUV_420_888 = 12,
}
