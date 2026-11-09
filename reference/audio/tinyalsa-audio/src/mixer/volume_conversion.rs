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

use std::collections::BTreeMap;

use har_platform_api::error::Error;

/// Uses the provided mapping to convert volume from one format to another, making sure
/// provided value is within mapping bounds and interpolated between existing mapping keys.
///
/// Note: This method iterates over the provided mapping, which should be replaced with
/// the BTreeMap lower_bound and upper_bound functions as soon as they are Stable API.
/// https://doc.rust-lang.org/std/collections/struct.BTreeMap.html#method.lower_bound
pub(crate) fn convert_volume_using_mapping(
    mapping: &BTreeMap<u32, u32>,
    value: &u32,
) -> Result<u32, Error> {
    let conversion_if_outside_range = convert_if_outside_range(mapping, value)?;
    if let Some(control_value) = conversion_if_outside_range {
        return Ok(control_value);
    }

    let mut iter = mapping.iter().peekable();
    while let Some(lower_bound) = iter.next() {
        let Some(upper_bound) = iter.peek() else {
            // This should never be reached, as if the value is outside range it should be caught in earlier check.
            break;
        };
        if upper_bound.0 < value {
            continue;
        }
        return interpolated_conversion(&lower_bound, upper_bound, value);
    }
    Err(Error::from("Unknown error converting volume units"))
}

/// Returns the converted using the min/max values if value is outside of the defined mapping.
/// If the new value is within defined mapping this returns None.
fn convert_if_outside_range(
    mapping: &BTreeMap<u32, u32>,
    value: &u32,
) -> Result<Option<u32>, Error> {
    let Some(min_entry) = mapping.first_key_value() else {
        return Err(Error::from("Tried to convert audio without mapping"));
    };
    if min_entry.0 >= value {
        return Ok(Some(*min_entry.1));
    }
    let Some(max_entry) = mapping.last_key_value() else {
        return Err(Error::from("Tried to convert audio without mapping"));
    };
    if max_entry.0 <= value {
        return Ok(Some(*max_entry.1));
    }
    Ok(None)
}

/// Uses linear interpolation to convert between two bounds.
fn interpolated_conversion(
    lower_bound: &(&u32, &u32),
    upper_bound: &(&u32, &u32),
    value: &u32,
) -> Result<u32, Error> {
    let key_range_size =
        upper_bound.0.checked_sub(*lower_bound.0).ok_or(Error::from("uint overflow error"))?; // Note: This can never be 0 due to Map key uniqueness constraint.
    let control_range_size =
        upper_bound.1.checked_sub(*lower_bound.1).ok_or(Error::from("uint overflow_error"))?;

    let range_offset =
        value.checked_sub(*lower_bound.0).ok_or(Error::from("uint overflow error"))?;
    let key_range_offset_decimal = range_offset as f32 / key_range_size as f32;
    let interpolated_value =
        *lower_bound.1 as f32 + control_range_size as f32 * key_range_offset_decimal;
    Ok(interpolated_value.round() as u32)
}

#[cfg(test)]
mod volume_conversion_tests {
    use super::*;

    #[test]
    fn less_than_lower_bound_returns_lower_bound() {
        let mapping = BTreeMap::from_iter(vec![(10_000, 1), (50_000, 5), (120_000, 10)]);

        let result = convert_volume_using_mapping(&mapping, &15).expect("Error converting value");
        assert_eq!(1, result);
    }

    #[test]
    fn exactly_lower_bound_returns_lower_bound() {
        let mapping = BTreeMap::from_iter(vec![(10_000, 1), (50_000, 5), (120_000, 10)]);

        let result =
            convert_volume_using_mapping(&mapping, &10_000).expect("Error converting value");
        assert_eq!(1, result);
    }

    #[test]
    fn exactly_on_upper_bound_returns_upper_bound() {
        let mapping = BTreeMap::from_iter(vec![(10_000, 1), (50_000, 5), (120_000, 10)]);

        let result =
            convert_volume_using_mapping(&mapping, &120_000).expect("Error converting value");
        assert_eq!(10, result);
    }
    #[test]
    fn higher_than_upper_bound_returns_upper_bound() {
        let mapping = BTreeMap::from_iter(vec![(10_000, 1), (50_000, 5), (120_000, 10)]);

        let result =
            convert_volume_using_mapping(&mapping, &200_000).expect("Error converting value");
        assert_eq!(10, result);
    }

    #[test]
    fn exact_match_returns_value() {
        let mapping = BTreeMap::from_iter(vec![(10_000, 1), (50_000, 5), (120_000, 10)]);

        let result =
            convert_volume_using_mapping(&mapping, &50_000).expect("Error converting value");
        assert_eq!(5, result);
    }

    #[test]
    fn between_index_values_returns_linear_interpolation_between_adjacent_mappings() {
        let mapping =
            BTreeMap::from_iter(vec![(10_000, 1), (50_000, 30), (80_000, 40), (120_000, 100)]);

        let result =
            convert_volume_using_mapping(&mapping, &65_000).expect("Error converting value");
        assert_eq!(35, result);
    }
}
