use gl_helpers::error::Error as GlError;
use gl_helpers::gl_content::GLContent;
use har_gl_context::get_gl_proc_address;
use oem_signals_reference::models::adas::CarVizObjectType;
use oem_signals_reference::models::core::{
    DriveUnitPowerState, LateralControlSystemState, ShiftState, VehicleState,
};
use oem_signals_reference::FilteredVehicleSignals;
use std::cell::RefCell;
use std::fs::File;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use adas_renderer::{Camera, Renderer};
use viz_framework::{Color, Spring};
use viz_variant_base::{
    update_assets, visualization_function, EgoCustomizations, VisualizationAssets,
    VisualizationState,
};

use crate::logic::calculate_vehicle_state;

struct AdasVizRendererInner {
    renderer: Renderer,
    assets: VisualizationAssets,
    state: VisualizationState,
    car_type: CarVizObjectType,
    truck_type: CarVizObjectType,
    hov_type: CarVizObjectType,

    // Store owned strings so we can hand out 'static references. Disable dead_code
    // lint because the strings are stored here but only accessed by reference.
    #[allow(dead_code)]
    string_arena: Vec<String>,

    start_time_instant: Instant,
    last_frame_time: Instant,
    frame_context: viz_framework::frame::FrameContext,

    eye_x: Spring,
    eye_y: Spring,
    eye_z: Spring,
    at_x: Spring,
    at_y: Spring,
    at_z: Spring,

    lane_opacity_spring: Spring,
    lane_engaged_spring: Spring,

    computed_signals: Option<FilteredVehicleSignals>,
    computed_show_sensors: bool,
    computed_vehicle_state: Option<VehicleState>,
}

/// The main renderer struct for the ADAS visualization.
///
/// This structure holds the OpenGL renderer, loaded assets, and the internal
/// simulation state. It is designed to run the visualization logic and dispatch
/// draw commands to the underlying high-fidelity `adas_renderer`.
pub struct AdasVizRenderer {
    inner: RefCell<AdasVizRendererInner>,
}

impl AdasVizRendererInner {
    fn new(resource_path: String) -> Result<Self, GlError> {
        let base_path = PathBuf::from(resource_path);

        let mut renderer = Renderer::new(
            |symbol| {
                let addr = std::ffi::CString::new(symbol).unwrap();
                // get_gl_proc_address expects &str, we cast pointer back
                get_gl_proc_address(addr.to_str().unwrap()) as *const _
            },
            io::BufReader::new(
                File::open(base_path.join("field/ggx/specular.ktx2"))
                    .map_err(|e| GlError::Msg(e.to_string()))?,
            ),
            io::BufReader::new(
                File::open(base_path.join("field/lambertian/diffuse.ktx2"))
                    .map_err(|e| GlError::Msg(e.to_string()))?,
            ),
            io::BufReader::new(
                File::open(base_path.join("lut_ggx.bin"))
                    .map_err(|e| GlError::Msg(e.to_string()))?,
            ),
        )
        .map_err(|e| GlError::Msg(format!("{:?}", e)))?;

        renderer.set_msaa_samples(4);

        let models_reader = io::BufReader::new(
            File::open(base_path.join("visualization.modelcollection"))
                .map_err(|e| GlError::Msg(e.to_string()))?,
        );
        let models = renderer
            .load_model_collection(models_reader)
            .map_err(|e| GlError::Msg(format!("{:?}", e)))?;

        let metadata_file = File::open(base_path.join("asset_metadata.json"))
            .map_err(|e| GlError::Msg(e.to_string()))?;
        let metadata: viz_framework::AssetMetadata =
            serde_json::from_reader(metadata_file).map_err(|e| GlError::Msg(e.to_string()))?;

        let mut string_arena = Vec::new();

        let mut get_car_viz_object_type = |name: &str| -> CarVizObjectType {
            let model = metadata.get_model(name).unwrap();
            CarVizObjectType {
                index: model.index,
                width: model.width,
                height: model.height,
                length: model.length,
                opacity: model.opacity,
                material_customizations: model.material_customizations.clone().map(|mcs| {
                    mcs.into_iter()
                        .map(|mc| {
                            // Store the owned string in the arena
                            string_arena.push(mc.name);
                            // SAFETY: The string is stored in string_arena which is owned
                            // by AdasVizRendererInner. The CarVizObjectType instances are
                            // also owned by the same struct, which ensures that the
                            // string_arena will outlive these references. None of these
                            // instances escape AdasVizRendererInner.
                            let arena_str: &'static str = unsafe {
                                std::mem::transmute(string_arena.last().unwrap().as_str())
                            };

                            adas_renderer::MaterialCustomization {
                                name: adas_renderer::MaterialName::Specific(arena_str),
                                uniforms: mc.uniforms.into(),
                            }
                        })
                        .collect()
                }),
                node_customizations: None,
            }
        };

