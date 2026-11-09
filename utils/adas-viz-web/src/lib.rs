#![cfg(target_arch = "wasm32")]

use adas_renderer::Renderer;
use glam::{Mat4, Vec3};
use std::io::Cursor;
use viz_variant_base::{
    update_assets, visualization_function, EgoCustomizations, VisualizationAssets,
    VisualizationState,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    HtmlCanvasElement, Request, RequestInit, RequestMode, Response, WebGl2RenderingContext,
};

#[cfg(test)]
use wasm_bindgen_test::*;

#[cfg(test)]
wasm_bindgen_test_configure!(run_in_browser);

use har_adas_viz::logic::calculate_vehicle_state;
use har_adas_viz::playback::PlaybackState;
use oem_signals_reference::models::adas::CarVizObjectType;
use oem_signals_reference::models::core::{
    DriveUnitPowerState, LateralControlSystemState, ShiftState,
};
use viz_framework::Spring;

#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    web_sys::console::log_1(&"demo-web starting...".into());
    Ok(())
}

async fn fetch_asset(url: &str) -> Result<Vec<u8>, JsValue> {
    let opts = RequestInit::new();
    opts.set_method("GET");
    opts.set_mode(RequestMode::Cors);

    let request = Request::new_with_str_and_init(url, &opts)?;
    let window = web_sys::window().unwrap();
    let resp_value = JsFuture::from(window.fetch_with_request(&request)).await?;
    let resp: Response = resp_value.dyn_into()?;

    if !resp.ok() {
        return Err(JsValue::from_str(&format!("Failed to fetch {}: {}", url, resp.status_text())));
    }

    let array_buffer = JsFuture::from(resp.array_buffer()?).await?;
    let uint8_array = js_sys::Uint8Array::new(&array_buffer);
    Ok(uint8_array.to_vec())
}

#[wasm_bindgen]
pub struct WebDemo {
    renderer: Renderer,
    assets: VisualizationAssets,
    state: VisualizationState,
    frame_context: viz_framework::frame::FrameContext,
    canvas: HtmlCanvasElement,

    // Demo state
    car_type: CarVizObjectType,
    truck_type: CarVizObjectType,
    hov_type: CarVizObjectType,

    eye_x: Spring,
    eye_y: Spring,
    eye_z: Spring,
    at_x: Spring,
    at_y: Spring,
    at_z: Spring,

    lane_opacity_spring: Spring,
    lane_engaged_spring: Spring,

    playback_state: PlaybackState,
}

#[wasm_bindgen]
impl WebDemo {
    pub fn set_paused(&mut self, paused: bool) {
        self.playback_state.set_paused(paused);
    }

    pub fn set_time(&mut self, time: f32) {
        self.playback_state.set_time(time);
    }

