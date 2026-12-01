/*
 * Copyright (C) 2026 The Android Open Source Project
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

use crate::impress_renderer::ego_animator::quat_from_euler;
use harry_control_api::vehicle_data::{AdasObject, AdasObjectState};
use impress::{Float3, Float4, Material, Node, View};
use std::sync::{Arc, Mutex};

/// Minimum object confidence score (0.0 to 1.0) required for a traffic entity to be visible.
pub const MIN_OBJECT_CONFIDENCE: f32 = 0.05;

/// Container holding cached 3D node and material override handles for a surround traffic entity.
pub struct TrafficEntityNode {
    /// Pooled root scene node for this traffic entity.
    pub node: Node,
    /// Active telemetry object ID assigned to this pooled node.
    pub active_id: Option<u64>,
    /// Currently loaded vehicle class tag (e.g. "car", "truck").
    pub loaded_class_tag: String,
    /// Last applied ADAS object tracking state (e.g. Normal, Lead, Warning).
    pub last_state: Option<AdasObjectState>,
    /// Thread-safe store tracking the latest requested class tag to prevent async load races.
    pub expected_class_tag: Arc<Mutex<String>>,
    /// Active 3D glTF model child node handle.
    pub model_child_node: Arc<Mutex<Option<Node>>>,
    /// Material handle for vehicle body paint.
    pub body_paint_material: Arc<Mutex<Option<Material>>>,
}

/// Feature module managing pooled dynamic surround traffic entity nodes.
pub struct TrafficEntityPool {
    /// Pooled traffic entity nodes.
    pub nodes: Vec<TrafficEntityNode>,
    /// Telemetry objects received for surround traffic.
    pub adas_objects: Vec<AdasObject>,
}

impl Default for TrafficEntityPool {
    fn default() -> Self {
        Self::new()
    }
}

impl TrafficEntityPool {
    /// Creates a default `TrafficEntityPool`.
    pub fn new() -> Self {
        Self { nodes: Vec::new(), adas_objects: Vec::new() }
    }

    /// Maps an ADAS object class tag to its corresponding glTF model filename.
    fn model_filename_for_class(class_tag: &str) -> &'static str {
        match class_tag {
            "Truck" | "truck" => "vehicles/generic-truck.glb",
            "PickupTruck" | "pickup-truck" => "vehicles/pickup-truck.glb",
            "SUV" | "suv" => "vehicles/suv.glb",
            "Pedestrian" | "pedestrian" | "Worker" => "vehicles/pedestrian.glb",
            "Bus" | "bus" => "vehicles/bus.glb",
            "Semi" | "semi" => "vehicles/semi.glb",
            "Van" | "van" => "vehicles/van.glb",
            "RoadMarking_HighOccupancyVehicle" => "road_markings/hov.glb",
            _ => "vehicles/generic-car.glb",
        }
    }

    /// Computes dynamic model scale factor from AssetMetadata target width vs in-engine GLB width.
    // TODO(b/548685974): Derive GLB model extents dynamically from asset metadata
    // or model accessors.
    // instead of hardcoding effective GLB width overrides and scale factors.
    pub fn calculate_model_scale(
        class_tag: &str,
        metadata_opt: Option<&viz_framework::AssetMetadata>,
    ) -> f32 {
        if let Some(meta) = metadata_opt {
            if let Some(model_meta) = meta.get_model(class_tag) {
                // effective_glb_width is the loaded model width after internal GLTF node transforms
                let effective_glb_width = match class_tag {
                    // 0.01736 raw vertex width * 16.3977 internal GLTF node scale
                    "RoadMarking_HighOccupancyVehicle" => 0.2847,
                    "EGO" => 2.407,
                    _ => model_meta.width,
                };
                if effective_glb_width > 0.0001 {
                    return model_meta.width / effective_glb_width;
                }
            }
        }
        match class_tag {
            "RoadMarking_HighOccupancyVehicle" => 4.215,
            "EGO" => 0.91385,
            _ => 1.0,
        }
    }

    /// Synchronizes surround traffic vehicle 3D node transforms, visibility, and pool capacity.
    pub fn update(
        &mut self,
        view_opt: Option<&View>,
        scene_root_opt: Option<&Node>,
        file_url_base: &str,
        metadata_opt: Option<&viz_framework::AssetMetadata>,
    ) {
        let req_count = self.adas_objects.len();
        if let (Some(v), Some(r)) = (view_opt, scene_root_opt) {
            // Expand pool capacity if needed
            while self.nodes.len() < req_count {
                if let Some(t_node) = v.create_node() {
                    t_node.set_parent(r);
                    t_node.set_enabled(false);
                    self.nodes.push(TrafficEntityNode {
                        node: t_node,
                        active_id: None,
                        loaded_class_tag: String::new(),
                        last_state: None,
                        expected_class_tag: Arc::new(Mutex::new(String::new())),
                        model_child_node: Arc::new(Mutex::new(None)),
                        body_paint_material: Arc::new(Mutex::new(None)),
                    });
                } else {
                    break;
                }
            }

            // Sync models, position, orientation, and visibility
            for (i, obj) in self.adas_objects.iter().enumerate() {
                if i >= self.nodes.len() {
                    break;
                }
                let node_entry = &mut self.nodes[i];
                let t_node = node_entry.node;

                let mut class_tag_changed = false;

                // Load or update model if class tag changed
                if node_entry.loaded_class_tag != obj.class_tag {
                    class_tag_changed = true;
                    // Disable existing child model node directly to prevent model stacking
                    if let Ok(guard) = node_entry.model_child_node.lock() {
                        if let Some(ref old_child) = *guard {
                            old_child.set_enabled(false);
                        }
                    }

                    let filename = Self::model_filename_for_class(&obj.class_tag);
                    let traffic_model_url = format!("{file_url_base}/{filename}");
                    let scale = Self::calculate_model_scale(&obj.class_tag, metadata_opt);

                    let req_tag = obj.class_tag.clone();
                    if let Ok(mut lock) = node_entry.expected_class_tag.lock() {
                        *lock = req_tag.clone();
                    }

                    let expected_tag_store = Arc::clone(&node_entry.expected_class_tag);
                    let child_store = Arc::clone(&node_entry.model_child_node);
                    let paint_store = Arc::clone(&node_entry.body_paint_material);

                    if let Some(future_traffic) = v.load_model(&traffic_model_url) {
                        future_traffic.keep_alive_by_node(&t_node);
                        future_traffic.then(v, move |result, _view| {
                            if let Ok(model_node) = result {
                                let current_expected = expected_tag_store
                                    .lock()
                                    .map(|g| g.clone())
                                    .unwrap_or_default();
                                if current_expected == req_tag {
                                    model_node.set_parent(&t_node);
                                    model_node.set_local_position(Float3 {
                                        x: 0.0,
                                        y: 0.0,
                                        z: 0.0,
                                    });
                                    model_node.set_local_scale(Float3 {
                                        x: scale,
                                        y: scale,
                                        z: scale,
                                    });
                                    model_node.set_enabled(t_node.is_enabled());

                                    if let Some(renderer) = model_node.get_gltf_renderer() {
                                        let mats = renderer.get_materials_by_name();
                                        let paint = mats
                                            .get("body_paint")
                                            .cloned()
                                            .or_else(|| renderer.get_materials().first().cloned());
                                        if let Ok(mut lock) = paint_store.lock() {
                                            *lock = paint;
                                        }
                                    }
                                    if let Ok(mut lock) = child_store.lock() {
                                        *lock = Some(model_node);
                                    }
                                } else {
                                    model_node.set_enabled(false);
                                }
                            }
                        });
                    }
                    node_entry.loaded_class_tag = obj.class_tag.clone();
                }

                // Apply material overrides only when object state or model changes
                if class_tag_changed || node_entry.last_state != Some(obj.state) {
                    let (color_tint, emissive, metallic, roughness) = match obj.state {
                        AdasObjectState::Lead => (
                            Float4 { x: 0.1, y: 0.2, z: 0.9, w: 1.0 },
                            Float3 { x: 0.0, y: 0.0, z: 0.0 },
                            0.0,
                            0.8,
                        ),
                        AdasObjectState::Warning => (
                            Float4 { x: 1.0, y: 0.0, z: 0.0, w: 1.0 },
                            Float3 { x: 0.8, y: 0.0, z: 0.0 },
                            0.0,
                            0.3,
                        ),
                        _ => (
                            Float4 { x: 0.7, y: 0.7, z: 0.7, w: 1.0 },
                            Float3 { x: 0.0, y: 0.0, z: 0.0 },
                            0.0,
                            0.3,
                        ),
                    };

                    if let Ok(guard) = node_entry.body_paint_material.lock() {
                        if let Some(ref mat) = *guard {
                            mat.set_parameter_float4("baseColorFactor", color_tint);
                            mat.set_parameter_float3("emissiveFactor", emissive);
                            mat.set_parameter_float("metallicFactor", metallic);
                            mat.set_parameter_float("roughnessFactor", roughness);
                        }
                    }
                    node_entry.last_state = Some(obj.state);
                }

                node_entry.active_id = Some(obj.id);
                node_entry.node.set_local_position(Float3 {
                    x: obj.position_x,
                    y: obj.position_y,
                    z: obj.position_z,
                });
                node_entry.node.set_local_rotation(quat_from_euler(obj.heading_rad, 0.0, 0.0));
                node_entry.node.set_enabled(obj.confidence > MIN_OBJECT_CONFIDENCE);
            }
        }

        // Disable unused pooled nodes
        for i in req_count..self.nodes.len() {
            self.nodes[i].active_id = None;
            self.nodes[i].node.set_enabled(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_traffic_entity_pool_object_sync() {
        let mut pool = TrafficEntityPool::new();
        pool.adas_objects.push(AdasObject {
            id: 101,
            position_x: 3.5,
            position_y: 0.0,
            position_z: 20.0,
            heading_rad: 0.0,
            state: harry_control_api::vehicle_data::AdasObjectState::Lead,
            class_tag: "car".to_string(),
            confidence: 1.0,
        });

        assert_eq!(pool.adas_objects.len(), 1);
        assert_eq!(pool.nodes.len(), 0);
        pool.update(None, None, "file://test", None);
        assert_eq!(pool.nodes.len(), 0);
    }
}
