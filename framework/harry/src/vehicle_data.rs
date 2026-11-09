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

use std::sync::mpsc::Sender;

use har_platform_api::error::Error;
use har_platform_api::vehicle_data::{VehicleDataListener, VehicleDataType};
use log::warn;

/// Provide an implementation which platform code (of whatever type)
/// can invoke when new Vehicle Data is available.
///
pub struct VehicleDataListenerImpl<ActionsType, IntoActionsType, DataToActionFn>
where
    ActionsType: Send + 'static,
    IntoActionsType: 'static + Into<ActionsType>,
    DataToActionFn: 'static + Fn(VehicleDataType) -> IntoActionsType,
{
    tx: Sender<ActionsType>,
    data_to_action_fn: DataToActionFn,
}

impl<ActionsType, IntoActionsType, DataToActionFn>
    VehicleDataListenerImpl<ActionsType, IntoActionsType, DataToActionFn>
where
    ActionsType: Send + 'static,
    IntoActionsType: 'static + Into<ActionsType>,
    DataToActionFn: 'static + Fn(VehicleDataType) -> IntoActionsType,
{
    /// Create a new VehicleDataListenerImpl.
    pub fn new(
        tx: Sender<ActionsType>,
        data_to_action_fn: DataToActionFn,
    ) -> Result<VehicleDataListenerImpl<ActionsType, IntoActionsType, DataToActionFn>, Error> {
        Ok(VehicleDataListenerImpl { tx, data_to_action_fn })
    }
}

impl<ActionsType, IntoActionsType, DataToActionFn> VehicleDataListener
    for VehicleDataListenerImpl<ActionsType, IntoActionsType, DataToActionFn>
where
    ActionsType: Send + 'static,
    IntoActionsType: 'static + Into<ActionsType>,
    DataToActionFn: 'static + Fn(VehicleDataType) -> IntoActionsType,
{
    fn on_update(&mut self, data: VehicleDataType) -> Result<(), Error> {
        let action = (self.data_to_action_fn)(data);
        let send_result = self.tx.send(action.into());
        if send_result.is_err() {
            warn!("Error sending vehicle data to the reducer: {:?}", send_result);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_platform_api::vehicle_data::VehicleData;
    use std::sync::mpsc;

    #[derive(Debug, PartialEq)]
    enum TestAction {
        VehicleData(VehicleDataType),
    }

    impl From<VehicleDataType> for TestAction {
        fn from(data: VehicleDataType) -> Self {
            TestAction::VehicleData(data)
        }
    }

    #[test]
    fn test_vehicle_data_listener_new() {
        let (tx, _) = mpsc::channel::<TestAction>();
        let listener = VehicleDataListenerImpl::new(tx, |data| data);
        assert!(listener.is_ok());
    }

    #[test]
    fn test_vehicle_data_listener_on_update() {
        let (tx, rx) = mpsc::channel::<TestAction>();
        let mut listener = VehicleDataListenerImpl::new(tx, |data| data).unwrap();
        let data = VehicleDataType::Bool(VehicleData::new("CruiseControl", true));
        let result = listener.on_update(data.clone());
        assert!(result.is_ok());
        let received_action = rx.try_recv().unwrap();
        assert_eq!(received_action, TestAction::VehicleData(data));
    }

    #[test]
    fn test_vehicle_data_listener_on_update_send_error() {
        let (tx, rx) = mpsc::channel::<TestAction>();
        // Drop the receiver to cause a send error
        drop(rx);
        let mut listener = VehicleDataListenerImpl::new(tx, |data| data).unwrap();
        let data = VehicleDataType::Bool(VehicleData::new("CruiseControl", true));
        // The on_update should still return Ok, but log a warning.
        // We can't check for the warning here, but we can ensure it doesn't panic.
        let result = listener.on_update(data);
        assert!(result.is_ok());
    }
}
