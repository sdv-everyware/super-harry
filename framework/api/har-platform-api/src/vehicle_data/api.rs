use std::fmt::Debug;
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
use crate::error::Error;

/// A basic store of a single string tagged vehicle datum.
/// The string identifies the data type and only has meaning on a given platform.
///
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleData<T> {
    /// The owned string tag for this datum.
    pub name: String,
    /// Generic owned data type.
    pub data: T,
}

impl<T> VehicleData<T> {
    /// Moves in a value to initialize the struct.
    ///
    /// # Arguments
    ///
    /// * `name` - A string slice that holds the data fragment identifier.
    /// * `data` - Generic for specific data type.
    ///
    pub fn new(name: &str, data: T) -> VehicleData<T> {
        VehicleData { name: name.into(), data }
    }
}

/// A vehicle data bus update.
///
#[derive(Debug, Clone, PartialEq)]
pub enum VehicleDataType {
    /// A vehicle bus Boolean update.
    Bool(VehicleData<bool>),
    /// A vehicle bus signed 32 bit integer update.
    I32(VehicleData<i32>),
    /// A vehicle bus unsigned 32 bit integer update.
    U32(VehicleData<u32>),
    /// A vehicle bus 32 bit floating point update.
    F32(VehicleData<f32>),
    /// A vehicle bus 64 bit floating point update.
    F64(VehicleData<f64>),
    /// A vehicle bus unsigned 8 bit integer update.
    U8(VehicleData<u8>),
    /// A vehicle bus string update.
    String(VehicleData<String>),
    /// A vehicle bus "binary" update, which is defined as a vector of unsigned 8 bit integers.
    Binary(VehicleData<Vec<u8>>),
}

impl VehicleDataType {
    /// Returns the name of the data.
    pub fn get_name(&self) -> &String {
        match &self {
            VehicleDataType::Bool(data) => &data.name,
            VehicleDataType::I32(data) => &data.name,
            VehicleDataType::U32(data) => &data.name,
            VehicleDataType::F32(data) => &data.name,
            VehicleDataType::F64(data) => &data.name,
            VehicleDataType::U8(data) => &data.name,
            VehicleDataType::String(data) => &data.name,
            VehicleDataType::Binary(data) => &data.name,
        }
    }

    /// Returns the value of the data, for debugging purposes. Not suitable for presentation.
    pub fn get_value(&self) -> Box<&dyn Debug> {
        match &self {
            VehicleDataType::Bool(data) => Box::new(&data.data),
            VehicleDataType::I32(data) => Box::new(&data.data),
            VehicleDataType::U32(data) => Box::new(&data.data),
            VehicleDataType::F32(data) => Box::new(&data.data),
            VehicleDataType::F64(data) => Box::new(&data.data),
            VehicleDataType::U8(data) => Box::new(&data.data),
            VehicleDataType::String(data) => Box::new(&data.data),
            VehicleDataType::Binary(data) => Box::new(&data.data),
        }
    }
}

/// A convenience generic trait which allows easier client code instantiation of `VehicleDataType` enum values.
///
pub trait VehicleDataTypeNew<T> {
    /// Instantiate a new `VehicleDataType` enum member given string data and an owned generic data type.
    ///
    /// # Arguments
    ///
    /// * `name` - A string slice that holds the data fragment identifier.
    /// * `data` - Generic for specific data type.
    ///
    fn vehicle_data_new(name: &str, data: T) -> VehicleDataType;
}

/// Boolean implementation of the VehicleDataTypeNew trait.
/// Allows client code to instantiate the enumeration more easily.
impl VehicleDataTypeNew<bool> for bool {
    /// Instantiate a new `VehicleDataType::Bool` with a specified string tag and value.
    ///
    /// # Arguments
    ///
    /// * `name` - A string slice that holds the data fragment identifier.
    /// * `data` - Boolean data value of the new instance.
    ///
    fn vehicle_data_new(name: &str, data: bool) -> VehicleDataType {
        VehicleDataType::Bool(VehicleData::new(name, data))
    }
}

/// Signed 32 bit integer implementation of the VehicleDataTypeNew trait.
/// Allows client code to instantiate the enumeration more easily.
impl VehicleDataTypeNew<i32> for i32 {
    /// Instantiate a new `VehicleDataType::I32` with a specified string tag and value.
    ///
    /// # Arguments
    ///
    /// * `name` - A string slice that holds the data fragment identifier.
    /// * `data` - `i32` data value of the new instance.
    ///
    fn vehicle_data_new(name: &str, data: i32) -> VehicleDataType {
        VehicleDataType::I32(VehicleData::new(name, data))
    }
}

/// Unsigned 32 bit integer implementation of the VehicleDataTypeNew trait.
/// Allows client code to instantiate the enumeration more easily.
impl VehicleDataTypeNew<u32> for u32 {
    /// Instantiate a new `VehicleDataType::U32` with a specified string tag and value.
    ///
    /// # Arguments
    ///
    /// * `name` - A string slice that holds the data fragment identifier.
    /// * `data` - `u32` data value of the new instance.
    ///
    fn vehicle_data_new(name: &str, data: u32) -> VehicleDataType {
        VehicleDataType::U32(VehicleData::new(name, data))
    }
}

