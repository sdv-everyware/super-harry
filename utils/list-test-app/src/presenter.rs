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

use crate::state::State;
use crate::ui_model::{TelltaleListItem, UiModel};
use customizations::render_customizations::{DisplayState, List};
use harry::presentation::Presenter;

/// Presents the state on the UIModel.
pub struct UiModelPresenter {}

impl Presenter<State, UiModel> for UiModelPresenter {
    #[tracing::instrument]
    fn present(model: &mut UiModel, state: &State) {
        model.list1 = List::new(
            state.list1().iter().rev().map(|telltale| TelltaleListItem::new(*telltale)).collect(),
        );

        model.list2 = List::new(
            state.list2().iter().map(|telltale| TelltaleListItem::new(*telltale)).collect(),
        );

        model.list3 = List::new(
            state.list3().iter().map(|telltale| TelltaleListItem::new(*telltale)).collect(),
        );

        model.list4 = List::new(
            state.list4().iter().rev().map(|telltale| TelltaleListItem::new(*telltale)).collect(),
        );

        model.list5 = List::new(
            state.list5().iter().map(|telltale| TelltaleListItem::new(*telltale)).collect(),
        );

        model.list6 = List::new(
            state.list6().iter().map(|telltale| TelltaleListItem::new(*telltale)).collect(),
        );

        model.available_list = List::new(
            state
                .available_telltales()
                .iter()
                .rev()
                .map(|telltale| TelltaleListItem::new(*telltale))
                .collect(),
        );

        model.add_button1_visible = state.add1_enabled();
        model.add_button2_visible = state.add2_enabled();
        model.add_button3_visible = state.add3_enabled();
        model.add_button4_visible = state.add4_enabled();
        model.add_button5_visible = state.add5_enabled();
        model.add_button6_visible = state.add6_enabled();
        model.gone_view_showed =
            if state.available_len() == 0 { DisplayState::Gone } else { DisplayState::Visible };
    }
}
