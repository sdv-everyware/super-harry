#![allow(dead_code)]
#![allow(missing_docs)]
use crate::state::actions::{CustomActions, HvacAction};
use crate::ui::customizers::DefaultMeterCustomizer;
use customizations::render_customizations::NodePositionOverride;
use customizations::AnimationOverride;
use derive_customizations::{DesignDocument, IntoVariantCustomizer};

use crate::ui::model::ErrorDisplay;
use har_platform_api::user_input::tap::TapAction;
use har_platform_api::user_input::TouchEvent;
use har_platform_api::user_input::{RawInputEventType, UserInputEvent};

#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum IviStageVariant {
    #[default]
    #[DesignVariant(variant = "Stage=Booting")]
    Booting,
    #[DesignVariant(variant = "Stage=Running")]
    Running,
    #[DesignVariant(variant = "Stage=Off")]
    Off,
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer, PartialEq)]
pub enum IviWelcomeUiVariant {
    /// Default state
    #[default]
    #[DesignVariant(variant = "#heartbeat=off, #debug=off")]
    Default,
    /// Heartbeat active, Debug inactive
    #[DesignVariant(variant = "#heartbeat=on, #debug=off")]
    HeartbeatOnly,
    /// Heartbeat inactive, Debug active
    #[DesignVariant(variant = "#heartbeat=off, #debug=on")]
    DebugOnly,
    /// Both active
    #[DesignVariant(variant = "#heartbeat=on, #debug=on")]
    AllActive,
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer, PartialEq)]
pub enum HeartbeatIndicatorVariant {
    #[default]
    #[DesignVariant(variant = "#heartbeat=off")]
    Off,
    #[DesignVariant(variant = "#heartbeat=on")]
    On,
    #[DesignVariant(variant = "#heartbeat=received")]
    Received,
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer, PartialEq)]
pub enum DotsSequenceVariant {
    #[default]
    #[DesignVariant(variant = "state=state1")]
    State1,
    #[DesignVariant(variant = "state=state2")]
    State2,
    #[DesignVariant(variant = "state=state3")]
    State3,
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer, PartialEq)]
pub enum DebugPanelTab {
    #[default]
    #[DesignVariant(variant = "tab=theme")]
    Theme,
    #[DesignVariant(variant = "tab=safety-monitor")]
    SafetyMonitor,
}
#[derive(DesignDocument, Clone, Debug, Default)]
pub struct IviStage {
    pub customizers: IviStageCustomizers,

    #[Design(node = "#HAR-stage-display-ivi", customizer = "DefaultSizeOverrideCustomizer")]
    pub resize_ivi_stage: Option<NodeSizeOverride>,

    #[Design(node = "#Welcome-ui")]
    pub welcome_ui: IviWelcomeUiVariant,

    #[Design(node = "#debug-controls-speed-container", interactive)]
    pub debug_controls_speed_container: (),

    #[Design(node = "#debug-controls-speed-progress", customizer = "DefaultMeterCustomizer")]
    pub debug_controls_speed_progress: f32,

