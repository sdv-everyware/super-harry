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

use crate::state::{Gear, Scene, State};
use crate::ui_model::{Background, ExampleListItem, GearView, ListItemType, Screen, UiModel};
use harry::presentation::Presenter;

/// Presents the state on the UIModel.
pub struct UiModelPresenter {}

impl Presenter<State, UiModel> for UiModelPresenter {
    #[tracing::instrument]
    fn present(model: &mut UiModel, state: &State) {
        let scene = state.current_scene().value().unwrap_or(Scene::BeforeWelcome);
        model.set_current_screen(match scene {
            Scene::Closed => Screen::Closed,
            Scene::BeforeWelcome => Screen::BeforeWelcome,
            Scene::Open => Screen::Open,
            Scene::Focus => Screen::CenterAll,
        });

        model.set_prnd(if let Scene::Open = scene {
            match state.gear() {
                Gear::P => GearView::P,
                Gear::R => GearView::R,
                Gear::N => GearView::N,
                Gear::D => GearView::D,
            }
        } else {
            GearView::Closed
        });

        // Link the displayed image to the gear selector for simplicity.
        model.set_custom_image(match state.gear() {
            Gear::P => model.get_image("map.svg"),
            Gear::R => model.get_image("location_on.png"),
            Gear::N => model.get_image("handyman.png"),
            Gear::D => model.get_image("gas_station.png"),
        });

        model.my_list = match scene {
            Scene::BeforeWelcome => vec![],
            Scene::Closed => vec![
                ExampleListItem::new("item_e", ListItemType::One, "E"),
                ExampleListItem::new("item_a", ListItemType::One, "A"),
                ExampleListItem::new("item_c", ListItemType::Two { round: true }, "C"),
                ExampleListItem::new("item_f", ListItemType::Two { round: false }, "F"),
                ExampleListItem::new("item_d", ListItemType::One, "D"),
            ],
            Scene::Open => vec![
                ExampleListItem::new("item_a", ListItemType::One, "A"),
                ExampleListItem::new("item_c", ListItemType::Two { round: true }, "C"),
                ExampleListItem::new("item_e", ListItemType::One, "E"),
                ExampleListItem::new("item_f", ListItemType::Two { round: false }, "F"),
            ],
            Scene::Focus => vec![
                ExampleListItem::new("item_d", ListItemType::One, "D"),
                ExampleListItem::new("item_e", ListItemType::One, "E"),
                ExampleListItem::new("item_a", ListItemType::One, "A"),
                ExampleListItem::new("item_c", ListItemType::Two { round: true }, "C"),
                ExampleListItem::new("item_f", ListItemType::Two { round: false }, "F"),
            ],
        }
        .into();

        // Always visible.. for now.
        model.set_background_overlay(Background::Visible)
    }
}