        let car_type = get_car_viz_object_type("Car");
        let truck_type = get_car_viz_object_type("Truck");
        let hov_type = get_car_viz_object_type("RoadMarking_HighOccupancyVehicle");
        let ego_car_type = get_car_viz_object_type("EGO");

        let assets = VisualizationAssets::new(&mut renderer, models)
            .map_err(|e| GlError::Msg(format!("{:?}", e)))?;
        let mut state = VisualizationState::new(ego_car_type);
        state.background_color = Color::from_u8s(90, 90, 90, 255);

        Ok(Self {
            renderer,
            assets,
            state,
            car_type,
            truck_type,
            hov_type,
            string_arena,

            start_time_instant: Instant::now(),
            last_frame_time: Instant::now(),
            frame_context: viz_framework::frame::FrameContext::new(),

            // Slow springs for camera components
            eye_x: Spring::new(8.1, 100.0, 20.0),
            eye_y: Spring::new(2.0, 100.0, 20.0),
            eye_z: Spring::new(2.0, 100.0, 20.0),
            at_x: Spring::new(0.0, 100.0, 20.0),
            at_y: Spring::new(0.0, 100.0, 20.0),
            at_z: Spring::new(2.0, 100.0, 20.0),

            // Fast springs for lane states
            lane_opacity_spring: Spring::new(0.0, 400.0, 40.0),
            lane_engaged_spring: Spring::new(0.0, 400.0, 40.0),

            computed_signals: None,
            computed_show_sensors: false,
            computed_vehicle_state: None,
        })
    }
}

