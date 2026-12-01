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

use impress::material::{LightingModel, Spec};
use impress::{
    Float3, Material, Mesh, MeshData, Node, View, VERTEX_ATTRIBUTE_COLOR,
    VERTEX_ATTRIBUTE_POSITION, VERTEX_ATTRIBUTE_TANGENTS, VERTEX_ATTRIBUTE_UV0,
    VERTEX_ATTRIBUTE_UV1,
};

/// Single vertex structure matching Impress C++ FFI unlit procedural spline vertex layout
/// (60 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SplineVertex {
    /// 3D position (X, Y, Z) in meters.
    pub position: [f32; 3],
    /// Packed tangent frame (Quat / Normal vector).
    pub tangents: [f32; 4],
    /// Color attribute (RGBA).
    pub color: [f32; 4],
    /// Primary texture coordinate (U, V).
    pub uv0: [f32; 2],
    /// Secondary texture coordinate (U, V).
    pub uv1: [f32; 2],
}

use std::sync::{Arc, Mutex};

/// Computes the valid unit tangent space quaternion for +Y up normal vector.
pub fn up_tangent_quat() -> [f32; 4] {
    let q = impress::normal_to_tangent(Float3 { x: 0.0, y: 1.0, z: 0.0 });
    [q.x, q.y, q.z, q.w]
}

/// Container managing dynamic procedural spline geometry resources.
pub struct DynamicSplineMesh {
    /// Active CPU MeshData staging buffer.
    pub mesh_data: Option<MeshData>,
    /// Active GPU Mesh handle.
    pub mesh: Option<Mesh>,
    /// Scene node associated with this spline mesh renderer.
    pub node: Node,
    /// Shared unlit transparent material applied to the spline mesh renderer.
    pub unlit_material: Arc<Mutex<Option<Material>>>,
    /// Maximum vertex capacity currently allocated in `mesh_data`.
    pub capacity_vertices: i32,
    /// Maximum index capacity currently allocated in `mesh_data`.
    pub capacity_indices: i32,
}

impl DynamicSplineMesh {
    /// Allocates CPU `MeshData` staging buffers and GPU `Mesh` resources.
    pub fn new(view: &View, max_vertices: i32, max_indices: i32, y_elevation: f32) -> Option<Self> {
        let node = view.create_node()?;
        node.set_local_position(Float3 { x: 0.0, y: y_elevation, z: 0.0 });

        let _renderer = node.add_mesh_renderer(1)?;

        let spec = Spec {
            lighting_model: LightingModel::IMPRESS_GLTF_MATERIAL_LIGHTING_MODEL_UNLIT,
            blend_mode: impress::material::BlendMode::IMPRESS_GLTF_MATERIAL_BLEND_MODE_TRANSPARENT,
            double_sided_mode: impress::material::DoubleSidedMode::
                IMPRESS_GLTF_MATERIAL_DOUBLE_SIDED_MODE_DOUBLE_SIDED,
            ..Default::default()
        };

        let node_clone = node.clone();
        let unlit_material = Arc::new(Mutex::new(None));
        let mat_store = Arc::clone(&unlit_material);

        if let Some(future) = view.load_gltf_material(spec) {
            future.keep_alive_by_node(&node);
            future.then(view, move |result, _view| match result {
                Ok(mat) => {
                    log::trace!(
                        "[DynamicSplineMesh] Unlit material successfully loaded \
                            and applied to slot 0!"
                    );
                    if let Some(r) = node_clone.get_mesh_renderer() {
                        r.set_material(&mat, 0);
                    }
                    if let Ok(mut lock) = mat_store.lock() {
                        *lock = Some(mat);
                    }
                }
                Err(err) => {
                    log::error!("[DynamicSplineMesh] Failed to load unlit material: {}", err);
                }
            });
        } else {
            log::warn!("[DynamicSplineMesh] view.load_gltf_material returned None!");
        }

        let flags = VERTEX_ATTRIBUTE_POSITION
            | VERTEX_ATTRIBUTE_TANGENTS
            | VERTEX_ATTRIBUTE_COLOR
            | VERTEX_ATTRIBUTE_UV0
            | VERTEX_ATTRIBUTE_UV1;

        let (mesh_data, mesh) = if max_vertices > 0 && max_indices > 0 {
            let md = MeshData::new(view, max_vertices, max_indices, flags);
            let m = md.as_ref().and_then(|data| Mesh::new(view, data));
            if let (Some(ref r), Some(ref m_ref)) = (node.get_mesh_renderer(), m.as_ref()) {
                r.set_mesh(m_ref, 0);
            }
            (md, m)
        } else {
            (None, None)
        };

        Some(Self {
            mesh_data,
            mesh,
            node,
            unlit_material,
            capacity_vertices: max_vertices,
            capacity_indices: max_indices,
        })
    }