    #[Design(
        node = "#debug-controls-speed-knob",
        customizer = "DefaultPositionOverrideCustomizer"
    )]
    pub debug_controls_speed_knob: Option<NodePositionOverride>,

    #[Design(node = "#debug-controls-speed-value")]
    pub debug_controls_speed_value: String,

    #[Design(node = "#debug-controls-close", interactive)]
    pub debug_close_btn: (),

    #[Design(node = "#debug-ui-theme-light-toggle", interactive)]
    pub theme_light_btn: ToggleButton,

    #[Design(node = "#debug-ignore-vehicle-data", interactive)]
    pub ignore_vehicle_data_btn: ToggleButton,

    #[Design(node = "#debug-enable-heartbeat", interactive)]
    pub always_heartbeat_btn: ToggleButton,

    #[Design(node = "#heartbeat")]
    pub heartbeat_text: String,

    #[Design(node = "#debug-ignore-show-sm-outlines", interactive)]
    pub debug_ignore_show_sm_outlines_btn: ToggleButton,

    #[Design(node = "#debug-enable-debug-mode", interactive)]
    pub debug_enable_debug_mode_btn: ToggleButton,
    #[Design(node = "#debug-ui-theme-dark-toggle", interactive)]
    pub theme_dark_btn: ToggleButton,

    #[Design(node = "#debug-controls-tab-theme", interactive)]
    pub debug_tab_theme_btn: ToggleButton,

    #[Design(node = "#debug-controls-tab-sm", interactive)]
    pub debug_tab_sm_btn: ToggleButton,

    #[Design(node = "#Debug-panel-ui")]
    pub debug_panel_tab: DebugPanelTab,

    #[Design(node = "#debug-controls-telltales-1", interactive)]
    pub debug_telltales_temp_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-2", interactive)]
    pub debug_telltales_doors_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-3", interactive)]
    pub debug_telltales_lowbeam_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-4", interactive)]
    pub debug_telltales_hibeam_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-5", interactive)]
    pub debug_telltales_fog_lights_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-6", interactive)]
    pub debug_telltales_park_lights_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-7", interactive)]
    pub debug_telltales_traction_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-8", interactive)]
    pub debug_telltales_left_blinker_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-9", interactive)]
    pub debug_telltales_right_blinker_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-10", interactive)]
    pub debug_telltales_brake_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-11", interactive)]
    pub debug_telltales_abs_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-12", interactive)]
    pub debug_telltales_low_pressure_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-13", interactive)]
    pub debug_telltales_airbag_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-14", interactive)]
    pub debug_telltales_trunk_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-15", interactive)]
    pub debug_telltales_no_seatbelt_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-16", interactive)]
    pub debug_telltales_battery_btn: ToggleButton,

    #[Design(node = "#debug-controls-telltales-17", interactive)]
    pub debug_telltales_range_btn: ToggleButton,

    #[Design(node = "#debug-component-variant-compact", interactive)]
    pub var_compact_btn: ToggleButton,

    #[Design(node = "#debug-component-variant-thin", interactive)]
    pub var_thin_btn: ToggleButton,

    #[Design(node = "#debug-component-variant-modern", interactive)]
    pub var_modern_btn: ToggleButton,

    #[Design(node = "#debug-component-variant-retro", interactive)]
    pub var_retro_btn: ToggleButton,

    #[Design(node = "#debug-component-variant-retroadas", interactive)]
    pub var_retroadas_btn: ToggleButton,

    #[Design(node = "#debug-component-variant-modernadas", interactive)]
    pub var_modernadas_btn: ToggleButton,

    #[Design(node = "#debug-component-variant-p", interactive)]
    pub prnd_p_btn: ToggleButton,

    #[Design(node = "#debug-component-variant-r", interactive)]
    pub prnd_r_btn: ToggleButton,

    #[Design(node = "#debug-component-variant-n", interactive)]
    pub prnd_n_btn: ToggleButton,

    #[Design(node = "#debug-component-variant-d", interactive)]
    pub prnd_d_btn: ToggleButton,

    #[Design(node = "#heartbeat-indicator", interactive)]
    pub heartbeat_indicator: HeartbeatIndicatorVariant,

    #[Design(node = "DotsSequence")]
    pub dots_sequence: DotsSequenceVariant,

    #[Design(node = "ErrorDisplay")]
    pub error_display: ErrorDisplay,

    #[Design(nested = true)]
    pub hvac_control: HvacControl,
}

