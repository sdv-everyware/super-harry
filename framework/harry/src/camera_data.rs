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
use std::sync::{Arc, Mutex};

use har_platform_api::camera::{
    CameraStreamEvent, FrameBufferEventDesc, ICameraDevice, ICameraStreamListener,
};
use har_platform_api::error::Error;
use har_platform_api::looper::ResourceManagerClient;
use har_types::resources::RawImageData;

/// Provide asynchronous camera data updates to client via a channel.
pub struct CameraStreamListenerImpl<ActionsType, IntoActionsType, DataToActionFn>
where
    ActionsType: Send + 'static,
    IntoActionsType: 'static + Into<ActionsType>,
    DataToActionFn: 'static + Fn(FrameBufferEventDesc) -> IntoActionsType + Send,
{
    device: Arc<Mutex<dyn ICameraDevice + Send>>,
    //rx: Receiver<CameraStreamEvent>,
    tx: Sender<ActionsType>,
    data_to_action_fn: DataToActionFn,
    resource_manager_client: ResourceManagerClient,
}

impl<ActionsType, IntoActionsType, DataToActionFn>
    CameraStreamListenerImpl<ActionsType, IntoActionsType, DataToActionFn>
where
    ActionsType: Send + 'static,
    IntoActionsType: 'static + Into<ActionsType>,
    DataToActionFn: 'static + Fn(FrameBufferEventDesc) -> IntoActionsType + Send,
{
    /// Create a new camera stream listener.
    pub fn new(
        device: Arc<Mutex<dyn ICameraDevice + Send>>,
        tx: Sender<ActionsType>,
        data_to_action_fn: DataToActionFn,
        resource_manager_client: ResourceManagerClient,
    ) -> Result<CameraStreamListenerImpl<ActionsType, IntoActionsType, DataToActionFn>, Error> {
        Ok(CameraStreamListenerImpl { device, tx, data_to_action_fn, resource_manager_client })
    }
}

impl<ActionsType, IntoActionsType, DataToActionFn> ICameraStreamListener
    for CameraStreamListenerImpl<ActionsType, IntoActionsType, DataToActionFn>
