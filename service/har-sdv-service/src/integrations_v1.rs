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

use crate::HashMapTopicMapper;

/// Creates the mapper.
pub fn create_topic_map() -> HashMapTopicMapper {
    let mut map = HashMapTopicMapper::new();

    map.add("TirePressure.REAR_LEFT", "tire_pressure_rear_left");
    map.add("TirePressure.FRONT_RIGHT", "tire_pressure_front_right");
    map.add("TirePressure.REAR_RIGHT", "tire_pressure_rear_right");
    map.add("TirePressure.FRONT_LEFT", "tire_pressure_front_left");
    map.add("TirePressure.FIFTH_WHEEL", "tire_pressure_fifth_wheel");
    map.add("VehicleSpeed.VEHICLE_SPEED", "vehicle_speed");
    map.add("VehicleSpeed.SPEEDLIMIT", "speed_limit");
    map.add("VehicleSpeed.MAX_SPEED", "max_speed");
    map.add("VehicleSpeed.VEHICLE_SPEED_EXT", "vehicle_speed");
    map.add("CurrentGear.CURRENT_GEAR", "vehicle_gear");
    map.add("CurrentGear.CURRENT_GEAR_EXT", "vehicle_gear");
    map.add("EngineRpm.ENGINE_RPM", "engine_rpm");
    map.add("TellTaleStatus.PARK_LIGHTS", "park_lights");
    map.add("TellTaleStatus.ADAS", "adas");
    map.add("TellTaleStatus.FOG_LIGHTS", "fog_lights");
    map.add("TellTaleStatus.TRACTION", "traction");
    map.add("TellTaleStatus.SEATBELT_PASSENGER", "seatbelt_passenger");
    map.add("TellTaleStatus.CHECK_ENGINE", "check_engine");
    map.add("TellTaleStatus.OIL_PRESSURE", "oil_pressure");
    map.add("TellTaleStatus.BRAKE", "brake");
    map.add("TellTaleStatus.LOWBEAM", "lowbeam");
    map.add("TellTaleStatus.SEATBELT_DRIVER", "seatbelt_driver");
    map.add("TellTaleStatus.CHARGING_FAILURE", "charging_failure");
    map.add("TellTaleStatus.MAX_SPEED_DISPLAYED", "max_speed_displayed");
    map.add("TellTaleStatus.ENGINE_TEMP", "engine_temp");
    map.add("TellTaleStatus.AIRBAG", "airbag");
    map.add("TellTaleStatus.EMERGENCY_LIGHT", "emergency_light");
    map.add("TellTaleStatus.ABS", "abs");
    map.add("TellTaleStatus.HIBEAM", "hibeam");
    map.add("TellTaleStatus.TURN_SIGNAL_RIGHT", "turn_signal_right");
    map.add("TellTaleStatus.LOW_TIRE_PRESSURE", "low_tire_pressure");
    map.add("TellTaleStatus.TURN_SIGNAL_LEFT", "turn_signal_left");
    map.add("TellTaleStatus.SPEED_LIMIT_DISPLAYED", "speed_limit_displayed");
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mapper::TopicMapper;

    #[test]
    fn test_create_topic_map_contains_critical_topics() {
        let map = create_topic_map();
        // Check for a few critical topics
        assert_eq!(map.map_topic("VehicleSpeed.VEHICLE_SPEED".to_string()), "vehicle_speed");
        assert_eq!(map.map_topic("CurrentGear.CURRENT_GEAR".to_string()), "vehicle_gear");
        assert_eq!(map.map_topic("TellTaleStatus.CHECK_ENGINE".to_string()), "check_engine");
        // Ensure unknown topics return themselves (default behavior of HashMapTopicMapper)
        assert_eq!(map.map_topic("Unknown.Topic".to_string()), "Unknown.Topic");
    }
}