impl IviStage {
    /// Returns the canonical telltale name (e.g., "telltale/brake") for a given debug telltale node ID.
    pub fn telltale_name_from_node_id(node_id: &str) -> Option<&'static str> {
        match node_id {
            Self::NODE_ID_DEBUG_TELLTALES_LOWBEAM_BTN => Some("telltale/low-beam"),
            Self::NODE_ID_DEBUG_TELLTALES_NO_SEATBELT_BTN => Some("telltale/no-seatbelt"),
            Self::NODE_ID_DEBUG_TELLTALES_LOW_PRESSURE_BTN => Some("telltale/low-tire-pressure"),
            Self::NODE_ID_DEBUG_TELLTALES_AIRBAG_BTN => Some("telltale/airbag"),
            Self::NODE_ID_DEBUG_TELLTALES_ABS_BTN => Some("telltale/abs"),
            Self::NODE_ID_DEBUG_TELLTALES_BRAKE_BTN => Some("telltale/brake"),
            Self::NODE_ID_DEBUG_TELLTALES_TRACTION_BTN => Some("telltale/traction"),
            Self::NODE_ID_DEBUG_TELLTALES_FOG_LIGHTS_BTN => Some("telltale/fog-lights"),
            Self::NODE_ID_DEBUG_TELLTALES_PARK_LIGHTS_BTN => Some("telltale/park-lights"),
            Self::NODE_ID_DEBUG_TELLTALES_HIBEAM_BTN => Some("telltale/hi-beam"),
            Self::NODE_ID_DEBUG_TELLTALES_TEMP_BTN => Some("telltale/engine-temp"),
            Self::NODE_ID_DEBUG_TELLTALES_DOORS_BTN => Some("telltale/doors"),
            Self::NODE_ID_DEBUG_TELLTALES_LEFT_BLINKER_BTN => Some("telltale/left-blinker"),
            Self::NODE_ID_DEBUG_TELLTALES_RIGHT_BLINKER_BTN => Some("telltale/right-blinker"),
            Self::NODE_ID_DEBUG_TELLTALES_TRUNK_BTN => Some("telltale/trunk"),
            Self::NODE_ID_DEBUG_TELLTALES_BATTERY_BTN => Some("telltale/battery"),
            Self::NODE_ID_DEBUG_TELLTALES_RANGE_BTN => Some("telltale/range"),
            _ => None,
        }
    }
}

#[derive(DesignDocument, Clone, Debug, Default)]
pub struct IviUiModel {
    pub customizers: IviUiModelCustomizers,

    #[Design(nested = true)]
    pub stage: IviStage,
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer, PartialEq)]
pub enum HeatLevelVariant {
    #[default]
    #[DesignVariant(variant = "Level=0")]
    Level0,
    #[DesignVariant(variant = "Level=1")]
    Level1,
    #[DesignVariant(variant = "Level=2")]
    Level2,
    #[DesignVariant(variant = "Level=3")]
    Level3,
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer, PartialEq)]
pub enum HvacContainerVariant {
    #[default]
    #[DesignVariant(variant = "Theme=Dark, Layout=Wide")]
    DarkWide,
    #[DesignVariant(variant = "Theme=Dark, Layout=Thin")]
    DarkThin,
    #[DesignVariant(variant = "Theme=Light, Layout=Wide")]
    LightWide,
    #[DesignVariant(variant = "Theme=Light, Layout=Thin")]
    LightThin,
}

#[derive(DesignDocument, Clone, Debug)]
pub struct HvacControl {
    pub customizers: HvacControlCustomizers,
    #[Design(node = "#LeftTempMinus-button", interactive)]
    pub decrease_left_temp: Button,
    #[Design(node = "#LeftTempMinus-button", interactive)]
    pub decrease_left_temp_animation: AnimationOverride,
    #[Design(node = "#LeftTempPlus-button", interactive)]
    pub increase_left_temp: Button,
    #[Design(node = "#LeftTempPlus-button", interactive)]
    pub increase_left_temp_animation: AnimationOverride,
    #[Design(node = "#RightTempMinus-button", interactive)]
    pub decrease_right_temp: Button,
    #[Design(node = "#RightTempMinus-button", interactive)]
    pub decrease_right_temp_animation: AnimationOverride,
    #[Design(node = "#RightTempPlus-button", interactive)]
    pub increase_right_temp: Button,
    #[Design(node = "#RightTempPlus-button", interactive)]
    pub increase_right_temp_animation: AnimationOverride,

    #[Design(node = "#LeftTemp-value")]
    pub left_temp_value: String,
    #[Design(node = "#RightTemp-value")]
    pub right_temp_value: String,

    #[Design(node = "#Left-container")]
    pub left_container_vis: bool,
    #[Design(node = "#Center-container")]
    pub center_container_vis: bool,
    #[Design(node = "#Right-container")]
    pub right_container_vis: bool,
    #[Design(node = "#LeftSeat-container")]
    pub left_seat_container_vis: bool,
    #[Design(node = "#LeftSeatHeat-container")]
    pub left_seat_heat_container_vis: bool,
    #[Design(node = "#RightSeatHeat-container")]
    pub right_seat_heat_container_vis: bool,
    #[Design(node = "#RightTemp-container")]
    pub right_temp_container_vis: bool,
    #[Design(node = "#hvac-container")]
    pub hvac_container_variant: HvacContainerVariant,

