use gl_helpers::error::Error as GlError;
use gl_helpers::gl_content::GLContent;
use har_gl_context::get_gl_proc_address;
use oem_signals_reference::models::adas::{
    CarVizObject, CarVizObjectTrackingState, CarVizObjectType, LaneBoundary, LaneSurface, RoadLanes,
};
use oem_signals_reference::models::core::{
    BodyState, DoorStatus, DriveUnitPowerState, LateralControlSystemState, LightState,
    SeatbeltState, ShiftState,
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

use harry_control_api::vehicle_data::{AdasObject, AdasSpline};

struct AdasVizRendererInner {
    renderer: Renderer,
    assets: VisualizationAssets,
    state: VisualizationState,
    car_type: CarVizObjectType,
    truck_type: CarVizObjectType,
    hov_type: CarVizObjectType,

    #[allow(dead_code)]
    string_arena: Vec<String>,

    start_time_instant: Instant,
    last_frame_time: Instant,
    current_dt: f32,
    frame_context: viz_framework::frame::FrameContext,

    eye_x: Spring,
    eye_y: Spring,
    eye_z: Spring,
    at_x: Spring,
    at_y: Spring,
    at_z: Spring,

    lane_opacity_spring: Spring,
    lane_engaged_spring: Spring,

    pub ego_speed: f32,
    pub ego_shift_state: ShiftState,
    pub ego_power_state: DriveUnitPowerState,
    pub ego_open_doors: bool,
    pub ego_open_trunk: bool,
    pub ego_turn_angle: f32,
    pub lateral_control_state: LateralControlSystemState,
    pub adas_objects: Vec<AdasObject>,
    pub adas_splines: Vec<harry_control_api::vehicle_data::AdasSpline>,
    pub adas_surfaces: Vec<harry_control_api::vehicle_data::AdasLaneSurface>,
    pub front_parking_sensors: Vec<f32>,
    pub rear_parking_sensors: Vec<f32>,
    pub show_sensors: bool,
}

/// The main renderer struct for the ADAS visualization.
pub struct AdasVizRenderer {
    inner: RefCell<AdasVizRendererInner>,
}

impl AdasVizRendererInner {
    fn new(resource_path: String) -> Result<Self, GlError> {
        let base_path = PathBuf::from(resource_path);
        let mut renderer = Renderer::new(
            |symbol| {
                let addr =
                    std::ffi::CString::new(symbol).expect("Failed to create CString from symbol");
                get_gl_proc_address(addr.to_str().expect("Failed to convert CString to str"))
                    as *const _
            },
            io::BufReader::new(
                File::open(base_path.join("field/ggx/specular.ktx2"))
                    .expect("Failed to open specular.ktx2"),
            ),
            io::BufReader::new(
                File::open(base_path.join("field/lambertian/diffuse.ktx2"))
                    .expect("Failed to open diffuse.ktx2"),
            ),
            io::BufReader::new(
                File::open(base_path.join("lut_ggx.bin")).expect("Failed to open lut_ggx.bin"),
            ),
        )
        .expect("Failed to initialize Renderer");

        renderer.set_msaa_samples(4);
        let models = renderer
            .load_model_collection(io::BufReader::new(
                File::open(base_path.join("visualization.modelcollection"))
                    .expect("Failed to open visualization.modelcollection"),
            ))
            .expect("Failed to load model collection");
        let metadata: viz_framework::AssetMetadata = serde_json::from_reader(
            File::open(base_path.join("asset_metadata.json"))
                .expect("Failed to open asset_metadata.json"),
        )
        .expect("Failed to parse asset_metadata.json");
        let mut string_arena = Vec::new();

        let mut get_car_viz_object_type = |name: &str| -> CarVizObjectType {
            let model = metadata.get_model(name).expect("Failed to get model from metadata");
            CarVizObjectType {
                index: model.index,
                width: model.width,
                height: model.height,
                length: model.length,
                opacity: model.opacity,
                material_customizations: model.material_customizations.clone().map(|mcs| {
                    mcs.into_iter()
                        .map(|mc| {
                            string_arena.push(mc.name);
                            // SAFETY: The strings live inside the arena which is owned by the renderer struct and never dropped early.
                            let arena_str: &'static str = unsafe {
                                std::mem::transmute(
                                    string_arena.last().expect("string_arena is empty").as_str(),
                                )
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
            .expect("Failed to create VisualizationAssets");
        let mut state = VisualizationState::new(ego_car_type);
        state.background_color = Color::from_u8s(0, 0, 0, 0);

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
            current_dt: 0.0,
            frame_context: viz_framework::frame::FrameContext::new(),
            eye_x: Spring::new(8.1, 100.0, 20.0),
            eye_y: Spring::new(2.0, 100.0, 20.0),
            eye_z: Spring::new(2.0, 100.0, 20.0),
            at_x: Spring::new(0.0, 100.0, 20.0),
            at_y: Spring::new(0.0, 100.0, 20.0),
            at_z: Spring::new(2.0, 100.0, 20.0),
            lane_opacity_spring: Spring::new(0.0, 400.0, 40.0),
            lane_engaged_spring: Spring::new(0.0, 400.0, 40.0),
            ego_speed: 0.0,
            ego_shift_state: ShiftState::D,
            ego_power_state: DriveUnitPowerState::On,
            ego_open_doors: false,
            ego_open_trunk: false,
            ego_turn_angle: 0.0,
            lateral_control_state: LateralControlSystemState::Available,
            adas_objects: Vec::new(),
            adas_splines: Vec::new(),
            adas_surfaces: Vec::new(),
            front_parking_sensors: Vec::new(),
            rear_parking_sensors: Vec::new(),
            show_sensors: false,
        })
    }

    fn map_object(&self, obj: &AdasObject) -> CarVizObject {
        use harry_control_api::vehicle_data::AdasObjectState;
        let obj_type = match obj.class_tag.as_str() {
            "Truck" => self.truck_type.clone(),
            "RoadMarking_HighOccupancyVehicle" => self.hov_type.clone(),
            _ => self.car_type.clone(),
        };

        let tracking_state = match obj.state {
            AdasObjectState::Normal
            | AdasObjectState::InBlindspotLeft
            | AdasObjectState::InBlindspotRight => {
                CarVizObjectTrackingState::Custom(0.7, 0.7, 0.7, obj.confidence)
            }
            AdasObjectState::Lead => CarVizObjectTrackingState::Lead,
            AdasObjectState::Warning => CarVizObjectTrackingState::WarnWithAlphaMask(254),
        };

        CarVizObject {
            id: obj.id,
            object_type: obj_type,
            tracking_state,
            lateral_offset: obj.position_x,
            longitudinal_offset: obj.position_z,
            ground_offset: obj.position_y,
            heading: obj.heading_rad.to_degrees(),
        }
    }

    fn map_spline(&self, spline: &AdasSpline) -> LaneBoundary {
        use harry_control_api::vehicle_data::{AdasLineType, AdasSplineState};
        use oem_signals_reference::models::adas::LineType;

        let mut b = LaneBoundary::new(spline.points.clone(), spline.width);
        let color = match spline.state {
            AdasSplineState::Warning => Color::from_u8s(255, 0, 0, 255), // Red
            AdasSplineState::Active => Color::from_u8s(78, 126, 168, 255), // Blue
            AdasSplineState::Normal => match spline.semantic_tag.as_str() {
                "LaneBoundaryLeft" | "LaneBoundaryRight" => Color::from_u8s(180, 180, 180, 255), // Solid grey
                _ => Color::from_u8s(180, 180, 180, 80), // Distant/Outer grey
            },
        };
        let line_type = match spline.line_type {
            AdasLineType::Solid => LineType::Solid,
            AdasLineType::Dashed(len) => LineType::Dashed(len),
            AdasLineType::DoubleSolid => LineType::DoubleSolid,
            AdasLineType::BottsDots => LineType::BottsDots,
        };

        b = b.color(color).line_type(line_type);
        b
    }

    fn map_surface(
        &self,
        surface: &harry_control_api::vehicle_data::AdasLaneSurface,
    ) -> LaneSurface {
        let color = if surface.is_active {
            Color::from_u8s(78, 126, 168, 60)
        } else {
            Color::from_u8s(0, 0, 0, 0)
        };
        // Note: The underlying graphics engine expects the points in (Right, Left) order
        // to generate the correct counter-clockwise winding for the polygon.
        LaneSurface::new(surface.right_points.clone(), surface.left_points.clone()).color(color)
    }
}

impl GLContent for AdasVizRenderer {
    fn animate(&mut self) {
        let mut inner_mut = self.inner.borrow_mut();
        let inner = &mut *inner_mut;
        let now = Instant::now();
        let dt_duration = now.duration_since(inner.last_frame_time);
        inner.last_frame_time = now;
        inner.current_dt = dt_duration.as_secs_f32();

        inner.show_sensors = inner.ego_shift_state == ShiftState::R
            || (inner.ego_shift_state == ShiftState::D && inner.ego_speed < 2.2352);

        let ego_model = &inner.assets.models[inner.state.ego_model_info.index];
        let ego_bounds = ego_model.bounding_box();
        let ego_scale = inner.state.ego_model_info.width / (ego_bounds.max[0] - ego_bounds.min[0]);
        let car_length = (ego_bounds.max[2] - ego_bounds.min[2]) * ego_scale;
        let car_height = (ego_bounds.max[1] - ego_bounds.min[1]) * ego_scale;

        let mid_z = ((ego_bounds.min[2] + ego_bounds.max[2]) / 2.0 + ego_bounds.max[2]) * ego_scale;

        let (eye_target_pos, at_target_pos) = match (inner.ego_power_state, inner.ego_shift_state) {
            (DriveUnitPowerState::On, ShiftState::P) => {
                ([0.0, car_length * 1.1, mid_z], [0.0, 0.0, mid_z + 0.05])
            }
            (DriveUnitPowerState::On, ShiftState::D) => {
                if inner.show_sensors {
                    ([0.0, car_length * 2.5, mid_z], [0.0, 0.0, mid_z + 0.05])
                } else {
                    (
                        [0.0, car_height * 2.0, -car_length * 0.8],
                        [0.0, car_height * 0.75, car_length * 1.2],
                    )
                }
            }
            (DriveUnitPowerState::On, ShiftState::R) => {
                let z_aim = mid_z - car_length * 0.25;
                ([0.0, car_length * 2.0, z_aim], [0.0, 0.0, z_aim + 0.05])
            }
            _ => (
                [car_length * 1.4, car_height * 1.4, mid_z + car_length * 0.8],
                [-car_length * 0.1, car_height * 0.4, mid_z],
            ),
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

        let lane_opacity_target = if inner.show_sensors
            || inner.lateral_control_state == LateralControlSystemState::Unavailable
        {
            0.0
        } else {
            1.0
        };
        let lane_engaged_target =
            if inner.lateral_control_state == LateralControlSystemState::Engaged {
                1.0
            } else {
                0.0
            };

        inner.lane_opacity_spring.set_target(lane_opacity_target);
        inner.lane_engaged_spring.set_target(lane_engaged_target);
        inner.lane_opacity_spring.update(dt_duration);
        inner.lane_engaged_spring.update(dt_duration);
    }

    unsafe fn render(&self, width: u32, height: u32) {
        let mut inner_mut = self.inner.borrow_mut();
        let inner = &mut *inner_mut;
        inner.renderer.viewport(width, height);
        let elapsed = inner.start_time_instant.elapsed().as_secs_f32();

        let (front_sensors, rear_sensors) = if inner.show_sensors {
            (&inner.front_parking_sensors as &[f32], &inner.rear_parking_sensors as &[f32])
        } else {
            (&[] as &[f32], &[] as &[f32])
        };

        update_assets(
            &mut inner.assets,
            &mut inner.renderer,
            front_sensors,
            rear_sensors,
            inner.current_dt,
        );

        inner.state.ego_customizations = EgoCustomizations::new()
            .body_paint(Some(oem_signals_reference::models::adas::CarVizBodyPaint {
                color: (173, 216, 230),
                metallic: 0.5,
                roughness: 0.5,
            }))
            .steering_angle(inner.ego_turn_angle)
            .light_state(LightState::default())
            .body_state(BodyState {
                door_state_driver: if inner.ego_open_doors {
                    DoorStatus::Open
                } else {
                    DoorStatus::Closed
                },
                door_state_passenger: if inner.ego_open_doors {
                    DoorStatus::Open
                } else {
                    DoorStatus::Closed
                },
                door_state_rl: if inner.ego_open_doors {
                    DoorStatus::Open
                } else {
                    DoorStatus::Closed
                },
                door_state_rr: if inner.ego_open_doors {
                    DoorStatus::Open
                } else {
                    DoorStatus::Closed
                },
                door_state_rear_trunk: if inner.ego_open_trunk {
                    DoorStatus::Open
                } else {
                    DoorStatus::Closed
                },
                door_state_front_trunk: DoorStatus::Closed,
            })
            .seatbelt_state(true, SeatbeltState::default());

        let mut lines = vec![];
        for spline in &inner.adas_splines {
            lines.push(inner.map_spline(spline));
        }
        let mut surfaces = vec![];
        for surface in &inner.adas_surfaces {
            surfaces.push(inner.map_surface(surface));
        }
        let mut cars = vec![];
        for obj in &inner.adas_objects {
            cars.push(inner.map_object(obj));
        }

        inner.frame_context.begin_frame();
        let mut frame = viz_framework::Frame::new(&mut inner.renderer, &mut inner.frame_context);

        let signals = FilteredVehicleSignals {
            speed: inner.ego_speed,
            steering_angle: inner.ego_turn_angle,
            lanes: RoadLanes {
                lanes: surfaces,
                lines,
                front_lane_view_range: 50.0,
                line_offset: if inner.ego_speed > 0.0 {
                    (inner.ego_speed.min(20.0) * elapsed) % 8.0
                } else {
                    0.0
                },
                ..Default::default()
            },
            objects: cars,
            shift_state: inner.ego_shift_state,
            body_state: BodyState {
                door_state_driver: if inner.ego_open_doors {
                    DoorStatus::Open
                } else {
                    DoorStatus::Closed
                },
                door_state_passenger: if inner.ego_open_doors {
                    DoorStatus::Open
                } else {
                    DoorStatus::Closed
                },
                door_state_rl: if inner.ego_open_doors {
                    DoorStatus::Open
                } else {
                    DoorStatus::Closed
                },
                door_state_rr: if inner.ego_open_doors {
                    DoorStatus::Open
                } else {
                    DoorStatus::Closed
                },
                door_state_rear_trunk: if inner.ego_open_trunk {
                    DoorStatus::Open
                } else {
                    DoorStatus::Closed
                },
                door_state_front_trunk: DoorStatus::Closed,
            },
            ..Default::default()
        };

        use oem_signals_reference::models::core::{BlindspotState, Blindspots};
        let mut blindspots = Blindspots::default();
        for obj in &inner.adas_objects {
            if obj.state == harry_control_api::vehicle_data::AdasObjectState::InBlindspotLeft {
                blindspots.left = BlindspotState::Warn;
            } else if obj.state
                == harry_control_api::vehicle_data::AdasObjectState::InBlindspotRight
            {
                blindspots.right = BlindspotState::Warn;
            }
        }

        visualization_function(
            &mut frame,
            &signals,
            &inner.assets,
            &blindspots,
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

        let ego_model = &inner.assets.models[inner.state.ego_model_info.index];
        let ego_bounds = ego_model.bounding_box();
        let ego_scale = inner.state.ego_model_info.width / (ego_bounds.max[0] - ego_bounds.min[0]);
        let car_length = (ego_bounds.max[2] - ego_bounds.min[2]) * ego_scale;

        let mut eye_pos = glam::Vec3::new(inner.eye_x.value, inner.eye_y.value, inner.eye_z.value);
        let mut look_at_target =
            glam::Vec3::new(inner.at_x.value, inner.at_y.value, inner.at_z.value);

        let is_standard_drive_view = inner.ego_power_state == DriveUnitPowerState::On
            && inner.ego_shift_state == ShiftState::D
            && !inner.show_sensors;

        if is_standard_drive_view {
            let base_z_offset = car_length * -0.1;
            let base_target_z_offset = car_length * -0.3;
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
    /// Initializes the renderer.
    /// # Safety
    /// A valid GL context must be current on the calling thread.
    pub unsafe fn init(resource_path: String) -> Result<Self, GlError> {
        let inner = AdasVizRendererInner::new(resource_path)?;
        Ok(Self { inner: RefCell::new(inner) })
    }

    /// Updates the ADAS objects to be rendered.
    pub fn update_adas_objects(&self, objects: Vec<AdasObject>) {
        self.inner.borrow_mut().adas_objects = objects;
    }

    /// Updates the ADAS splines to be rendered.
    pub fn update_adas_splines(&self, splines: Vec<AdasSpline>) {
        self.inner.borrow_mut().adas_splines = splines;
    }

    /// Updates the ADAS lane surfaces to be rendered.
    pub fn update_adas_surfaces(
        &self,
        surfaces: Vec<harry_control_api::vehicle_data::AdasLaneSurface>,
    ) {
        self.inner.borrow_mut().adas_surfaces = surfaces;
    }

    /// Updates the global ADAS system state.
    pub fn update_adas_system_state(
        &self,
        state: harry_control_api::vehicle_data::AdasSystemState,
    ) {
        use harry_control_api::vehicle_data::LateralControlState;
        self.inner.borrow_mut().lateral_control_state = match state.lateral_control_state {
            LateralControlState::Unavailable => {
                oem_signals_reference::models::core::LateralControlSystemState::Unavailable
            }
            LateralControlState::Available => {
                oem_signals_reference::models::core::LateralControlSystemState::Available
            }
            LateralControlState::Engaged => {
                oem_signals_reference::models::core::LateralControlSystemState::Engaged
            }
        };
    }

    /// Updates the parking sensors.
    pub fn update_adas_parking_sensors(&self, front: Vec<f32>, rear: Vec<f32>) {
        let mut inner = self.inner.borrow_mut();
        inner.front_parking_sensors = front;
        inner.rear_parking_sensors = rear;
    }

    /// Updates the ego car's speed and gear for camera positioning.
    pub fn update_ego_state(&self, speed: f32, gear_str: &str, open_doors: bool, open_trunk: bool) {
        let mut inner = self.inner.borrow_mut();
        inner.ego_speed = speed;
        inner.ego_open_doors = open_doors;
        inner.ego_open_trunk = open_trunk;
        inner.ego_shift_state = match gear_str {
            "P" => oem_signals_reference::models::core::ShiftState::P,
            "R" => oem_signals_reference::models::core::ShiftState::R,
            "N" => oem_signals_reference::models::core::ShiftState::N,
            "D" => oem_signals_reference::models::core::ShiftState::D,
            _ => oem_signals_reference::models::core::ShiftState::D,
        };

        // If the car is in Park, assume the drive unit is off (triggering the beauty view).
        inner.ego_power_state =
            if inner.ego_shift_state == oem_signals_reference::models::core::ShiftState::P {
                oem_signals_reference::models::core::DriveUnitPowerState::Off
            } else {
                oem_signals_reference::models::core::DriveUnitPowerState::On
            };
    }
}