where
    ActionsType: Send + 'static,
    IntoActionsType: 'static + Into<ActionsType>,
    DataToActionFn: 'static + Fn(FrameBufferEventDesc) -> IntoActionsType + Send,
{
    fn on_event(&mut self, event: CameraStreamEvent) -> Result<(), Error> {
        // Simply forward event to the client.
        match event {
            CameraStreamEvent::NewFrameBuffer(desc) => {
                let action = (self.data_to_action_fn)(desc.clone());
                let data_vec = desc.data.read().to_owned();
                if let Err(err) = self.resource_manager_client.update(
                    desc.resource_token,
                    RawImageData::new(data_vec, desc.width as _, desc.height as _),
                ) {
                    log::warn!("Error sending camera frame buffer to resource manager: {err:?}");
                }
                self.tx.send(action.into())?;

                // Temporarily, we return a frame buffer immediately to the device.
                if let Ok(mut device) = self.device.lock() {
                    device.done_with_frame(desc);
                };
            }

            // TODO(changyeon): Handle other events.
            CameraStreamEvent::StreamHang(_) => {}
            CameraStreamEvent::StreamStarted(_) => {}
            CameraStreamEvent::StreamStopped(_) => {}
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_platform_api::camera::{
        CameraDescriptor, CameraParameter, CameraParameterRange, CameraStreamConfiguration,
        CameraStreamEventDesc, ICameraDevice,
    };
    use har_platform_api::looper::{create_resource_manager_client, LooperMessage};
    use har_types::resources::ResourceToken;
    use std::sync::mpsc;

    #[derive(Debug, Clone, PartialEq)]
    enum TestAction {
        Frame(FrameBufferEventDesc),
    }

    struct MockCameraDevice(ResourceToken);
    impl ICameraDevice for MockCameraDevice {
        fn start(
            &mut self,
            _configuration: &CameraStreamConfiguration,
            _listener: Arc<Mutex<dyn ICameraStreamListener + Send>>,
        ) -> Result<CameraStreamConfiguration, Error> {
            unimplemented!()
        }
        fn stop(&mut self) {
            unimplemented!()
        }
        fn get_descriptor(&mut self) -> Result<CameraDescriptor, Error> {
            unimplemented!()
        }
        fn done_with_frame(&mut self, _buffer: FrameBufferEventDesc) {}
        fn get_parameter_list(&self) -> Result<Vec<CameraParameter>, Error> {
            unimplemented!()
        }
        fn set_int_parameter(&mut self, _id: &CameraParameter, _value: i32) -> Result<i32, Error> {
            unimplemented!()
        }
        fn set_custom_parameter(
            &mut self,
            _value: har_platform_api::vehicle_data::VehicleDataType,
        ) -> Result<har_platform_api::vehicle_data::VehicleDataType, Error> {
            unimplemented!()
        }
        fn get_int_parameter(&self, _id: &CameraParameter) -> Result<i32, Error> {
            unimplemented!()
        }
        fn get_custom_parameter(
            &self,
            _id: &str,
        ) -> Result<har_platform_api::vehicle_data::VehicleDataType, Error> {
            unimplemented!()
        }
        fn get_int_parameter_range(
            &self,
            _id: &CameraParameter,
        ) -> Result<&CameraParameterRange, Error> {
            unimplemented!()
        }
        fn get_characteristics(
            &self,
        ) -> Result<&Vec<har_platform_api::camera::CameraCharacteristics>, Error> {
            unimplemented!()
        }

        fn get_resource_token(&self) -> ResourceToken {
            self.0
        }
    }

    #[test]
    fn test_camera_stream_listener() {
        let (tx, rx) = mpsc::channel::<TestAction>();
        let resource_token = ResourceToken::new(0, 0);
        let device = Arc::new(Mutex::new(MockCameraDevice(resource_token)));
        let (looper_tx, _looper_rx) = mpsc::channel::<LooperMessage>();
        let resource_manager_client = create_resource_manager_client(looper_tx);

        let mut listener =
            CameraStreamListenerImpl::new(device, tx, TestAction::Frame, resource_manager_client)
                .unwrap();

        let desc = FrameBufferEventDesc {
            buffer_id: 0,
            width: 0,
            height: 0,
            stride: 0,
            format: har_platform_api::camera::CameraColorFormat::RGBA32,
            timestamp: har_platform_api::camera::FrameBufferTimestamp { nsec: 0 },
            data: har_platform_api::camera::FrameBufferShared::new(&Arc::new(
                std::sync::RwLock::new(vec![]),
            )),
            resource_token,
            metadata: None,
        };
        listener.on_event(CameraStreamEvent::NewFrameBuffer(desc.clone())).unwrap();

        let received_action = rx.recv().unwrap();
        let TestAction::Frame(received_desc) = received_action;
        assert_eq!(received_desc, desc);
    }

    #[test]
    fn test_camera_stream_listener_other_events() {
        let (tx, rx) = mpsc::channel::<TestAction>();
        let resource_token = ResourceToken::new(0, 0);
        let device = Arc::new(Mutex::new(MockCameraDevice(resource_token)));
        let (looper_tx, _looper_rx) = mpsc::channel::<LooperMessage>();
        let resource_manager_client = create_resource_manager_client(looper_tx);

        let mut listener =
            CameraStreamListenerImpl::new(device, tx, TestAction::Frame, resource_manager_client)
                .unwrap();

        let event_desc = CameraStreamEventDesc { data: None };

        // These events should be handled gracefully without sending an action.
        listener.on_event(CameraStreamEvent::StreamHang(event_desc.clone())).unwrap();
        listener.on_event(CameraStreamEvent::StreamStarted(event_desc.clone())).unwrap();
        listener.on_event(CameraStreamEvent::StreamStopped(event_desc.clone())).unwrap();

        // Ensure no actions were sent.
        assert!(rx.try_recv().is_err());
    }
}