    #[Design(node = "#AC-button-toggle", interactive)]
    pub ac_button: ToggleButton,
    #[Design(node = "#AC-button-toggle", interactive)]
    pub ac_button_animation: AnimationOverride,
    #[Design(node = "#Fan-button-toggle", interactive)]
    pub fan_button: ToggleButton,
    #[Design(node = "#Fan-button-toggle", interactive)]
    pub fan_button_animation: AnimationOverride,
    #[Design(node = "#VentDefrost-button-toggle", interactive)]
    pub vent_defrost_button: ToggleButton,
    #[Design(node = "#VentDefrost-button-toggle", interactive)]
    pub vent_defrost_button_animation: AnimationOverride,
    #[Design(node = "#VentFace-button-toggle", interactive)]
    pub vent_face_button: ToggleButton,
    #[Design(node = "#VentFace-button-toggle", interactive)]
    pub vent_face_button_animation: AnimationOverride,
    #[Design(node = "#VentFeet-button-toggle", interactive)]
    pub vent_feet_button: ToggleButton,
    #[Design(node = "#VentFeet-button-toggle", interactive)]
    pub vent_feet_button_animation: AnimationOverride,

    #[Design(node = "#LeftSeatHeat-button", interactive)]
    pub left_seat_heat_button: ToggleButton,
    #[Design(node = "#LeftSeatHeat-button", interactive)]
    pub left_seat_heat_button_animation: AnimationOverride,
    #[Design(node = "#RightSeatHeat-button", interactive)]
    pub right_seat_heat_button: ToggleButton,
    #[Design(node = "#RightSeatHeat-button", interactive)]
    pub right_seat_heat_button_animation: AnimationOverride,

    #[Design(node = "#LeftSeatHeat-level-indicator")]
    pub left_seat_heat_level: HeatLevelVariant,
    #[Design(node = "#RightSeatHeat-level-indicator")]
    pub right_seat_heat_level: HeatLevelVariant,
}

pub trait UserInputHandler {
    /// Handles user inputs. Updates its own internal state and returns an optional action to send to the reducer.
    fn process_user_input_event(&mut self, event: UserInputEvent) -> Option<CustomActions>;
}

impl UserInputHandler for HvacControl {
    fn process_user_input_event(&mut self, event: UserInputEvent) -> Option<CustomActions> {
        match event {
            UserInputEvent::TouchEvent(ref te) => match te.node_id.as_str() {
                HvacControl::NODE_ID_DECREASE_LEFT_TEMP => {
                    self.decrease_left_temp.process_user_input_event(event)
                }
                HvacControl::NODE_ID_INCREASE_LEFT_TEMP => {
                    self.increase_left_temp.process_user_input_event(event)
                }
                HvacControl::NODE_ID_DECREASE_RIGHT_TEMP => {
                    self.decrease_right_temp.process_user_input_event(event)
                }
                HvacControl::NODE_ID_INCREASE_RIGHT_TEMP => {
                    self.increase_right_temp.process_user_input_event(event)
                }
                HvacControl::NODE_ID_AC_BUTTON => self.ac_button.process_user_input_event(event),
                HvacControl::NODE_ID_FAN_BUTTON => self.fan_button.process_user_input_event(event),
                HvacControl::NODE_ID_VENT_DEFROST_BUTTON => {
                    self.vent_defrost_button.process_user_input_event(event)
                }
                HvacControl::NODE_ID_VENT_FACE_BUTTON => {
                    self.vent_face_button.process_user_input_event(event)
                }
                HvacControl::NODE_ID_VENT_FEET_BUTTON => {
                    self.vent_feet_button.process_user_input_event(event)
                }
                HvacControl::NODE_ID_LEFT_SEAT_HEAT_BUTTON => {
                    self.left_seat_heat_button.process_user_input_event(event)
                }
                HvacControl::NODE_ID_RIGHT_SEAT_HEAT_BUTTON => {
                    self.right_seat_heat_button.process_user_input_event(event)
                }
                _ => None,
            },
            _ => None,
        }
    }
}

