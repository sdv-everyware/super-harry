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

use core::time::Duration;
use harry_control_api::vehicle_data::{
    CurrentGear, CurrentGearTopic, EngineRpm, EngineRpmTopic, Gear, Location, PublishCurrentGear,
    PublishEngineRpm, PublishTelltaleStatus, PublishTirePressure, PublishVehicleDataRequest,
    PublishVehicleSpeed, TellTaleStatus, Telltale, TirePressure, VehicleSpeed, VehicleSpeedTopic,
};
use harry_control_api::VehicleDataCallback;
use log::info;
use log::trace;
use log::warn;
use std::fmt::Debug;

// The maximum amount of messages per second for a single unit.
const MAX_UPDATE_FREQUENCY_HZ: f32 = 50.0;

// TODO: Find a way to get these from the GRPC obj.
const TALLTALE_TOPIC_VALUES: &[Telltale] = &[
    Telltale::OilPressure,
    Telltale::EngineTemp,
    Telltale::CheckEngine,
    Telltale::ChargingFailure,
    Telltale::SeatbeltDriver,
    Telltale::SeatbeltPassenger,
    Telltale::LowTirePressure,
    Telltale::Airbag,
    Telltale::Abs,
    Telltale::Brake,
    Telltale::Traction,
    Telltale::FogLights,
    Telltale::ParkLights,
    Telltale::Hibeam,
    Telltale::Lowbeam,
    Telltale::TurnSignalLeft,
    Telltale::TurnSignalRight,
    Telltale::Adas,
    Telltale::MaxSpeedDisplayed,
    Telltale::SpeedLimitDisplayed,
    Telltale::EmergencyLight,
];

pub enum Task {
    ChangeSpeed(ChangeSpeed),
    SetTelltale(SetTelltale),
    SetAllTelltales(bool),
    SetTirePressure(SetTirePressure),
    SetGear(SetGear),
    SetEngineRpm(SetEngineRpm),
    ChangeRpm(ChangeRpm),
    ChangeSpeedAndRpm(ChangeSpeedAndRpm),
    Delay(Duration),
}

impl Task {
    pub fn change_speed(topic: VehicleSpeedTopic, from: i32, to: i32, duration: Duration) -> Self {
        Task::ChangeSpeed(ChangeSpeed { topic, from, to, duration })
    }

    pub fn set_telltale_alert(topic: Telltale, alert: bool) -> Self {
        Task::SetTelltale(SetTelltale { topic, alert })
    }

    pub fn set_all_telltales_alert(alert: bool) -> Self {
        Task::SetAllTelltales(alert)
    }

    pub fn set_tire_pressure(topic: Location, pressure: i32) -> Self {
        Task::SetTirePressure(SetTirePressure { topic, pressure })
    }

    pub fn set_gear(gear: Gear) -> Self {
        Task::SetGear(SetGear { gear })
    }

    pub fn set_engine_rpm(rpm: u32) -> Self {
        Task::SetEngineRpm(SetEngineRpm { rpm })
    }

    pub fn change_rpm(from: u32, to: u32, duration: Duration) -> Self {
        Task::ChangeRpm(ChangeRpm { from, to, duration })
    }

    pub fn change_speed_and_rpm(
        speed_topic: VehicleSpeedTopic,
        speed_from: i32,
        speed_to: i32,
        rpm_from: u32,
        rpm_to: u32,
        duration: Duration,
    ) -> Self {
        Task::ChangeSpeedAndRpm(ChangeSpeedAndRpm {
            speed_topic,
            speed_from,
            speed_to,
            rpm_from,
            rpm_to,
            duration,
        })
    }

    pub fn delay(duration: Duration) -> Self {
        Task::Delay(duration)
    }
}

pub struct ChangeSpeed {
    pub topic: VehicleSpeedTopic,
    pub from: i32,
    pub to: i32,
    pub duration: Duration,
}

pub struct SetTelltale {
    pub topic: Telltale,
    pub alert: bool,
}

pub struct SetTirePressure {
    pub topic: Location,
    pub pressure: i32,
}

pub struct SetGear {
    pub gear: Gear,
}

pub struct SetEngineRpm {
    pub rpm: u32,
}

pub struct ChangeRpm {
    pub from: u32,
    pub to: u32,
    pub duration: Duration,
}

pub struct ChangeSpeedAndRpm {
    pub speed_topic: VehicleSpeedTopic,
    pub speed_from: i32,
    pub speed_to: i32,
    pub rpm_from: u32,
    pub rpm_to: u32,
    pub duration: Duration,
}

pub struct StepsBuilder {
    pub steps: Vec<Task>,
}

impl StepsBuilder {
    pub fn new() -> Self {
        StepsBuilder { steps: Vec::new() }
    }

    pub fn and_then(mut self, task: Task) -> Self {
        self.steps.push(task);
        self
    }

    pub fn build(self) -> Vec<Task> {
        self.steps
    }
}

struct F32Range {
    end: f32,
    step: f32,
    current: f32,
    rev: bool,
}

