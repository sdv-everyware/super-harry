/*
 * Copyright (C) 2025 The Android Open Source Project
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

use std::cmp::Ordering;
use std::collections::BTreeSet;

use har_platform_api::audio::v2::AmplificationProvider;
use har_platform_api::error::Error;

/// Key frames used to produce linear interpolation.
#[derive(Debug)]
pub struct LinearFadeKeyFrame {
    /// The byte offset for the keyframe.
    /// Note: Byte offset here can be negative, as the keyframe itself does not need to be bound to
    /// the bytes amplified, e.g. in audio playback, a keyframe might be in the past.
    pub byte_offset: i32,

    /// Amplification at the specified byte offset (generally in interval [0.0, 1.0] ).
    pub amp: f64,
}

impl PartialEq for LinearFadeKeyFrame {
    fn eq(&self, other: &Self) -> bool {
        self.byte_offset == other.byte_offset
    }
}

impl Eq for LinearFadeKeyFrame {}

impl PartialOrd for LinearFadeKeyFrame {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for LinearFadeKeyFrame {
    fn cmp(&self, other: &Self) -> Ordering {
        self.byte_offset.cmp(&other.byte_offset)
    }
}

/// Provider for PcmFormat.amplify, used to produce fade effect with linear interpolation between a
/// set of frames.
///
/// Bytes outside the range of key frames will get the amp value of the most adjacent key frame.
/// Example:
/// Amplifying the bytes [10, 10, 10, 10, 10, 10, 10, 10, 10, 10]
/// With the key frames
/// {byte_offset: 2, amp 0.6}, {byte_offset: 6, amp 0.2}
/// will produce the following output.
/// [6, 6, 6, 5, 4, 3, 2, 2, 2, 2]
///        ^           ^
/// Amp   0.6         0.2
#[derive(Debug)]
pub struct LinearFadeAmplificationProvider {
    key_frames: BTreeSet<LinearFadeKeyFrame>,
}

impl LinearFadeAmplificationProvider {
    pub fn new(key_frames: Vec<LinearFadeKeyFrame>) -> Result<Self, Error> {
        Ok(LinearFadeAmplificationProvider { key_frames: BTreeSet::from_iter(key_frames) })
    }

    /// Returns the most adjacent pair of key frames for the given byte offset.
    fn key_frame_interval(
        &self,
        byte_offset: i32,
    ) -> (Option<&LinearFadeKeyFrame>, Option<&LinearFadeKeyFrame>) {
        let key_frames_iter = self.key_frames.iter().peekable();
        let mut previous_frame = None;
        for key_frame in key_frames_iter {
            if key_frame.byte_offset > byte_offset {
                return (previous_frame, Some(key_frame));
            }
            previous_frame = Some(key_frame);
        }
        (previous_frame, None)
    }
}

impl AmplificationProvider for LinearFadeAmplificationProvider {
    fn get_amplification_factor(&self, byte_offset: usize) -> f64 {
        let key_frames = self.key_frame_interval(byte_offset as i32);

        match key_frames {
            // There were no key frames, return amp factor 1.0 to not modify amp.
            (None, None) => 1.0,

            // If there are no bounding frames, use most adjacent defined frame.
            (Some(frame), None) | (None, Some(frame)) => frame.amp,

            // Use linear interpolation between the two found key frames.
            (Some(frame_before), Some(frame_after)) => {
                let frame_bytes = frame_after.byte_offset - frame_before.byte_offset;
                let progress_percent =
                    (byte_offset as f64 - frame_before.byte_offset as f64) / frame_bytes as f64;
                frame_before.amp + (frame_after.amp - frame_before.amp) * progress_percent
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_platform_api::audio::v2::PcmFormat;

    #[test]
    fn without_keyframes_returns_factor_one() {
        let provider = LinearFadeAmplificationProvider::new(vec![])
            .expect("Failed to create LinearFadeAmplificationProvider");

        assert_eq!(provider.get_amplification_factor(3), 1.0);
        assert_eq!(provider.get_amplification_factor(129837), 1.0);
    }

    #[test]
    fn outside_keyframe_range_uses_adjacent_keyframe() {
        let provider = LinearFadeAmplificationProvider::new(vec![
            LinearFadeKeyFrame { byte_offset: 4, amp: 0.5 },
            LinearFadeKeyFrame { byte_offset: 6, amp: 2.0 },
        ])
        .expect("Failed to create LinearFadeAmplificationProvider");

        assert_eq!(provider.get_amplification_factor(3), 0.5);
        assert_eq!(provider.get_amplification_factor(10), 2.0);
    }

    #[test]
    fn interpolates_between_frames() {
        let provider = LinearFadeAmplificationProvider::new(vec![
            LinearFadeKeyFrame { byte_offset: 2, amp: 0.6 },
            LinearFadeKeyFrame { byte_offset: 6, amp: 0.2 },
        ])
        .expect("Failed to create LinearFadeAmplificationProvider");

        assert_eq!(provider.get_amplification_factor(2), 0.6);
        assert_eq!(provider.get_amplification_factor(3), 0.5);
        assert_eq!(provider.get_amplification_factor(4), 0.4);
        assert_eq!(provider.get_amplification_factor(5), 0.3);
        assert_eq!(provider.get_amplification_factor(6), 0.2);
    }

    #[test]
    fn can_be_used_with_pcm_format_to_interpolate_bytes() {
        let provider = LinearFadeAmplificationProvider::new(vec![
            LinearFadeKeyFrame { byte_offset: 2, amp: 0.6 },
            LinearFadeKeyFrame { byte_offset: 6, amp: 0.2 },
        ])
        .expect("Failed to create LinearFadeAmplificationProvider");

        let amplified_bytes = PcmFormat::PcmFormatS8
            .amplify([10; 10].as_ref(), &provider)
            .expect("Error amplifying bytes using linear fade");

        assert_eq!(amplified_bytes, [6, 6, 6, 5, 4, 3, 2, 2, 2, 2]);
    }
}
