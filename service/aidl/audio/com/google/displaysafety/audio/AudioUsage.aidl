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

/**
 * Defines the semantic usage of the audio stream.
 * This allows the vendor implementation to route the audio
 * to the appropriate hardware device (e.g., safety chime vs media).
 */
@VintfStability
@Backing(type="int")
enum AudioUsage {
    /** Unknown or uninitialized usage. */
    UNKNOWN = 0,
    /** Standard media playback (e.g., music, podcasts). */
    MEDIA_PLAYBACK = 1,
    /** System sounds (e.g., UI clicks, generic alerts). */
    SYSTEM_SOUND = 2,
    /** Critical safety chimes (e.g., seatbelt, ADAS warnings). */
    SAFETY_CHIME = 3,
    /** Turn-by-turn navigation instructions. */
    NAVIGATION_GUIDANCE = 4,
    /** Voice assistant interactions or voice commands. */
    VOICE_ASSISTANT = 5,
}