impl HvacControl {
    /// Processes raw user input events for HVAC controls.
    pub fn process_event(
        event: &har_platform_api::user_input::UserInputEvent,
        tap_action: Option<har_platform_api::user_input::tap::TapAction>,
    ) -> Option<crate::state::actions::CustomActions> {
        if let Some(action) = tap_action {
            if let UserInputEvent::TouchEvent(TouchEvent { node_id, .. }) = event {
                if action == TapAction::TapCanceled {
                    return match node_id.as_str() {
                        HvacControl::NODE_ID_AC_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::SetAcPressed(false)))
                        }
                        HvacControl::NODE_ID_FAN_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::SetFanPressed(false)))
                        }
                        HvacControl::NODE_ID_VENT_DEFROST_BUTTON => Some(
                            CustomActions::HvacControl(HvacAction::SetVentDefrostPressed(false)),
                        ),
                        HvacControl::NODE_ID_VENT_FACE_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::SetVentFacePressed(false)))
                        }
                        HvacControl::NODE_ID_VENT_FEET_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::SetVentFeetPressed(false)))
                        }
                        HvacControl::NODE_ID_LEFT_SEAT_HEAT_BUTTON => Some(
                            CustomActions::HvacControl(HvacAction::SetLeftSeatHeatPressed(false)),
                        ),
                        HvacControl::NODE_ID_RIGHT_SEAT_HEAT_BUTTON => Some(
                            CustomActions::HvacControl(HvacAction::SetRightSeatHeatPressed(false)),
                        ),
                        HvacControl::NODE_ID_DECREASE_LEFT_TEMP => Some(
                            CustomActions::HvacControl(HvacAction::SetLeftTempMinusPressed(false)),
                        ),
                        HvacControl::NODE_ID_INCREASE_LEFT_TEMP => Some(
                            CustomActions::HvacControl(HvacAction::SetLeftTempPlusPressed(false)),
                        ),
                        HvacControl::NODE_ID_DECREASE_RIGHT_TEMP => Some(
                            CustomActions::HvacControl(HvacAction::SetRightTempMinusPressed(false)),
                        ),
                        HvacControl::NODE_ID_INCREASE_RIGHT_TEMP => Some(
                            CustomActions::HvacControl(HvacAction::SetRightTempPlusPressed(false)),
                        ),
                        _ => None,
                    };
                }
            }
        }

        if let UserInputEvent::TouchEvent(TouchEvent { node_id, triggering_event }) = event {
            match triggering_event.event_type {
                RawInputEventType::TouchStart | RawInputEventType::MouseDown => {
                    match node_id.as_str() {
                        HvacControl::NODE_ID_AC_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::SetAcPressed(true)))
                        }
                        HvacControl::NODE_ID_FAN_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::SetFanPressed(true)))
                        }
                        HvacControl::NODE_ID_VENT_DEFROST_BUTTON => Some(
                            CustomActions::HvacControl(HvacAction::SetVentDefrostPressed(true)),
                        ),
                        HvacControl::NODE_ID_VENT_FACE_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::SetVentFacePressed(true)))
                        }
                        HvacControl::NODE_ID_VENT_FEET_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::SetVentFeetPressed(true)))
                        }
                        HvacControl::NODE_ID_LEFT_SEAT_HEAT_BUTTON => Some(
                            CustomActions::HvacControl(HvacAction::SetLeftSeatHeatPressed(true)),
                        ),
                        HvacControl::NODE_ID_RIGHT_SEAT_HEAT_BUTTON => Some(
                            CustomActions::HvacControl(HvacAction::SetRightSeatHeatPressed(true)),
                        ),
                        HvacControl::NODE_ID_DECREASE_LEFT_TEMP => Some(
                            CustomActions::HvacControl(HvacAction::SetLeftTempMinusPressed(true)),
                        ),
                        HvacControl::NODE_ID_INCREASE_LEFT_TEMP => Some(
                            CustomActions::HvacControl(HvacAction::SetLeftTempPlusPressed(true)),
                        ),
                        HvacControl::NODE_ID_DECREASE_RIGHT_TEMP => Some(
                            CustomActions::HvacControl(HvacAction::SetRightTempMinusPressed(true)),
                        ),
                        HvacControl::NODE_ID_INCREASE_RIGHT_TEMP => Some(
                            CustomActions::HvacControl(HvacAction::SetRightTempPlusPressed(true)),
                        ),
                        _ => None,
                    }
                }
                RawInputEventType::TouchEnd | RawInputEventType::MouseUp => {
                    match node_id.as_str() {
                        HvacControl::NODE_ID_AC_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::ToggleAc))
                        }
                        HvacControl::NODE_ID_FAN_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::ToggleFan))
                        }
                        HvacControl::NODE_ID_VENT_DEFROST_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::ToggleVentDefrost))
                        }
                        HvacControl::NODE_ID_VENT_FACE_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::ToggleVentFace))
                        }
                        HvacControl::NODE_ID_VENT_FEET_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::ToggleVentFeet))
                        }
                        HvacControl::NODE_ID_LEFT_SEAT_HEAT_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::CycleLeftSeatHeat))
                        }
                        HvacControl::NODE_ID_RIGHT_SEAT_HEAT_BUTTON => {
                            Some(CustomActions::HvacControl(HvacAction::CycleRightSeatHeat))
                        }
                        HvacControl::NODE_ID_DECREASE_LEFT_TEMP => {
                            Some(CustomActions::HvacControl(HvacAction::DecreaseLeftTemp))
                        }
                        HvacControl::NODE_ID_INCREASE_LEFT_TEMP => {
                            Some(CustomActions::HvacControl(HvacAction::IncreaseLeftTemp))
                        }
                        HvacControl::NODE_ID_DECREASE_RIGHT_TEMP => {
                            Some(CustomActions::HvacControl(HvacAction::DecreaseRightTemp))
                        }
                        HvacControl::NODE_ID_INCREASE_RIGHT_TEMP => {
                            Some(CustomActions::HvacControl(HvacAction::IncreaseRightTemp))
                        }
                        _ => None,
                    }
                }
                _ => None,
            }
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum ToggleButtonState {
    /// Off.
    #[default]
    #[DesignVariant(variant = "State=Off, Interaction=Default")]
    OffDefault,
    /// Off pressed.
    #[DesignVariant(variant = "State=Off, Interaction=Pressed")]
    OffPressed,
    /// Off focused.
    #[DesignVariant(variant = "State=Off, Interaction=Focused")]
    OffFocused,
    /// Off focused+pressed.
    #[DesignVariant(variant = "State=Off, Interaction=Focused+Pressed")]
    OffFocusedPressed,
    /// Off disabled.
    #[DesignVariant(variant = "State=Off, Interaction=Disabled")]
    OffDisabled,
    /// On.
    #[DesignVariant(variant = "State=On, Interaction=Default")]
    OnDefault,
    /// On pressed.
    #[DesignVariant(variant = "State=On, Interaction=Pressed")]
    OnPressed,
    /// On focused.
    #[DesignVariant(variant = "State=On, Interaction=Focused")]
    OnFocused,
    /// On focused+pressed.
    #[DesignVariant(variant = "State=On, Interaction=Focused+Pressed")]
    OnFocusedPressed,
    /// On disabled.
    #[DesignVariant(variant = "State=On, Interaction=Disabled")]
    OnDisabled,
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub struct ToggleButton {
    #[Design(variant_source)]
    pub state: ToggleButtonState,
    pub on_action: Option<CustomActions>,
    pub off_action: Option<CustomActions>,
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub enum ButtonState {
    /// Off.
    #[default]
    #[DesignVariant(variant = "State=Off, Interaction=Default")]
    Default,
    /// Off pressed.
    #[DesignVariant(variant = "State=Off, Interaction=Pressed")]
    Pressed,
    /// Off focused.
    #[DesignVariant(variant = "State=Off, Interaction=Focused")]
    Focused,
    /// Off focused+pressed.
    #[DesignVariant(variant = "State=Off, Interaction=Focused+Pressed")]
    FocusedPressed,
    /// Off disabled.
    #[DesignVariant(variant = "State=Off, Interaction=Disabled")]
    Disabled,
}

#[derive(Clone, Debug, Default, IntoVariantCustomizer)]
pub struct Button {
    #[Design(variant_source)]
    pub state: ButtonState,
    pub click_action: Option<CustomActions>,
}

impl Button {
    pub fn set_click_action(&mut self, action: CustomActions) {
        self.click_action = Some(action);
    }

    fn set_interaction(&mut self, pressed: bool, focused: bool) {
        if matches!(self.state, ButtonState::Disabled) {
            return;
        }
        self.state = match (pressed, focused) {
            (true, true) => ButtonState::FocusedPressed,
            (true, false) => ButtonState::Pressed,
            (false, true) => ButtonState::Focused,
            (false, false) => ButtonState::Default,
        };
    }
}

impl UserInputHandler for Button {
    fn process_user_input_event(&mut self, event: UserInputEvent) -> Option<CustomActions> {
        if let UserInputEvent::TouchEvent(te) = event {
            match te.triggering_event.event_type {
                RawInputEventType::TouchStart | RawInputEventType::MouseDown => {
                    self.set_interaction(true, false);
                }
                RawInputEventType::TouchMove | RawInputEventType::MouseMove => {
                    let is_pressed = matches!(self.state, ButtonState::Pressed);
                    self.set_interaction(is_pressed, true);
                }
                RawInputEventType::TouchEnd | RawInputEventType::MouseUp => {
                    if matches!(self.state, ButtonState::Pressed) {
                        self.set_interaction(false, true);
                        return self.click_action.clone();
                    } else {
                        self.set_interaction(false, true);
                    }
                }
            }
        }
        None
    }
}

impl ToggleButton {
    pub fn set_on_action(&mut self, action: CustomActions) {
        self.on_action = Some(action);
    }

    pub fn set_off_action(&mut self, action: CustomActions) {
        self.off_action = Some(action);
    }

    fn set_interaction(&mut self, pressed: bool, focused: bool) {
        if matches!(self.state, ToggleButtonState::OffDisabled | ToggleButtonState::OnDisabled) {
            return;
        }
        self.state = match (&self.state, pressed, focused) {
            (
                ToggleButtonState::OffDefault
                | ToggleButtonState::OffPressed
                | ToggleButtonState::OffFocused
                | ToggleButtonState::OffFocusedPressed,
                true,
                true,
            ) => ToggleButtonState::OffFocusedPressed,
            (
                ToggleButtonState::OffDefault
                | ToggleButtonState::OffPressed
                | ToggleButtonState::OffFocused
                | ToggleButtonState::OffFocusedPressed,
                true,
                false,
            ) => ToggleButtonState::OffPressed,
            (
                ToggleButtonState::OffDefault
                | ToggleButtonState::OffPressed
                | ToggleButtonState::OffFocused
                | ToggleButtonState::OffFocusedPressed,
                false,
                true,
            ) => ToggleButtonState::OffFocused,
            (
                ToggleButtonState::OffDefault
                | ToggleButtonState::OffPressed
                | ToggleButtonState::OffFocused
                | ToggleButtonState::OffFocusedPressed,
                false,
                false,
            ) => ToggleButtonState::OffDefault,
            (
                ToggleButtonState::OnDefault
                | ToggleButtonState::OnPressed
                | ToggleButtonState::OnFocused
                | ToggleButtonState::OnFocusedPressed,
                true,
                true,
            ) => ToggleButtonState::OnFocusedPressed,
            (
                ToggleButtonState::OnDefault
                | ToggleButtonState::OnPressed
                | ToggleButtonState::OnFocused
                | ToggleButtonState::OnFocusedPressed,
                true,
                false,
            ) => ToggleButtonState::OnPressed,
            (
                ToggleButtonState::OnDefault
                | ToggleButtonState::OnPressed
                | ToggleButtonState::OnFocused
                | ToggleButtonState::OnFocusedPressed,
                false,
                true,
            ) => ToggleButtonState::OnFocused,
            (
                ToggleButtonState::OnDefault
                | ToggleButtonState::OnPressed
                | ToggleButtonState::OnFocused
                | ToggleButtonState::OnFocusedPressed,
                false,
                false,
            ) => ToggleButtonState::OnDefault,
            _ => self.state.clone(),
        };
    }

    fn toggle(&mut self) {
        if matches!(self.state, ToggleButtonState::OffDisabled | ToggleButtonState::OnDisabled) {
            return;
        }
        self.state = match self.state {
            ToggleButtonState::OffDefault
            | ToggleButtonState::OffPressed
            | ToggleButtonState::OffFocused
            | ToggleButtonState::OffFocusedPressed => ToggleButtonState::OnDefault,
            ToggleButtonState::OnDefault
            | ToggleButtonState::OnPressed
            | ToggleButtonState::OnFocused
            | ToggleButtonState::OnFocusedPressed => ToggleButtonState::OffDefault,
            _ => self.state.clone(),
        };
    }
}

impl UserInputHandler for ToggleButton {
    fn process_user_input_event(&mut self, event: UserInputEvent) -> Option<CustomActions> {
        if let UserInputEvent::TouchEvent(te) = event {
            match te.triggering_event.event_type {
                RawInputEventType::TouchStart | RawInputEventType::MouseDown => {
                    self.set_interaction(true, false);
                }
                RawInputEventType::TouchMove | RawInputEventType::MouseMove => {
                    let is_pressed = matches!(
                        self.state,
                        ToggleButtonState::OffPressed | ToggleButtonState::OnPressed
                    );
                    self.set_interaction(is_pressed, true);
                }
                RawInputEventType::TouchEnd | RawInputEventType::MouseUp => {
                    if matches!(
                        self.state,
                        ToggleButtonState::OffPressed | ToggleButtonState::OnPressed
                    ) {
                        self.toggle();
                        let action = match self.state {
                            ToggleButtonState::OnDefault
                            | ToggleButtonState::OnPressed
                            | ToggleButtonState::OnFocused
                            | ToggleButtonState::OnFocusedPressed => self.on_action.clone(),
                            ToggleButtonState::OffDefault
                            | ToggleButtonState::OffPressed
                            | ToggleButtonState::OffFocused
                            | ToggleButtonState::OffFocusedPressed => self.off_action.clone(),
                            _ => None,
                        };
                        self.set_interaction(false, true);
                        return action;
                    } else {
                        self.set_interaction(false, true);
                    }
                }
            }
        }
        None
    }
}

impl Default for HvacControl {
    fn default() -> Self {
        let default_button_animation = AnimationOverride::new_custom(
            None,
            harry_animation::animations::Animations::Smooth(
                harry_animation::smooth_animation::SmoothAnimation::new(
                    std::time::Duration::from_millis(300),
                    harry_animation::api::RepeatType::NoRepeat,
                    harry_animation::smooth_animation::Easing::linear(),
                ),
            ),
        );

        Self {
            customizers: Default::default(),
            decrease_left_temp: Button::default(),
            increase_left_temp: Button::default(),
            decrease_right_temp: Button::default(),
            increase_right_temp: Button::default(),
            left_temp_value: String::new(),
            right_temp_value: String::new(),
            left_container_vis: true,
            center_container_vis: true,
            right_container_vis: true,
            left_seat_container_vis: true,
            left_seat_heat_container_vis: true,
            right_seat_heat_container_vis: true,
            right_temp_container_vis: true,
            hvac_container_variant: HvacContainerVariant::DarkWide,
            ac_button: ToggleButton::default(),
            fan_button: ToggleButton::default(),
            vent_defrost_button: ToggleButton::default(),
            vent_face_button: ToggleButton::default(),
            vent_feet_button: ToggleButton::default(),
            left_seat_heat_button: ToggleButton::default(),
            right_seat_heat_button: ToggleButton::default(),
            left_seat_heat_level: HeatLevelVariant::Level0,
            right_seat_heat_level: HeatLevelVariant::Level0,
            ac_button_animation: default_button_animation.clone(),
            fan_button_animation: default_button_animation.clone(),
            vent_defrost_button_animation: default_button_animation.clone(),
            vent_face_button_animation: default_button_animation.clone(),
            vent_feet_button_animation: default_button_animation.clone(),
            left_seat_heat_button_animation: default_button_animation.clone(),
            right_seat_heat_button_animation: default_button_animation.clone(),
            decrease_left_temp_animation: default_button_animation.clone(),
            increase_left_temp_animation: default_button_animation.clone(),
            decrease_right_temp_animation: default_button_animation.clone(),
            increase_right_temp_animation: default_button_animation.clone(),
        }
    }
}