impl GLContent for AdasVizRenderer {
    fn animate(&mut self) {
        let mut inner_mut = self.inner.borrow_mut();
        let inner = &mut *inner_mut;

        let now = Instant::now();
        let dt_duration = now.duration_since(inner.last_frame_time);
        inner.last_frame_time = now;
        let elapsed = inner.start_time_instant.elapsed().as_secs_f32();

        let vehicle_state = calculate_vehicle_state(
            elapsed,
            inner.car_type.clone(),
            inner.truck_type.clone(),
            inner.hov_type.clone(),
        );

        let signals = FilteredVehicleSignals {
            speed: vehicle_state.vehicle_speed,
            steering_angle: vehicle_state.turn_angle,
            lanes: vehicle_state.road_scene.road_lanes.clone(),
            objects: vehicle_state.road_scene.objects.clone(),
            shift_state: vehicle_state.shift_state,
            ..Default::default()
        };

        let show_sensors = vehicle_state.shift_state == ShiftState::R
            || (vehicle_state.shift_state == ShiftState::D && vehicle_state.vehicle_speed < 2.2352);

        let ego_model = &inner.assets.models[inner.state.ego_model_info.index];
        let ego_bounds = ego_model.bounding_box();
        let ego_scale = inner.state.ego_model_info.width / (ego_bounds.max[0] - ego_bounds.min[0]);
        let car_length = (ego_bounds.max[2] - ego_bounds.min[2]) * ego_scale;
        let car_height = (ego_bounds.max[1] - ego_bounds.min[1]) * ego_scale;

        // The car mesh is translated by `max[2]` before scaling in `variant_base.rs`
        let mid_z_original = (ego_bounds.min[2] + ego_bounds.max[2]) / 2.0;
        let mid_z_translated = mid_z_original + ego_bounds.max[2];
        let mid_z = mid_z_translated * ego_scale;

        let (eye_target_pos, at_target_pos) =
            match (vehicle_state.drive_unit_power_state, vehicle_state.shift_state) {
                (DriveUnitPowerState::On, ShiftState::P) => {
                    // Seatbelt warning mode: Top-down, perfectly centered on the cabin,
                    // and tightly zoomed in.
                    ([0.0, car_length * 1.1, mid_z], [0.0, 0.0, mid_z + 0.05])
                }
                (DriveUnitPowerState::On, ShiftState::D) => {
                    if show_sensors {
                        // 360-Sensor Top-Down: Centered perfectly on the car, but zoomed
                        // out slightly
                        // to ensure all outward radial parking sensor UX fits on-screen.
                        ([0.0, car_length * 2.5, mid_z], [0.0, 0.0, mid_z + 0.05])
                    } else {
                        // Standard drive: The pitch fits well into the bottom of the screen.
                        // (We reverted a pullback that exposed the lane lines fading out).
                        (
                            [0.0, car_height * 2.0, -car_length * 0.8],
                            [0.0, car_height * 0.75, car_length * 1.2],
                        )
                    }
                }
                (DriveUnitPowerState::On, ShiftState::R) => {
                    // Reverse top-down perspective: We want to show the space *behind*
                    // the reversing car. By aiming the camera target slightly behind the true
                    // center (mid_z - 0.25 * L), the camera centers on the rear wheels,
                    // deliberately pushing the car up into the top-half of the viewport.
                    let z_aim = mid_z - car_length * 0.25;
                    ([0.0, car_length * 2.0, z_aim], [0.0, 0.0, z_aim + 0.05])
                }
                _ => {
                    // Unpowered Parked Mode: 5/8 Beauty View
                    // Moved closer to the side profile per user request (X=1.4, Z=0.8)
                    // and lowered altitude (Y=1.4). Pan target is shifted very slightly
                    // left (X=-0.1) to yield a mild center-right bias.
                    (
                        [car_length * 1.4, car_height * 1.4, mid_z + car_length * 0.8],
                        [-car_length * 0.1, car_height * 0.4, mid_z],
                    )
                }
            };

        inner.eye_x.set_target(eye_target_pos[0]);
        inner.eye_y.set_target(eye_target_pos[1]);
        inner.eye_z.set_target(eye_target_pos[2]);
        inner.at_x.set_target(at_target_pos[0]);
        inner.at_y.set_target(at_target_pos[1]);
        inner.at_z.set_target(at_target_pos[2]);

        inner.eye_x.update(dt_duration);
        inner.eye_y.update(dt_duration);
        inner.eye_z.update(dt_duration);
        inner.at_x.update(dt_duration);
        inner.at_y.update(dt_duration);
        inner.at_z.update(dt_duration);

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

        inner.lane_opacity_spring.set_target(lane_opacity_target);
        inner.lane_engaged_spring.set_target(lane_engaged_target);
        inner.lane_opacity_spring.update(dt_duration);
        inner.lane_engaged_spring.update(dt_duration);

        inner.computed_signals = Some(signals);
        inner.computed_show_sensors = show_sensors;
        inner.computed_vehicle_state = Some(vehicle_state);
    }

