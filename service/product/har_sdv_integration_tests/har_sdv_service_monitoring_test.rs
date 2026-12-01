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

//! Tests that verify the units monitoring can start.

#[cfg(test)]
mod tests {
    use bundle::HarSdvServiceBundle as SdvVehicleDataClient;
    use bundle::SubscriberDescriptors;
    use oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure;
    use oem_harry_vehicle_messages_catalog_v1::vehicledata::CurrentGear;
    use oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus;
    use oem_harry_vehicle_messages_catalog_v1::vehicledata::VehicleSpeed;
    use protobuf::Message;
    use sdv::comms::id::ServiceFqin;
    use sdv::comms::ContextRef;
    use sdv::mw::Communicate;
    use sdv::mw::SdvComms;
    use sdv::mw::SubscribeOptions;
    use sdv_mw_rs_com_google_sdv_display_safety_har_sdv_service_bundle as bundle;
    use sdv_status_rs::SdvStatus;
    use std::fmt::Debug;
    use std::sync::Arc;
    use tokio::time::timeout;
    use tokio::time::Duration;

    type Variant<T> = sdv::mw::clientlib::SubscriberDescriptor<T>;

    // Stub, no-op RPC implementation.
    struct StubDriverUiRpc;

    #[allow(non_snake_case)]
    #[async_trait::async_trait]
    impl com_google_sdv_display_safety_driver_ui_service_rpc::Interface for StubDriverUiRpc {}

    #[tokio::test]
    pub async fn test_vehicle_data_publisher_service_bundle_running() {
        // Skip test if harry_app is not started (e.g. on stripped devices)
        if let Ok(Some(val)) =
            rustutils::android::system_properties::read("harplatform.grpc.started")
        {
            if val != "true" {
                println!("Skipping test: harplatform.grpc.started is {val}");
                return;
            }
        } else {
            println!("Skipping test: harplatform.grpc.started property not found");
            return;
        }

        let fqin = ServiceFqin::builder()
            .sdv_vm_name("local-vm")
            .sdv_package_name("com.google.sdv.display_safety")
            .service_bundle_name("MonitoringTest")
            .service_instance_name("default")
            .build()
            .expect("Cannot create FQIN for test.");

        let context = ContextRef::create(fqin);
        let comms = Arc::new(SdvComms { context });

        // DriverUiSdvRpcProxy implements the SDV RPC server trait.
        let driverui_sdv_rpc: Arc<StubDriverUiRpc> = Arc::new(StubDriverUiRpc {});

        let _subscriber_service = SdvVehicleDataClient::builder()
            .set_comms(comms.clone())
            .set_server_driver_ui_service(driverui_sdv_rpc)
            .build()
            .await
            .expect("Error connecting to SDV");

        // call retry_monitor_all with a timeout
        let lookup_timeout = Duration::from_secs(20);
        timeout(lookup_timeout, retry_monitor_all(comms))
            .await
            .expect("Failed to monitor SDV data.");
    }

    #[tokio::test]
    pub async fn test_individual_subscription() {
        // Skip test if harry_app is not started (e.g. on stripped devices)
        if let Ok(Some(val)) =
            rustutils::android::system_properties::read("harplatform.grpc.started")
        {
            if val != "true" {
                println!("Skipping test: harplatform.grpc.started is {val}");
                return;
            }
        } else {
            println!("Skipping test: harplatform.grpc.started property not found");
            return;
        }

        let fqin = ServiceFqin::builder()
            .sdv_vm_name("local-vm")
            .sdv_package_name("com.google.sdv.display_safety")
            .service_bundle_name("MonitoringTestSpeed")
            .service_instance_name("default")
            .build()
            .expect("Cannot create FQIN for test.");

        let context = ContextRef::create(fqin);
        let comms = Arc::new(SdvComms { context });
        // DriverUiSdvRpcProxy implements the SDV RPC server trait.
        let driverui_sdv_rpc: Arc<StubDriverUiRpc> = Arc::new(StubDriverUiRpc {});

        let _subscriber_service = SdvVehicleDataClient::builder()
            .set_comms(comms.clone())
            .set_server_driver_ui_service(driverui_sdv_rpc)
            .build()
            .await
            .expect("Error connecting to SDV");

        // Try specifically monitoring just VehicleSpeed, with retry
        let lookup_timeout = Duration::from_secs(20);
        timeout(lookup_timeout, async {
            while try_start_monitoring(
                comms.clone(),
                SubscriberDescriptors::<VehicleSpeed>::ALL_VARIANTS,
            )
            .await
            .is_err()
            {
                tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;
            }
        })
        .await
        .expect("Failed to monitor VehicleSpeed");
    }

    async fn retry_monitor_all(comms: Arc<dyn Communicate>) {
        while try_monitor_all(comms.clone()).await.is_err() {
            tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;
        }
    }

    async fn try_monitor_all(comms: Arc<dyn Communicate>) -> Result<(), SdvStatus> {
        try_start_monitoring(comms.clone(), SubscriberDescriptors::<CurrentGear>::ALL_VARIANTS)
            .await?;
        try_start_monitoring(comms.clone(), SubscriberDescriptors::<TellTaleStatus>::ALL_VARIANTS)
            .await?;
        try_start_monitoring(comms.clone(), SubscriberDescriptors::<TirePressure>::ALL_VARIANTS)
            .await?;
        try_start_monitoring(comms.clone(), SubscriberDescriptors::<VehicleSpeed>::ALL_VARIANTS)
            .await?;
        Ok(())
    }

    async fn try_start_monitoring<MessageType: Message + Debug>(
        comms: Arc<dyn Communicate>,
        variants: &'static [&'static Variant<MessageType>],
    ) -> Result<(), SdvStatus> {
        let options = SubscribeOptions::default();
        let mut last_err = None;
        for variant in variants {
            match sdv::mw::clientlib::create_observer(comms.as_ref(), *variant, &options).await {
                Ok(_) => return Ok(()),
                Err(e) => last_err = Some(e),
            }
        }
        if let Some(e) = last_err {
            Err(e)
        } else {
            Ok(())
        }
    }
}