    /// Uploads updated CPU vertex and index buffers to GPU memory.
    pub fn update(&mut self, view: &View, vertices: &[SplineVertex], indices: &[u32]) {
        if vertices.is_empty() || indices.is_empty() {
            self.node.set_enabled(false);
            return;
        }

        let req_verts = vertices.len() as i32;
        let req_indices = indices.len() as i32;

        let flags = VERTEX_ATTRIBUTE_POSITION
            | VERTEX_ATTRIBUTE_TANGENTS
            | VERTEX_ATTRIBUTE_COLOR
            | VERTEX_ATTRIBUTE_UV0
            | VERTEX_ATTRIBUTE_UV1;

        // Re-allocate buffers if input size exceeds current capacity or if handles are missing
        if self.mesh_data.is_none()
            || self.mesh.is_none()
            || req_verts > self.capacity_vertices
            || req_indices > self.capacity_indices
        {
            let new_cap_verts = req_verts.max(self.capacity_vertices * 2).max(64);
            let new_cap_indices = req_indices.max(self.capacity_indices * 2).max(128);

            if let Some(md) = MeshData::new(view, new_cap_verts, new_cap_indices, flags) {
                let m = Mesh::new(view, &md);
                if let (Some(ref r), Some(ref m_ref)) = (self.node.get_mesh_renderer(), m.as_ref())
                {
                    r.set_mesh(m_ref, 0);
                }
                self.mesh_data = Some(md);
                self.mesh = m;
                self.capacity_vertices = new_cap_verts;
                self.capacity_indices = new_cap_indices;
            }
        }

        // Perform in-place update of GPU mesh data
        if let (Some(ref md), Some(ref m)) = (&self.mesh_data, &self.mesh) {
            md.update_vertices(0, 0, vertices);
            md.update_indices(0, indices);
            m.update(md);

            if let Some(renderer) = self.node.get_mesh_renderer() {
                renderer.set_mesh(m, 0);
                if let Ok(lock) = self.unlit_material.lock() {
                    if let Some(ref mat) = *lock {
                        renderer.set_material(mat, 0);
                    }
                }
            }
            self.node.set_enabled(true);
        }

        static DIAG_COUNTER: std::sync::atomic::AtomicUsize =
            std::sync::atomic::AtomicUsize::new(0);
        if DIAG_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 60 == 0 {
            let v0 = &vertices[0];
            let v_last = &vertices[vertices.len() - 1];
            log::trace!(
                "[DIAGNOSTIC] SplineMesh updated: {} verts, {} indices | First pos: \
                ({:.2}, {:.2}, {:.2}) | Last pos: ({:.2}, {:.2}, {:.2})",
                vertices.len(),
                indices.len(),
                v0.position[0],
                v0.position[1],
                v0.position[2],
                v_last.position[0],
                v_last.position[1],
                v_last.position[2]
            );
        }
    }
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Computes CPU vertex alpha baking matching legacy shader rear fade and view range fade 1:1.
pub fn compute_distance_fade_alpha(z_position: f32, base_alpha: f32, cutoff_dist: f32) -> f32 {
    let abs_z = z_position.abs();

    // 1. Rear fade (matches u_RearFadeStart = 0.0, u_RearFadeEnd = 3.0 in lane_line.frag)
    let rear_fade_start = 0.0f32;
    let rear_fade_end = 3.0f32;
    let rear_opacity = if abs_z < rear_fade_start {
        0.0
    } else if abs_z >= rear_fade_end {
        1.0
    } else {
        let norm_val = (abs_z - rear_fade_start) / (rear_fade_end - rear_fade_start);
        smoothstep(0.0, 1.0, norm_val)
    };

    // 2. View range fade (matches smoothstep(0.0, 4.0, u_AlphaCutoff - abs(z)) in lane_line.frag)
    let view_range_opacity = smoothstep(0.0, 4.0, cutoff_dist - abs_z);

    let alpha = base_alpha * rear_opacity.min(view_range_opacity);
    alpha.clamp(0.0, 1.0)
}

use harry_control_api::vehicle_data::AdasLineType;

/// Tessellates a 2D/3D spline curve into CPU vertex attributes with baked distance-fade opacity
/// and dynamic dash offset.
pub fn build_spline_ribbon_vertices(
    points: &[(f32, f32)],
    width: f32,
    base_color: [f32; 4],
    line_type: &AdasLineType,
    dash_offset: f32,
    cutoff_dist: f32,
) -> (Vec<SplineVertex>, Vec<u32>) {
    if points.len() < 2 {
        return (Vec::new(), Vec::new());
    }

    let mut vertices = Vec::with_capacity(points.len() * 2);
    let mut indices = Vec::with_capacity((points.len() - 1) * 6);
    let half_w = width * 0.5;

    let tangents = up_tangent_quat();

    let mut dists = Vec::with_capacity(points.len());
    dists.push(0.0f32);
    let mut total_dist = 0.0f32;
    for i in 1..points.len() {
        let dx = points[i].0 - points[i - 1].0;
        let dz = points[i].1 - points[i - 1].1;
        total_dist += (dx * dx + dz * dz).sqrt();
        dists.push(total_dist);
    }

    let dash_len_opt = match line_type {
        AdasLineType::Dashed(len) => Some((*len as f32).max(1.0)),
        _ => None,
    };

    for (i, p) in points.iter().enumerate() {
        let x = p.0;
        let z = p.1;

        let alpha = compute_distance_fade_alpha(z, base_color[3], cutoff_dist);
        let vertex_color = [base_color[0], base_color[1], base_color[2], alpha];
        let v_coord = if total_dist > 0.0001 { dists[i] / total_dist } else { 0.0 };

        vertices.push(SplineVertex {
            position: [x - half_w, 0.0, z],
            tangents,
            color: vertex_color,
            uv0: [0.0, v_coord],
            uv1: [0.0, 0.0],
        });
        vertices.push(SplineVertex {
            position: [x + half_w, 0.0, z],
            tangents,
            color: vertex_color,
            uv0: [1.0, v_coord],
            uv1: [0.0, 0.0],
        });

        if i > 0 {
            let is_dash_gap = if let Some(dash_len) = dash_len_opt {
                let mid_dist = (dists[i - 1] + dists[i]) * 0.5;
                let cycle = dash_len * 2.0;
                let phase = (mid_dist + dash_offset) % cycle;
                phase >= dash_len
            } else {
                false
            };

            if !is_dash_gap {
                let base_idx = ((i - 1) * 2) as u32;
                // Counter-clockwise winding order for +Y upward facing normal
                indices.push(base_idx);
                indices.push(base_idx + 2);
                indices.push(base_idx + 1);

                indices.push(base_idx + 1);
                indices.push(base_idx + 2);
                indices.push(base_idx + 3);
            }
        }
    }

    (vertices, indices)
}

/// Tessellates a lane highlight surface (left & right splines) into CPU vertex attributes.
pub fn build_surface_ribbon_vertices(
    left_points: &[(f32, f32)],
    right_points: &[(f32, f32)],
    base_color: [f32; 4],
    cutoff_dist: f32,
) -> (Vec<SplineVertex>, Vec<u32>) {
    let count = left_points.len().min(right_points.len());
    if count < 2 {
        return (Vec::new(), Vec::new());
    }

    let mut vertices = Vec::with_capacity(count * 2);
    let mut indices = Vec::with_capacity((count - 1) * 6);
    let tangents = up_tangent_quat();

    for i in 0..count {
        let lp = left_points[i];
        let rp = right_points[i];

        let avg_z = (lp.1 + rp.1) * 0.5;
        let alpha = compute_distance_fade_alpha(avg_z, base_color[3], cutoff_dist);
        let vertex_color = [base_color[0], base_color[1], base_color[2], alpha];

        vertices.push(SplineVertex {
            position: [lp.0, 0.0, lp.1],
            tangents,
            color: vertex_color,
            uv0: [0.0, i as f32 / count as f32],
            uv1: [0.0, 0.0],
        });
        vertices.push(SplineVertex {
            position: [rp.0, 0.0, rp.1],
            tangents,
            color: vertex_color,
            uv0: [1.0, i as f32 / count as f32],
            uv1: [0.0, 0.0],
        });

        if i > 0 {
            let base_idx = ((i - 1) * 2) as u32;
            // Counter-clockwise winding order for +Y upward facing normal
            indices.push(base_idx);
            indices.push(base_idx + 2);
            indices.push(base_idx + 1);

            indices.push(base_idx + 1);
            indices.push(base_idx + 2);
            indices.push(base_idx + 3);
        }
    }

    (vertices, indices)
}

/// Tessellates a blindspot warning surface into a 16x8 grid mesh with exact radial spatial
/// distance fade.
pub fn build_gradient_surface_ribbon_vertices(
    inner_x: f32,
    outer_x: f32,
    min_z: f32,
    max_z: f32,
    base_color: [f32; 4],
    cutoff_dist: f32,
) -> (Vec<SplineVertex>, Vec<u32>) {
    let steps_z = 16;
    let steps_x = 8;
    let mut vertices = Vec::with_capacity((steps_z + 1) * (steps_x + 1));
    let mut indices = Vec::with_capacity(steps_z * steps_x * 6);
    let tangents = up_tangent_quat();

    // Front-inner corner is the focal origin (near side mirror)
    let origin_x = inner_x;
    let origin_z = max_z;
    let max_dist = (outer_x - inner_x).abs().max(0.1);

    for iz in 0..=steps_z {
        let t_z = iz as f32 / steps_z as f32;
        let z = min_z + (max_z - min_z) * t_z;

        for ix in 0..=steps_x {
            let t_x = ix as f32 / steps_x as f32;
            let x = inner_x + (outer_x - inner_x) * t_x;

            let dist = (x - origin_x).hypot(z - origin_z);
            let norm_dist = (dist / max_dist).clamp(0.0, 1.0);
            let radial_alpha = 1.0 - norm_dist;

            let dist_fade = compute_distance_fade_alpha(z, base_color[3], cutoff_dist);
            let alpha = dist_fade * radial_alpha;

            let vertex_color = [base_color[0], base_color[1], base_color[2], alpha];

            vertices.push(SplineVertex {
                position: [x, 0.0, z],
                tangents,
                color: vertex_color,
                uv0: [t_x, t_z],
                uv1: [0.0, 0.0],
            });
        }
    }

    // Grid triangles (counter-clockwise winding for +Y upward normal)
    let stride = (steps_x + 1) as u32;
    for iz in 0..steps_z {
        for ix in 0..steps_x {
            let row1 = iz as u32 * stride + ix as u32;
            let row2 = (iz + 1) as u32 * stride + ix as u32;

            if inner_x < outer_x {
                // Left side or positive X: CCW order
                indices.push(row1);
                indices.push(row2);
                indices.push(row1 + 1);

                indices.push(row1 + 1);
                indices.push(row2);
                indices.push(row2 + 1);
            } else {
                // Right side or negative X: CCW order
                indices.push(row1);
                indices.push(row1 + 1);
                indices.push(row2);

                indices.push(row1 + 1);
                indices.push(row2 + 1);
                indices.push(row2);
            }
        }
    }

    (vertices, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dynamic_spline_mesh_and_surface_streaming() {
        let points = vec![(0.0, 0.0), (0.0, 10.0), (1.0, 20.0)];
        let (vertices, indices) = build_spline_ribbon_vertices(
            &points,
            0.2,
            [1.0, 1.0, 1.0, 1.0],
            &harry_control_api::vehicle_data::AdasLineType::Solid,
            0.0,
            60.0,
        );

        assert_eq!(vertices.len(), 6);
        assert_eq!(indices.len(), 12);

        let left_points = vec![(-1.75, 0.0), (-1.75, 20.0)];
        let right_points = vec![(1.75, 0.0), (1.75, 20.0)];
        let (surf_vertices, surf_indices) =
            build_surface_ribbon_vertices(&left_points, &right_points, [0.3, 0.5, 0.8, 0.25], 60.0);

        assert_eq!(surf_vertices.len(), 4);
        assert_eq!(surf_indices.len(), 6);
    }

    #[test]
    fn test_spline_vertex_layout_stride() {
        assert_eq!(std::mem::size_of::<SplineVertex>(), 60);
    }
}
