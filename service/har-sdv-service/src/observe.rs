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

use crate::common::SUBSCRIBER_RETRY_DELAY_MS;
use crate::HarMessage;
use bundle::SubscriberDescriptors;
use futures::StreamExt;
use log::debug;
use log::info;
use log::warn;
use oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::CurrentGear;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::EngineRpm;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::RangeRemaining;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::VehicleSpeed;
use protobuf::Message;
use sdv::mw::clientlib::subscribe::IntoSubscriberAttributes;
use sdv::mw::Communicate;
use sdv::status::SdvResult;
use sdv::status::SdvStatus;
use sdv::status::SdvStatusCode;
use sdv_mw_rs_com_google_sdv_display_safety_har_sdv_service_bundle as bundle;
use std::fmt::Debug;
use std::pin::Pin;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio::sync::mpsc::Sender;
use tokio::task::JoinSet;
use tokio::time::{sleep, Duration};
use tokio_util::sync::CancellationToken;

type Variant<T> = sdv::mw::clientlib::SubscriberDescriptor<T>;

/// Starts monitoring the given unit variants and sends the message after conversion.
/// - `comms`: The Communicate object to use.
/// - `har_tx`: The channel to send data to.
/// - `cancellation_token`: A token that can be stored and used by tasks.
pub async fn start_monitoring_all_data(
    comms: Arc<dyn Communicate>,
    har_tx: mpsc::Sender<HarMessage>,
    cancellation_token: CancellationToken,
) -> Result<JoinSet<()>, SdvStatus> {
    let mut subscriptions = JoinSet::new();
    let retry_delay = Duration::from_millis(SUBSCRIBER_RETRY_DELAY_MS);

    // Start monitoring gear and convert them to HarMessage
    let current_gear_variants: &[&Variant<CurrentGear>] =
        &[SubscriberDescriptors::<CurrentGear>::CURRENT_GEAR];

    start_monitoring_units(
        retry_delay,
        comms.clone(),
        current_gear_variants,
        &mut subscriptions,
        &|in_message: CurrentGear, variant| {
            HarMessage::CurrentGear(gear_to_string(variant), in_message.gear.unwrap())
        },
        har_tx.clone(),
        cancellation_token.clone(),
    )
    .await?;

    // Start monitoring tell tales and convert them to HarMessage
    start_monitoring_units(
        retry_delay,
        comms.clone(),
        SubscriberDescriptors::<TellTaleStatus>::ALL_VARIANTS,
        &mut subscriptions,
        &|in_message: TellTaleStatus, variant| {
            HarMessage::TellTaleStatus(telltale_status_to_string(variant), in_message.alert)
        },
        har_tx.clone(),
        cancellation_token.clone(),
    )
    .await?;

    // Start monitoring tire pressure and convert them to HarMessage
    start_monitoring_units(
        retry_delay,
        comms.clone(),
        SubscriberDescriptors::<TirePressure>::ALL_VARIANTS,
        &mut subscriptions,
        &|in_message: TirePressure, variant| {
            HarMessage::TirePressure(tire_pressure_to_string(variant), in_message.pressure)
        },
        har_tx.clone(),
        cancellation_token.clone(),
    )
    .await?;

    // Start monitoring vehicle speed and convert them to HarMessage

    let vehicle_speed_variants: &[&Variant<VehicleSpeed>] = &[
        SubscriberDescriptors::<VehicleSpeed>::VEHICLE_SPEED,
        SubscriberDescriptors::<VehicleSpeed>::MAX_SPEED,
        SubscriberDescriptors::<VehicleSpeed>::SPEEDLIMIT,
    ];

    start_monitoring_units(
        retry_delay,
        comms.clone(),
        vehicle_speed_variants,
        &mut subscriptions,
        &|in_message: VehicleSpeed, variant| {
            HarMessage::VehicleSpeed(
                vehicle_speed_to_string(variant),
                in_message.speed as _,
                in_message.precise_speed,
            )
        },
        har_tx.clone(),
        cancellation_token.clone(),
    )
    .await?;

    // Start monitoring engine RPM and convert them to HarMessage
    start_monitoring_units(
        retry_delay,
        comms.clone(),
        SubscriberDescriptors::<EngineRpm>::ALL_VARIANTS,
        &mut subscriptions,
        &|in_message: EngineRpm, variant| {
            HarMessage::EngineRpm(engine_rpm_to_string(variant), in_message.rpm)
        },
        har_tx.clone(),
        cancellation_token.clone(),
    )
    .await?;

    // Start monitoring range remaining and convert them to HarMessage
    start_monitoring_units(
        retry_delay,
        comms.clone(),
        SubscriberDescriptors::<RangeRemaining>::ALL_VARIANTS,
        &mut subscriptions,
        &|in_message: RangeRemaining, variant| {
            let miles = in_message.remaining_range / 1609.344;
            HarMessage::RangeRemaining(range_remaining_to_string(variant), miles)
        },
        har_tx.clone(),
        cancellation_token.clone(),
    )
    .await?;

    Ok(subscriptions)
}

