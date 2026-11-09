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

// TODO: Move this to a library crate

use har_grpc_services::vehicledata::*;
use log::warn;
use std::collections::HashMap;

// Maps from SDV topic name to HAR topic name
pub trait TopicMapper {
    /// Convert an SDV topic name to HAR topic name
    fn map_topic(&self, topic: String) -> String;
}

/// Maps SDV topic-message pairs into VehicleDatas
pub struct SdvToHarMapper<Mapper: TopicMapper> {
    mapper: Mapper,
}

impl Default for HashMapTopicMapper {
    fn default() -> Self {
        Self::new()
    }
}

// Allow unused functions, they might be used later.
// TODO: Remove allow usused after making this a public API in a lib.
#[allow(unused)]
impl<Mapper: TopicMapper> SdvToHarMapper<Mapper> {
    pub fn new(mapper: Mapper) -> Self {
        Self { mapper }
    }

    pub fn map_bool(&self, topic: String, message: bool) -> VehicleData {
        let mut result = VehicleData::new();
        result.name = self.mapper.map_topic(topic);

        let mut data = VehicleDataBool::new();
        data.dataBool = message;
        result.set_dataBool(data);
        result
    }

    pub fn map_i32(&self, topic: String, message: i32) -> VehicleData {
        let mut result = VehicleData::new();
        result.name = self.mapper.map_topic(topic);

        let mut data = VehicleDataI32::new();
        data.dataI32 = message;
        result.set_dataI32(data);
        result
    }

    pub fn map_u32(&self, topic: String, message: u32) -> VehicleData {
        let mut result = VehicleData::new();
        result.name = self.mapper.map_topic(topic);

        let mut data = VehicleDataU32::new();
        data.dataU32 = message;
        result.set_dataU32(data);
        result
    }

    pub fn map_f32(&self, topic: String, message: f32) -> VehicleData {
        let mut result = VehicleData::new();
        result.name = self.mapper.map_topic(topic);

        let mut data = VehicleDataF32::new();
        data.dataF32 = message;
        result.set_dataF32(data);
        result
    }

    pub fn map_f64(&self, topic: String, message: f64) -> VehicleData {
        let mut result = VehicleData::new();
        result.name = self.mapper.map_topic(topic);

        let mut data = VehicleDataF64::new();
        data.dataF64 = message;
        result.set_dataF64(data);
        result
    }

    pub fn map_u8(&self, topic: String, message: u8) -> VehicleData {
        let mut result = VehicleData::new();
        result.name = self.mapper.map_topic(topic);

        let mut data = VehicleDataU8::new();
        data.dataU8 = message as _;
        result.set_dataU8(data);
        result
    }

    pub fn map_string(&self, topic: String, message: String) -> VehicleData {
        let mut result = VehicleData::new();
        result.name = self.mapper.map_topic(topic);

        let mut data = VehicleDataString::new();
        data.dataString = message;
        result.set_dataString(data);
        result
    }
}

/// A simple HashMap based topic mapper implementation
pub struct HashMapTopicMapper {
    map: HashMap<String, String>,
}

impl HashMapTopicMapper {
    pub fn new() -> Self {
        Self { map: HashMap::new() }
    }
    /// Maps `from` topic `to` topic name.
    pub fn add<T: Into<String>, U: Into<String>>(&mut self, from: T, to: U) {
        self.map.insert(from.into(), to.into());
    }
}

impl TopicMapper for HashMapTopicMapper {
    fn map_topic(&self, topic: String) -> String {
        self.map
            .get(&topic)
            .unwrap_or_else(|| {
                warn!("No mapping defined for {}", &topic);
                &topic
            })
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hash_map_topic_mapper_found() {
        let mut mapper = HashMapTopicMapper::new();
        mapper.add("sdv/speed", "har/speed");
        assert_eq!(mapper.map_topic("sdv/speed".to_string()), "har/speed");
    }

    #[test]
    fn test_hash_map_topic_mapper_not_found() {
        let mapper = HashMapTopicMapper::new();
        // Should return original topic if not found
        assert_eq!(mapper.map_topic("unknown/topic".to_string()), "unknown/topic");
    }
    struct MockMapper;
    impl TopicMapper for MockMapper {
        fn map_topic(&self, topic: String) -> String {
            format!("mapped/{}", topic)
        }
    }

    #[test]
    fn test_sdv_to_har_mapper_bool() {
        let mapper = SdvToHarMapper::new(MockMapper);
        let result = mapper.map_bool("test".to_string(), true);
        assert_eq!(result.name, "mapped/test");
        assert!(result.has_dataBool());
        assert!(result.dataBool().dataBool);
    }

    #[test]
    fn test_sdv_to_har_mapper_i32() {
        let mapper = SdvToHarMapper::new(MockMapper);
        let result = mapper.map_i32("test".to_string(), -123);
        assert_eq!(result.name, "mapped/test");
        assert!(result.has_dataI32());
        assert_eq!(result.dataI32().dataI32, -123);
    }

    #[test]
    fn test_sdv_to_har_mapper_u32() {
        let mapper = SdvToHarMapper::new(MockMapper);
        let result = mapper.map_u32("test".to_string(), 123);
        assert_eq!(result.name, "mapped/test");
        assert!(result.has_dataU32());
        assert_eq!(result.dataU32().dataU32, 123);
    }

    #[test]
    fn test_sdv_to_har_mapper_f32() {
        let mapper = SdvToHarMapper::new(MockMapper);
        let result = mapper.map_f32("test".to_string(), 1.5);
        assert_eq!(result.name, "mapped/test");
        assert!(result.has_dataF32());
        assert_eq!(result.dataF32().dataF32, 1.5);
    }

    #[test]
    fn test_sdv_to_har_mapper_string() {
        let mapper = SdvToHarMapper::new(MockMapper);
        let result = mapper.map_string("test".to_string(), "value".to_string());
        assert_eq!(result.name, "mapped/test");
        assert!(result.has_dataString());
        assert_eq!(result.dataString().dataString, "value");
    }
}