    pub async fn new(
        canvas_id: &str,
        base_url: &str,
        flat_directory: Option<bool>,
    ) -> Result<WebDemo, JsValue> {
        let is_flat = flat_directory.unwrap_or(false);
        let window = web_sys::window().expect("no global `window` exists");
        let document = window.document().expect("should have a document on window");
        let canvas = document
            .get_element_by_id(canvas_id)
            .expect(&format!("no canvas with id `{}`", canvas_id))
            .dyn_into::<HtmlCanvasElement>()?;

        let context = canvas
            .get_context("webgl2")?
            .expect("should have a webgl2 context")
            .dyn_into::<WebGl2RenderingContext>()?;

        // Enable extensions for half float linear filtering, required for HDR IBL.
        let _ = context.get_extension("OES_texture_float_linear");
        let _ = context.get_extension("OES_texture_half_float_linear");
        let _ = context.get_extension("EXT_color_buffer_float");

        let specular_url = if is_flat {
            format!("{}/specular.ktx2", base_url)
        } else {
            format!("{}/field/ggx/specular.ktx2", base_url)
        };
        let diffuse_url = if is_flat {
            format!("{}/diffuse.ktx2", base_url)
        } else {
            format!("{}/field/lambertian/diffuse.ktx2", base_url)
        };

        let specular_data = fetch_asset(&specular_url).await?;
        let diffuse_data = fetch_asset(&diffuse_url).await?;
        let ggx_lookup_data = fetch_asset(&format!("{}/lut_ggx.bin", base_url)).await?;
        let model_collection_data =
            fetch_asset(&format!("{}/visualization.modelcollection", base_url)).await?;
        let metadata_data = fetch_asset(&format!("{}/asset_metadata.json", base_url)).await?;

        let mut renderer = Renderer::new_web(
            context,
            Cursor::new(specular_data),
            Cursor::new(diffuse_data),
            Cursor::new(ggx_lookup_data),
        )
        .map_err(|e| JsValue::from_str(&format!("Renderer init error: {}", e)))?;

        let models = renderer
            .load_model_collection(Cursor::new(model_collection_data))
            .map_err(|e| JsValue::from_str(&format!("Model collection load error: {}", e)))?;

        let metadata: viz_framework::AssetMetadata = serde_json::from_slice(&metadata_data)
            .map_err(|e| JsValue::from_str(&format!("Metadata parsing error: {}", e)))?;

        let get_car_viz_object_type = |name: &str| -> Result<CarVizObjectType, JsValue> {
            let model = metadata
                .get_model(name)
                .ok_or_else(|| JsValue::from_str(&format!("Model {} not found", name)))?;
            Ok(CarVizObjectType {
                index: model.index,
                width: model.width,
                height: model.height,
                length: model.length,
                opacity: model.opacity,
                material_customizations: model.material_customizations.clone().map(|mcs| {
                    mcs.into_iter()
                        .map(|mc| adas_renderer::MaterialCustomization {
                            name: adas_renderer::MaterialName::Specific(Box::leak(
                                mc.name.into_boxed_str(),
                            )),
                            uniforms: mc.uniforms.into(),
                        })
                        .collect()
                }),
                node_customizations: None,
            })
        };

        let ego_car_type = get_car_viz_object_type("EGO")?;
        let car_type = get_car_viz_object_type("Car")?;
        let truck_type = get_car_viz_object_type("Truck")?;
        let hov_type = get_car_viz_object_type("RoadMarking_HighOccupancyVehicle")?;

        let assets = VisualizationAssets::new(&mut renderer, models)
            .map_err(|e| JsValue::from_str(&format!("VisualizationAssets init error: {}", e)))?;
        let mut state = VisualizationState::new(ego_car_type);

        state.background_color = viz_framework::Color::from_u8s(90, 90, 90, 255);

        Ok(WebDemo {
            renderer,
            assets,
            state,
            frame_context: viz_framework::frame::FrameContext::new(),
            canvas,
            car_type,
            truck_type,
            hov_type,
            eye_x: Spring::new(8.1, 100.0, 20.0),
            eye_y: Spring::new(2.0, 100.0, 20.0),
            eye_z: Spring::new(2.0, 100.0, 20.0),
            at_x: Spring::new(0.0, 100.0, 20.0),
            at_y: Spring::new(0.0, 100.0, 20.0),
            at_z: Spring::new(2.0, 100.0, 20.0),
            lane_opacity_spring: Spring::new(0.0, 400.0, 40.0),
            lane_engaged_spring: Spring::new(0.0, 400.0, 40.0),
            playback_state: PlaybackState::default(),
        })
    }

