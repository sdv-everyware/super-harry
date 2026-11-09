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

use crate::adas_models::CarVizObjectType;

pub const CAR: CarVizObjectType =
    CarVizObjectType { index: 0, width: 2.2, height: 1.8, length: 5.1, opacity: 1.0 };

pub const TRUCK: CarVizObjectType =
    CarVizObjectType { index: 0, width: 2.3, height: 3.0, length: 5.8, opacity: 1.0 };

pub const ROAD_MARKING: CarVizObjectType =
    CarVizObjectType { index: 0, width: 0.0, height: 0.0, length: 0.0, opacity: 1.0 };