impl F32Range {
    fn new(start: f32, end: f32, step: f32) -> Self {
        F32Range { end, step, current: start, rev: start > end }
    }
}

impl Iterator for F32Range {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rev {
            // Reverse iteration (decreasing)
            if self.current >= self.end {
                // Use >= for reverse to include the end value if step aligns
                let value = self.current;
                self.current -= self.step;
                // Ensure we don't go below the intended end in reverse
                if self.current < self.end {
                    // If the next step goes past the end, check if the original end should be the last value
                    if value > self.end {
                        Some(value)
                    } else {
                        // We already yielded end or started past it
                        None
                    }
                } else {
                    Some(value)
                }
            } else {
                None // Reached or passed the end point
            }
        } else {
            // Forward iteration (increasing)
            if self.current <= self.end {
                // Use <= for forward to include the end value if step aligns
                let value = self.current;
                self.current += self.step;
                // Ensure we don't go above the intended end in forward
                if self.current > self.end {
                    // If the next step goes past the end, check if the original end should be the last value
                    if value < self.end {
                        Some(value)
                    } else {
                        // We already yielded end or started past it
                        None
                    }
                } else {
                    Some(value)
                }
            } else {
                None // Reached or passed the end point
            }
        }
    }
}

pub async fn play_steps(service: &mut impl VehicleDataCallback, steps: Vec<Task>) {
    for step in steps {
        match step {
            Task::ChangeSpeed(t) => {
                info!("Changing speed from {} to {} in {:?}", t.from, t.to, t.duration);
                let delta = (t.from - t.to).abs();
                if delta == 0 {
                    let message = PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                        topic: t.topic,
                        speed: VehicleSpeed { speed: t.from as u32, precise_speed: t.from as _ },
                    });
                    log_result(&message, service.publish_vehicle_data(message.clone()));
                    continue;
                }
                let wait_duration = t.duration.div_f32(delta as _).div_f32(MAX_UPDATE_FREQUENCY_HZ);

                let range =
                    F32Range::new(t.from as f32, t.to as f32, 1f32 / MAX_UPDATE_FREQUENCY_HZ);

                for speed in range {
                    let message = PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                        topic: t.topic,
                        speed: VehicleSpeed { speed: speed as u32, precise_speed: speed },
                    });
                    log_result(&message, service.publish_vehicle_data(message.clone()));
                    tokio::time::sleep(wait_duration).await;
                }
            }
            Task::SetTelltale(t) => {
                info!("Setting telltale {:?} to {}", t.topic, t.alert);

                let message = PublishVehicleDataRequest::TelltaleStatus(PublishTelltaleStatus {
                    topic: t.topic,
                    status: TellTaleStatus { alert: t.alert },
                });
                log_result(&message, service.publish_vehicle_data(message.clone()));
            }
            Task::SetAllTelltales(alert) => {
                info!("Setting all telltales to {alert:?}");

                for topic in TALLTALE_TOPIC_VALUES.iter() {
                    let message =
                        PublishVehicleDataRequest::TelltaleStatus(PublishTelltaleStatus {
                            topic: *topic,
                            status: TellTaleStatus { alert },
                        });
                    log_result(&message, service.publish_vehicle_data(message.clone()));
                }
            }
            Task::SetTirePressure(t) => {
                info!("Setting tire pressure {:?} to {}", t.topic, t.pressure);

                let message = PublishVehicleDataRequest::TirePressure(PublishTirePressure {
                    topic: t.topic,
                    pressure: TirePressure { pressure: t.pressure as u32 },
                });
                log_result(&message, service.publish_vehicle_data(message.clone()));
            }
            Task::SetGear(t) => {
                info!("Setting gear to {:?} to {:?}", CurrentGearTopic::Gear, t.gear);

                let message = PublishVehicleDataRequest::CurrentGear(PublishCurrentGear {
                    topic: CurrentGearTopic::Gear,
                    gear: CurrentGear { gear: t.gear },
                });
                log_result(&message, service.publish_vehicle_data(message.clone()));
            }
            Task::SetEngineRpm(t) => {
                info!("Setting engine RPM to {}", t.rpm);

                let message = PublishVehicleDataRequest::EngineRpm(PublishEngineRpm {
                    topic: EngineRpmTopic::EngineRpm,
                    rpm: EngineRpm { rpm: t.rpm },
                });
                log_result(&message, service.publish_vehicle_data(message.clone()));
            }
            Task::ChangeRpm(t) => {
                info!(
                    "Changing RPM from {} to {} in {:?} (target ~50Hz)",
                    t.from, t.to, t.duration
                );
                if t.from == t.to {
                    let message = PublishVehicleDataRequest::EngineRpm(PublishEngineRpm {
                        topic: EngineRpmTopic::EngineRpm,
                        rpm: EngineRpm { rpm: t.to },
                    });
                    log_result(&message, service.publish_vehicle_data(message.clone()));
                    continue;
                }

                // Calculate how many discrete sleep intervals (steps) we'll make.
                // .max(1.0) ensures at least one interval, resulting in num_intermediate_steps + 1 messages.
                let num_intermediate_steps =
                    (t.duration.as_secs_f32() * MAX_UPDATE_FREQUENCY_HZ).round().max(1.0) as u32;

                // The duration of each small sleep interval.
                let sleep_per_step = t.duration.div_f32(num_intermediate_steps as f32);

                // How much RPM changes per step interval.
                let rpm_change_per_step =
                    (t.to as f32 - t.from as f32) / (num_intermediate_steps as f32);

                // Loop num_intermediate_steps + 1 times to send all messages including start and end.
                for step_idx in 0..=num_intermediate_steps {
                    let rpm_to_publish = if step_idx == num_intermediate_steps {
                        // Ensure the last message is exactly t.to to avoid float precision issues.
                        t.to
                    } else {
                        // For intermediate steps, calculate based on progress.
                        // For step_idx = 0, this will be t.from.
                        (t.from as f32 + rpm_change_per_step * step_idx as f32).round() as u32
                    };

                    let message = PublishVehicleDataRequest::EngineRpm(PublishEngineRpm {
                        topic: EngineRpmTopic::EngineRpm,
                        rpm: EngineRpm { rpm: rpm_to_publish },
                    });
                    log_result(&message, service.publish_vehicle_data(message.clone()));

                    // Sleep after sending the message, unless it's the very last message.
                    if step_idx < num_intermediate_steps {
                        tokio::time::sleep(sleep_per_step).await;
                    }
                }
            }
            Task::ChangeSpeedAndRpm(t) => {
                info!(
                    "Changing speed from {} to {} and RPM from {} to {} in {:?}",
                    t.speed_from, t.speed_to, t.rpm_from, t.rpm_to, t.duration
                );
                let num_steps = (t.duration.as_secs_f32() * MAX_UPDATE_FREQUENCY_HZ).round() as i32;
                if num_steps == 0 {
                    let speed_message =
                        PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                            topic: t.speed_topic,
                            speed: VehicleSpeed {
                                speed: t.speed_to as u32,
                                precise_speed: t.speed_to as f32,
                            },
                        });
                    log_result(&speed_message, service.publish_vehicle_data(speed_message.clone()));

                    let rpm_message = PublishVehicleDataRequest::EngineRpm(PublishEngineRpm {
                        topic: EngineRpmTopic::EngineRpm,
                        rpm: EngineRpm { rpm: t.rpm_to },
                    });
                    log_result(&rpm_message, service.publish_vehicle_data(rpm_message.clone()));
                    continue;
                }

                let wait_duration = t.duration.div_f32(num_steps as f32);
                let speed_step_size = (t.speed_to as f32 - t.speed_from as f32) / num_steps as f32;
                let rpm_step_size = (t.rpm_to as f32 - t.rpm_from as f32) / num_steps as f32;

                let mut current_speed = t.speed_from as f32;
                let mut current_rpm = t.rpm_from as f32;
                let mut last_published_speed_whole = t.speed_from;
                let mut last_published_rpm_whole = t.rpm_from;

                for i in 0..=num_steps {
                    let mut publish_update = false;
                    let current_speed_whole = current_speed.round() as i32;
                    let current_rpm_whole = current_rpm.round() as u32;

                    if i == num_steps {
                        // Always publish the final state
                        publish_update = true;
                    } else {
                        if current_speed_whole != last_published_speed_whole {
                            publish_update = true;
                        }
                        if current_rpm_whole != last_published_rpm_whole {
                            publish_update = true;
                        }
                    }

                    if publish_update {
                        let speed_message =
                            PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                                topic: t.speed_topic,
                                speed: VehicleSpeed {
                                    speed: current_speed_whole as u32,
                                    precise_speed: current_speed,
                                },
                            });
                        log_result(
                            &speed_message,
                            service.publish_vehicle_data(speed_message.clone()),
                        );
                        last_published_speed_whole = current_speed_whole;

                        let rpm_message = PublishVehicleDataRequest::EngineRpm(PublishEngineRpm {
                            topic: EngineRpmTopic::EngineRpm,
                            rpm: EngineRpm { rpm: current_rpm_whole },
                        });
                        log_result(&rpm_message, service.publish_vehicle_data(rpm_message.clone()));
                        last_published_rpm_whole = current_rpm_whole;
                    }

                    current_speed += speed_step_size;
                    current_rpm += rpm_step_size;
                    if i < num_steps {
                        // Don't sleep after the last step
                        tokio::time::sleep(wait_duration).await;
                    }
                }
            }
            Task::Delay(duration) => {
                info!("Waiting {duration:?}");
                tokio::time::sleep(duration).await;
            }
        }
    }
}

fn log_result<Ok: Debug, Err: Debug, Message: Debug>(message: &Message, result: Result<Ok, Err>) {
    if let Err(err) = result {
        warn!("Error publishing {message:?}: {err:?}");
    } else {
        trace!("Published {message:?}");
    }
}