    /// Renders the ADAS visualization.
    ///
    /// # Safety
    ///
    /// The caller must ensure that a valid OpenGL context is current.
    unsafe fn render(&self, width: u32, height: u32) {
        let mut inner_mut = self.inner.borrow_mut();
        // Explicitly dereference the RefMut smart pointer to get a primitive
        // &mut AdasVizRendererInner. This allows the Rust borrow checker to properly
        // "split" mutable borrows across disjoint fields.
        let inner = &mut *inner_mut;

        inner.renderer.viewport(width, height);

        let elapsed = inner.start_time_instant.elapsed().as_secs_f32();

        let vehicle_state = inner.computed_vehicle_state.as_ref().unwrap();
        let signals = inner.computed_signals.as_ref().unwrap();
        let show_sensors = inner.computed_show_sensors;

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

        update_assets(&mut inner.assets, &mut inner.renderer, &front_sensors, &rear_sensors);

        inner.state.ego_customizations = EgoCustomizations::new()
            .steering_angle(vehicle_state.turn_angle)
            .light_state(vehicle_state.light_state)
            .body_state(vehicle_state.body_state)
            .seatbelt_state(true, vehicle_state.seatbelt_state);

        inner.frame_context.begin_frame();
        let mut frame = viz_framework::Frame::new(&mut inner.renderer, &mut inner.frame_context);

        visualization_function(
            &mut frame,
            signals,
            &inner.assets,
            &vehicle_state.blindspots,
            Duration::from_secs_f32(elapsed),
            &mut inner.state,
            inner.lane_opacity_spring.value,
            inner.lane_engaged_spring.value,
        );

        let z_near = 0.1;
        let z_far = 1000.0;
        let aspect_ratio = width as f32 / height as f32;
        let projection_matrix =
            glam::Mat4::perspective_rh_gl(45.0_f32.to_radians(), aspect_ratio, z_near, z_far);

        // Fetch ego bounds dynamically to scale camera padding to physical vehicle sizes
        let ego_model = &inner.assets.models[inner.state.ego_model_info.index];
        let ego_bounds = ego_model.bounding_box();
        let ego_scale = inner.state.ego_model_info.width / (ego_bounds.max[0] - ego_bounds.min[0]);
        let car_length = (ego_bounds.max[2] - ego_bounds.min[2]) * ego_scale;

        let mut eye_pos = glam::Vec3::new(inner.eye_x.value, inner.eye_y.value, inner.eye_z.value);
        let mut look_at_target =
            glam::Vec3::new(inner.at_x.value, inner.at_y.value, inner.at_z.value);

        let vehicle_state = inner.computed_vehicle_state.as_ref().unwrap();
        let show_sensors = inner.computed_show_sensors;
        let is_standard_drive_view = vehicle_state.drive_unit_power_state
            == DriveUnitPowerState::On
            && vehicle_state.shift_state == ShiftState::D
            && !show_sensors;

        if is_standard_drive_view {
            // Standardize the framing padding by scaling it to the ego car's actual length
            // Base pull-back and pitch-down so it sits nicely in a 1:1 view
            let base_z_offset = car_length * -0.1;
            let base_target_z_offset = car_length * -0.3;

            // Add an aspect ratio scalar so extremely wide views push the car into a better
            // golden ratio.
            let wide_factor = (aspect_ratio - 1.0).max(0.0);
            let dynamic_z_offset = base_z_offset - (wide_factor * car_length * 0.3);
            let dynamic_target_z = base_target_z_offset - (wide_factor * car_length * 0.2);

            eye_pos.z += dynamic_z_offset;
            look_at_target.z += dynamic_target_z;
        }

        let up = glam::Vec3::new(0.0, 1.0, 0.0);
        let view_matrix = glam::Mat4::look_at_rh(eye_pos, look_at_target, up);

        let camera = Camera { position: eye_pos, view_matrix, projection_matrix };
        frame.render(&camera);
    }
}

impl AdasVizRenderer {
    /// Initializes the ADAS visualization renderer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that a valid OpenGL context is current.
    pub unsafe fn init(resource_path: String) -> Result<Self, GlError> {
        let inner = AdasVizRendererInner::new(resource_path)?;
        Ok(Self { inner: RefCell::new(inner) })
    }
}