/// Starts monitoring the given unit variants and sends the message after conversion.
/// - `retry_delay`: The duration to wait between retries.
/// - `monitor`: The SDV Client to use.
/// - `variants`: The Unit Variants to monitor.
/// - `subscriptions`: The `JoinSet`` to run the tasks.
/// - `message_converter`: Converts from SDV Data to the sender type
/// - `message_sender`: The sender for messages.
/// - `cancellation_token`: A token that can be stored and used by tasks.
pub async fn start_monitoring_units<
    MessageType: Message + Debug,
    OutMessageType: Debug + Send + 'static,
>(
    retry_delay: Duration,
    comms: Arc<dyn Communicate>,
    variants: &'static [&Variant<MessageType>],
    subscriptions: &mut JoinSet<()>,
    message_converter: &'static (impl Fn(MessageType, &Variant<MessageType>) -> OutMessageType
                  + Send
                  + Sync),
    message_sender: Sender<OutMessageType>,
    cancellation_token: CancellationToken,
) -> Result<(), SdvStatus> {
    for variant in variants {
        info!("Starting to monitor variant: {variant:?}");
        start_monitoring_unit(
            comms.clone(),
            variant,
            subscriptions,
            retry_delay,
            message_converter,
            message_sender.clone(),
            cancellation_token.clone(),
        )
        .await?;
    }
    Ok(())
}

/// Starts monitoring the given unit and sends the message after conversion.
/// - `comms`: The Communicate object to use.
/// - `variant`: The Unit Variant to monitor.
/// - `subscriptions`: The `JoinSet`` to run the tasks.
/// - `retry_delay`: The duration to wait between retries.
/// - `message_converter`: Converts from SDV Data to the sender type
/// - `message_sender`: The sender for messages.
/// - `cancellation_token`: A token that can be stored and used by tasks.
async fn start_monitoring_unit<
    MessageType: Message + Debug,
    OutMessageType: Debug + Send + 'static,
>(
    comms: Arc<dyn Communicate>,
    variant: &'static Variant<MessageType>,
    subscriptions: &mut JoinSet<()>,
    retry_delay: Duration,
    message_converter: &'static (impl Fn(MessageType, &Variant<MessageType>) -> OutMessageType
                  + Send
                  + Sync),
    message_sender: Sender<OutMessageType>,
    cancellation_token: CancellationToken,
) -> Result<(), SdvStatus> {
    let options = sdv::mw::SubscribeOptions::default();
    loop {
        let observer = sdv::mw::clientlib::create_observer(comms.as_ref(), variant, &options).await;
        if observer.is_ok() {
            subscriptions.spawn(monitor_observer(
                observer?,
                message_converter,
                variant,
                message_sender.clone(),
                cancellation_token.clone(),
            ));
            return Ok(());
        } else {
            warn!("Failed to start observer for {variant:?}");
            sleep(retry_delay).await;
        }
    }
}