/// 32 bit floating point implementation of the VehicleDataTypeNew trait.
/// Allows client code to instantiate the enumeration more easily.
impl VehicleDataTypeNew<f32> for f32 {
    /// Instantiate a new `VehicleDataType::F32` with a specified string tag and value.
    ///
    /// # Arguments
    ///
    /// * `name` - A string slice that holds the data fragment identifier.
    /// * `data` - `f32` data value of the new instance.
    ///
    fn vehicle_data_new(name: &str, data: f32) -> VehicleDataType {
        VehicleDataType::F32(VehicleData::new(name, data))
    }
}

/// 64 bit floating point implementation of the VehicleDataTypeNew trait.
/// Allows client code to instantiate the enumeration more easily.
impl VehicleDataTypeNew<f64> for f64 {
    /// Instantiate a new `VehicleDataType::F64` with a specified string tag and value.
    ///
    /// # Arguments
    ///
    /// * `name` - A string slice that holds the data fragment identifier.
    /// * `data` - `f64` data value of the new instance.
    ///
    fn vehicle_data_new(name: &str, data: f64) -> VehicleDataType {
        VehicleDataType::F64(VehicleData::new(name, data))
    }
}

/// Unsigned 8 bit integer implementation of the VehicleDataTypeNew trait.
/// Allows client code to instantiate the enumeration more easily.
impl VehicleDataTypeNew<u8> for u8 {
    /// Instantiate a new `VehicleDataType::U8` with a specified string tag and value.
    ///
    /// # Arguments
    ///
    /// * `name` - A string slice that holds the data fragment identifier.
    /// * `data` - `u8` data value of the new instance.
    ///
    fn vehicle_data_new(name: &str, data: u8) -> VehicleDataType {
        VehicleDataType::U8(VehicleData::new(name, data))
    }
}

/// String implementation of the VehicleDataTypeNew trait.
/// Allows client code to instantiate the enumeration more easily.
impl VehicleDataTypeNew<String> for String {
    /// Instantiate a new `VehicleDataType::String` with a specified string tag and value.
    ///
    /// # Arguments
    ///
    /// * `name` - A string slice that holds the data fragment identifier.
    /// * `data` - `String` data value of the new instance.
    ///
    fn vehicle_data_new(name: &str, data: String) -> VehicleDataType {
        VehicleDataType::String(VehicleData::new(name, data))
    }
}

/// "Binary" (vector of unsigned 8 bit integers) implementation of the VehicleDataTypeNew trait.
/// Allows client code to instantiate the enumeration more easily.
impl VehicleDataTypeNew<Vec<u8>> for Vec<u8> {
    /// Instantiate a new `VehicleDataType::Vec<u8>` with a specified string tag and value.
    ///
    /// # Arguments
    ///
    /// * `name` - A string slice that holds the data fragment identifier.
    /// * `data` - `Vec<u8>` data value of the new instance.
    ///
    fn vehicle_data_new(name: &str, data: Vec<u8>) -> VehicleDataType {
        VehicleDataType::Binary(VehicleData::new(name, data))
    }
}

/// Instantiate a new `VehicleDataType` enum value with a specified string tag and value.
///
/// Note that the types specified must have an implementation above. To support new types, add an addition implementation of the `vehicle_data_new` trait for the type as above.
///
/// # Arguments
///
/// * `name` - A string slice that holds the data fragment identifier.
/// * `data` - Generic data value of the new instance.
///
#[inline]
pub fn vehicle_data_new<T>(name: &str, data: T) -> VehicleDataType
where
    T: VehicleDataTypeNew<T>,
{
    T::vehicle_data_new(name, data)
}

/// Instantiate a VehicleDataType from a tuple comprised of a string identifier and a generic data type.
/// This is provided to allow client code to instantiate VehicleDataTypes more cleanly.
///
impl<T> From<(&str, T)> for VehicleDataType
where
    T: VehicleDataTypeNew<T>,
{
    fn from(val: (&str, T)) -> Self {
        vehicle_data_new(val.0, val.1)
    }
}

/// A Vehicle Data Listener abstraction.
///
/// This defined a trait which *client code* must implement to pick up vehicle data subsystem updates.
/// See the `PlatformVehicleData` trait below for how this client implementation is passed to a platform implementation.
///
pub trait VehicleDataListener {
    /// Invoked when new vehicle data is available.
    ///
    /// Note that the types specified must have an implementation above. To support new types, add an addition implementation of the `vehicle_data_new` trait for the type as above.
    ///
    /// # Arguments
    ///
    /// * `&mut self` - Provided to enable client implementations to manipulate their own listener's state as needed.
    /// * `data` - An owned `VehicleDataType` instance describing what vehicle data has changed on the bus.
    ///
    /// # Returns `Ok(())` on success and a `har_platform_api::error::Error` on Error.
    /// Platform implementations will check this returned value for error.
    ///
    fn on_update(&mut self, data: VehicleDataType) -> Result<(), Error>;
}