    pub fn render(&mut self, real_time: f32) -> f32 {
        let (time, animation_dt) = self.playback_state.update(real_time);

        // Cap the animation delta to avoid huge physics jumps if tab goes to background
        let animation_dt = animation_dt.max(0.0).min(0.1);

        let width = self.canvas.width();
        let height = self.canvas.height();
        self.renderer.viewport(width, height);

        let vehicle_state = calculate_vehicle_state(
            time,
            self.car_type.clone(),
            self.truck_type.clone(),
            self.hov_type.clone(),
        );

        // Update visualization with computed vehicle state
        let signals = oem_signals_reference::FilteredVehicleSignals {
            speed: vehicle_state.vehicle_speed,
            steering_angle: vehicle_state.turn_angle,
            lanes: vehicle_state.road_scene.road_lanes.clone(),
            objects: vehicle_state.road_scene.objects.clone(),
            shift_state: vehicle_state.shift_state,
            ..Default::default()
        };

        // Determine camera targets based on shift state and speed
        let show_sensors = vehicle_state.shift_state == ShiftState::R
            || (vehicle_state.shift_state == ShiftState::D && vehicle_state.vehicle_speed < 2.2352);

        let (eye_target_pos, at_target_pos) =
            match (vehicle_state.drive_unit_power_state, vehicle_state.shift_state) {
                (DriveUnitPowerState::On, ShiftState::P) => ([0.0, 6.0, 2.5], [0.0, 0.0, 2.55]),
                (DriveUnitPowerState::On, ShiftState::D) => {
                    if show_sensors {
                        ([0.0, 10.0, 2.5], [0.0, 0.0, 2.55])
                    } else {
                        ([0.0, 3.0, -4.0], [0.0, 0.0, 6.0])
                    }
                }
                (DriveUnitPowerState::On, ShiftState::R) => ([0.0, 10.0, 2.0], [0.0, 0.0, 2.1]),
                _ => ([8.1, 2.0, 2.0], [0.0, 0.0, 2.0]),
            };

        self.eye_x.set_target(eye_target_pos[0]);
        self.eye_y.set_target(eye_target_pos[1]);
        self.eye_z.set_target(eye_target_pos[2]);
        self.at_x.set_target(at_target_pos[0]);
        self.at_y.set_target(at_target_pos[1]);
        self.at_z.set_target(at_target_pos[2]);

        self.eye_x.update(std::time::Duration::from_secs_f32(animation_dt));
        self.eye_y.update(std::time::Duration::from_secs_f32(animation_dt));
        self.eye_z.update(std::time::Duration::from_secs_f32(animation_dt));
        self.at_x.update(std::time::Duration::from_secs_f32(animation_dt));
        self.at_y.update(std::time::Duration::from_secs_f32(animation_dt));
        self.at_z.update(std::time::Duration::from_secs_f32(animation_dt));

        let lane_opacity_target = if show_sensors
            || vehicle_state.lateral_control_state.system_state
                == LateralControlSystemState::Unavailable
        {
            0.0
        } else {
            1.0
        };
        let lane_engaged_target = if vehicle_state.lateral_control_state.system_state
            == LateralControlSystemState::Engaged
        {
            1.0
        } else {
            0.0
        };

        self.lane_opacity_spring.set_target(lane_opacity_target);
        self.lane_engaged_spring.set_target(lane_engaged_target);
        self.lane_opacity_spring.update(std::time::Duration::from_secs_f32(animation_dt));
        self.lane_engaged_spring.update(std::time::Duration::from_secs_f32(animation_dt));

        let front_sensors = if show_sensors {
            vehicle_state.parking_assistant_state.front_sensors.clone()
        } else {
            vec![]
        };
        let rear_sensors = if show_sensors {
            vehicle_state.parking_assistant_state.rear_sensors.clone()
        } else {
            vec![]
        };

        update_assets(&mut self.assets, &mut self.renderer, &front_sensors, &rear_sensors);

        self.state.ego_customizations = EgoCustomizations::new()
            .steering_angle(vehicle_state.turn_angle)
            .light_state(vehicle_state.light_state)
            .body_state(vehicle_state.body_state)
            .seatbelt_state(true, vehicle_state.seatbelt_state);

        self.frame_context.begin_frame();
        let mut frame = viz_framework::Frame::new(&mut self.renderer, &mut self.frame_context);
        visualization_function(
            &mut frame,
            &signals,
            &self.assets,
            &vehicle_state.blindspots,
            std::time::Duration::from_secs_f32(time),
            &mut self.state,
            self.lane_opacity_spring.value,
            self.lane_engaged_spring.value,
        );

        // Render with spring-animated camera
        let z_near = 0.1;
        let z_far = 1000.0;
        let projection_matrix =
            Mat4::perspective_rh(45.0f32.to_radians(), width as f32 / height as f32, z_near, z_far);
        let eye_pos = Vec3::new(self.eye_x.value, self.eye_y.value, self.eye_z.value);
        let look_at_target = Vec3::new(self.at_x.value, self.at_y.value, self.at_z.value);
        let up = Vec3::new(0.0, 1.0, 0.0);
        let view_matrix = Mat4::look_at_rh(eye_pos, look_at_target, up);

        let camera = adas_renderer::Camera { position: eye_pos, view_matrix, projection_matrix };
        frame.render(&camera);

        time
    }

    pub fn set_test_state(&mut self, time: f32) {
        // Disable spring smoothing for deterministic testing by jumping directly to target
        self.eye_x.value = self.eye_x.target;
        self.eye_y.value = self.eye_y.target;
        self.eye_z.value = self.eye_z.target;
        self.at_x.value = self.at_x.target;
        self.at_y.value = self.at_y.target;
        self.at_z.value = self.at_z.target;

        self.render(time);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[wasm_bindgen_test]
    fn test_app_compiles() {
        // This is a smoke test to ensure the wasm environment is set up correctly
        assert!(true);
    }
}