async fn monitor_observer<MessageType: Message + Debug, OutMessageType: Debug>(
    mut subscription: Pin<
        Box<dyn futures::stream::Stream<Item = SdvResult<Vec<MessageType>>> + Send>,
    >,
    message_converter: &'static (impl Fn(MessageType, &Variant<MessageType>) -> OutMessageType
                  + Send
                  + Sync),
    variant: &'static Variant<MessageType>,
    message_sender: Sender<OutMessageType>,
    cancellation_token: CancellationToken,
) {
    info!("Observing changes for {:?}", std::any::type_name::<MessageType>());
    loop {
        tokio::select! {
            messages = subscription.next() => {
                if let Some(Ok(messages)) = messages {
                    debug!("Received message list: {messages:?}");
                    for message in messages {
                        if let Err(_err) =
                            message_sender.send(message_converter(message, variant)).await
                        {
                            warn!("Error sending message to GRPC Proxy.");
                        }
                    }
                } else {
                    warn!("Received error: {messages:?}. Not delivering this message.");
                }
            },
            () = cancellation_token.cancelled() => {
                info!("Monitoring stopped: {:?}", SdvStatus::new(SdvStatusCode::Cancelled));
                return;
            },
        };
    }
}

fn get_topic_name<Proto: protobuf::Message>(descriptor: &Variant<Proto>) -> String {
    descriptor.to_attributes().expect("Failed to get attributes").1
}

fn vehicle_speed_to_string(variant: &Variant<VehicleSpeed>) -> String {
    format!("VehicleSpeed.{}", get_topic_name(variant).to_uppercase().replace("-", "_"))
}

fn telltale_status_to_string(variant: &Variant<TellTaleStatus>) -> String {
    format!("TellTaleStatus.{}", get_topic_name(variant).to_uppercase().replace("-", "_"))
}

fn tire_pressure_to_string(variant: &Variant<TirePressure>) -> String {
    format!("TirePressure.{}", get_topic_name(variant).to_uppercase().replace("-", "_"))
}

fn engine_rpm_to_string(variant: &Variant<EngineRpm>) -> String {
    format!("EngineRpm.{}", get_topic_name(variant).to_uppercase().replace("-", "_"))
}

fn gear_to_string(variant: &Variant<CurrentGear>) -> String {
    format!("CurrentGear.{}", get_topic_name(variant).to_uppercase().replace("-", "_"))
}

fn range_remaining_to_string(variant: &Variant<RangeRemaining>) -> String {
    format!("RangeRemaining.{}", get_topic_name(variant).to_uppercase().replace("-", "_"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vehicle_speed_to_string() {
        assert_eq!(
            vehicle_speed_to_string(SubscriberDescriptors::<VehicleSpeed>::VEHICLE_SPEED),
            "VehicleSpeed.VEHICLE_SPEED"
        );
        assert_eq!(
            vehicle_speed_to_string(SubscriberDescriptors::<VehicleSpeed>::MAX_SPEED),
            "VehicleSpeed.MAX_SPEED"
        );
        assert_eq!(
            vehicle_speed_to_string(SubscriberDescriptors::<VehicleSpeed>::SPEEDLIMIT),
            "VehicleSpeed.SPEEDLIMIT"
        );
    }

    #[test]
    fn test_telltale_status_to_string() {
        assert_eq!(
            telltale_status_to_string(SubscriberDescriptors::<TellTaleStatus>::OIL_PRESSURE),
            "TellTaleStatus.OIL_PRESSURE"
        );
        assert_eq!(
            telltale_status_to_string(SubscriberDescriptors::<TellTaleStatus>::ENGINE_TEMP),
            "TellTaleStatus.ENGINE_TEMP"
        );
    }

    #[test]
    fn test_tire_pressure_to_string() {
        assert_eq!(
            tire_pressure_to_string(SubscriberDescriptors::<TirePressure>::FRONT_LEFT),
            "TirePressure.FRONT_LEFT"
        );
    }

    #[test]
    fn test_engine_rpm_to_string() {
        assert_eq!(
            engine_rpm_to_string(SubscriberDescriptors::<EngineRpm>::ENGINE_RPM),
            "EngineRpm.ENGINE_RPM"
        );
    }

    #[test]
    fn test_gear_to_string() {
        assert_eq!(
            gear_to_string(SubscriberDescriptors::<CurrentGear>::CURRENT_GEAR),
            "CurrentGear.CURRENT_GEAR"
        );
    }
}