/// Vehicle Data Platform Interface
/// Platforms implement this trait to provide clients with a way to pick up vehicle data (usually CAN bus or other) updates.
///
pub trait PlatformVehicleData {
    /// Provide a listener implementation to the platform which will have its `on_update` method invoked with vehicle bus data as it changes.
    /// The exact behavior of how often the `on_update` method is called (either on data change, or at some interval) is left to the platform implementation.
    ///
    /// Clients must implement their own `VehicleDataListener` implementation. One example implementation is provided in the `harry` framework code.
    ///
    /// # Arguments
    ///
    /// * `data` - An `VehicleDataListener` instance which platform code will take ownership of. Platform code will call the listener's `on_update` method when new vehicle data is available.
    ///
    /// # Returns `Ok(())` on success and a `har_platform_api::error::Error` on Error.
    /// Platforms should provide an adequately descriptive error to aid debugging.
    ///
    fn set_vehicle_data_listener(
        &mut self,
        listener: impl VehicleDataListener + Send + 'static,
    ) -> Result<(), Error>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vehicle_data_tests() {
        let i32_data = vehicle_data_new("i32-test-data", 1234i32);
        assert_eq!(
            i32_data,
            VehicleDataType::I32(VehicleData { name: "i32-test-data".to_string(), data: 1234i32 })
        );

        let i32_data: VehicleDataType = ("i32-test-data", 1234i32).into();
        assert_eq!(
            i32_data,
            VehicleDataType::I32(VehicleData { name: "i32-test-data".to_string(), data: 1234i32 })
        );

        let u32_data = vehicle_data_new("u32-test-data", 5678u32);
        assert_eq!(
            u32_data,
            VehicleDataType::U32(VehicleData { name: "u32-test-data".to_string(), data: 5678u32 })
        );

        let u32_data: VehicleDataType = ("u32-test-data", 5678u32).into();
        assert_eq!(
            u32_data,
            VehicleDataType::U32(VehicleData { name: "u32-test-data".to_string(), data: 5678u32 })
        );

        let f32_data = vehicle_data_new("f32-test-data", 1.234f32);
        assert_eq!(
            f32_data,
            VehicleDataType::F32(VehicleData { name: "f32-test-data".to_string(), data: 1.234f32 })
        );

        let f32_data: VehicleDataType = ("f32-test-data", 1.234f32).into();
        assert_eq!(
            f32_data,
            VehicleDataType::F32(VehicleData { name: "f32-test-data".to_string(), data: 1.234f32 })
        );

        let f64_data = vehicle_data_new("f64-test-data", 5.678f64);
        assert_eq!(
            f64_data,
            VehicleDataType::F64(VehicleData { name: "f64-test-data".to_string(), data: 5.678f64 })
        );

        let f64_data: VehicleDataType = ("f64-test-data", 5.678f64).into();
        assert_eq!(
            f64_data,
            VehicleDataType::F64(VehicleData { name: "f64-test-data".to_string(), data: 5.678f64 })
        );

        let u8_data = vehicle_data_new("u8-test-data", 0xffu8);
        assert_eq!(
            u8_data,
            VehicleDataType::U8(VehicleData { name: "u8-test-data".to_string(), data: 0xffu8 })
        );

        let u8_data: VehicleDataType = ("u8-test-data", 0xffu8).into();
        assert_eq!(
            u8_data,
            VehicleDataType::U8(VehicleData { name: "u8-test-data".to_string(), data: 0xffu8 })
        );

        let string_data = vehicle_data_new("string-test-data", "hello-world".to_string());
        assert_eq!(
            string_data,
            VehicleDataType::String(VehicleData {
                name: "string-test-data".to_string(),
                data: "hello-world".to_string()
            })
        );

        let string_data: VehicleDataType = ("string-test-data", "hello-world".to_string()).into();
        assert_eq!(
            string_data,
            VehicleDataType::String(VehicleData {
                name: "string-test-data".to_string(),
                data: "hello-world".to_string()
            })
        );

        let binary_data = vehicle_data_new("binary-test-data", vec![0x0u8, 0xffu8, 0x0u8, 0xffu8]);
        assert_eq!(
            binary_data,
            VehicleDataType::Binary(VehicleData {
                name: "binary-test-data".to_string(),
                data: vec!(0x0u8, 0xffu8, 0x0u8, 0xffu8)
            })
        );

        let binary_data: VehicleDataType =
            ("binary-test-data", vec![0x0u8, 0xffu8, 0x0u8, 0xffu8]).into();
        assert_eq!(
            binary_data,
            VehicleDataType::Binary(VehicleData {
                name: "binary-test-data".to_string(),
                data: vec!(0x0u8, 0xffu8, 0x0u8, 0xffu8)
            })
        );
    }
}
