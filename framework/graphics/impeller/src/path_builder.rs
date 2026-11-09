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

use impeller_rs_bindgen::ImpellerFillType;
use impeller_rs_bindgen::ImpellerPathBuilder;
use impeller_rs_bindgen::ImpellerPathBuilderAddArc;
use impeller_rs_bindgen::ImpellerPathBuilderAddOval;
use impeller_rs_bindgen::ImpellerPathBuilderAddRect;
use impeller_rs_bindgen::ImpellerPathBuilderAddRoundedRect;
use impeller_rs_bindgen::ImpellerPathBuilderClose;
use impeller_rs_bindgen::ImpellerPathBuilderCopyPathNew;
use impeller_rs_bindgen::ImpellerPathBuilderCubicCurveTo;
use impeller_rs_bindgen::ImpellerPathBuilderLineTo;
use impeller_rs_bindgen::ImpellerPathBuilderMoveTo;
use impeller_rs_bindgen::ImpellerPathBuilderNew;
use impeller_rs_bindgen::ImpellerPathBuilderQuadraticCurveTo;
use impeller_rs_bindgen::ImpellerPathBuilderRelease;
use impeller_rs_bindgen::ImpellerPathBuilderRetain;
use impeller_rs_bindgen::ImpellerPathBuilderTakePathNew;
use impeller_rs_bindgen::ImpellerPathRelease;
use impeller_rs_bindgen::ImpellerPoint;
use impeller_rs_bindgen::ImpellerRect;
use impeller_rs_bindgen::ImpellerRoundingRadii;

use crate::Path;

/// Path builders allow for the incremental building up of paths.
pub struct PathBuilder {
    path_builder: ImpellerPathBuilder,
}

impl Default for PathBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl PathBuilder {
    /// Creates a new path builder.
    ///
    /// Paths themselves are immutable.  A PathBuilder builds immutable Paths.
    pub fn new() -> Self {
        // SAFETY: Simple FFI call with no parameters.
        unsafe {
            let path_builder = ImpellerPathBuilderNew();
            PathBuilder { path_builder }
        }
    }

    /// Creates a new path builder from the given raw `ImpellerPathBuilder`
    /// pointer.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the provided `path_builder` is a valid pointer properly
    /// obtained from Impeller.
    pub unsafe fn from_impeller(path_builder: ImpellerPathBuilder) -> Self {
        // SAFETY: The caller has ensured that the provided `path_builder` is a valid pointer
        // obtained from Impeller. The call to `ImpellerPathBuilderRetain` will increment the
        // reference count of the `path_builder` pointer, ensuring that it will not be freed
        // while it is being used by this `PathBuilder` instance.
        unsafe { ImpellerPathBuilderRetain(path_builder) };
        PathBuilder { path_builder }
    }

    /// Creates a new `Path` by copying the existing path that has been built
    /// by this builder.
    ///
    /// The builder's internal path remains and can continue being built with
    /// further commands to the builder.
    pub fn copy_path(&self, fill: ImpellerFillType) -> Path {
        // SAFETY: The call to Impeller is safe because it uses safe input
        // parameters. The returned `ImpellerPath` is immediately wrapped by a
        // `Path` struct, and the reference counts of the ImpellerPath are managed
        // so that only the reference owned by the `Path` remains.
        unsafe {
            let path = ImpellerPathBuilderCopyPathNew(self.path_builder, fill);
            let p = Path::from_impeller(path);

            // Release the local ImpellerPath reference before returning the new
            // Path.
            ImpellerPathRelease(path);
            p
        }
    }

    /// Creates a new `Path` from the builder's internal path.
    ///
    /// The builder is reset after this call and will contain an empty internal
    /// path.
    pub fn take_path(&mut self, fill: ImpellerFillType) -> Path {
        // SAFETY: The call to Impeller is safe because it uses safe input
        // parameters. The returned `ImpellerPath` is immediately wrapped by a
        // `Path` struct, and the reference counts of the ImpellerPath are managed
        // so that only the reference owned by the `Path` remains.
        unsafe {
            let path = ImpellerPathBuilderTakePathNew(self.path_builder, fill);
            let p = Path::from_impeller(path);

            // Release the local ImpellerPath reference before returning the new
            // Path.
            ImpellerPathRelease(path);
            p
        }
    }

    /// Moves the path builder's cursor to the given point.
    pub fn move_to(&mut self, location: &ImpellerPoint) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPathBuilderMoveTo(self.path_builder, location as *const ImpellerPoint);
        }
    }

    /// Adds a line segment from the path builder's cursor to the given point,
    /// and updates the cursor to the new point.
    pub fn line_to(&mut self, location: &ImpellerPoint) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPathBuilderLineTo(self.path_builder, location as *const ImpellerPoint);
        }
    }

    /// Adds a quadratic curve starting from the builder's current cursor
    /// location to the given end point, using the given control point to
    /// guide the curve.
    ///
    /// The builder's cursor is updated to the given end point.
    pub fn quadratic_curve_to(&mut self, control_point: &ImpellerPoint, end_point: &ImpellerPoint) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPathBuilderQuadraticCurveTo(
                self.path_builder,
                control_point as *const ImpellerPoint,
                end_point as *const ImpellerPoint,
            );
        }
    }

    /// Adds a cubic curve starting from the builder's current cursor
    /// location to the given end point, using the two specified control points
    /// to guide the curve.
    ///
    /// The builder's cursor is updated to the given end point.
    pub fn cubic_curve_to(
        &mut self,
        control_point_1: &ImpellerPoint,
        control_point_2: &ImpellerPoint,
        end_point: &ImpellerPoint,
    ) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPathBuilderCubicCurveTo(
                self.path_builder,
                control_point_1 as *const ImpellerPoint,
                control_point_2 as *const ImpellerPoint,
                end_point as *const ImpellerPoint,
            );
        }
    }

    /// Adds the given rectangle to the path.
    pub fn add_rect(&mut self, rect: &ImpellerRect) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPathBuilderAddRect(self.path_builder, rect as *const ImpellerRect);
        }
    }

    /// Adds an elliptical car with the given bounds starting and ending at the
    /// given angular points along the ellipse.
    pub fn add_arc(
        &mut self,
        oval_bounds: &ImpellerRect,
        start_angle_degrees: f32,
        end_angle_degrees: f32,
    ) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPathBuilderAddArc(
                self.path_builder,
                oval_bounds as *const ImpellerRect,
                start_angle_degrees,
                end_angle_degrees,
            );
        }
    }

    /// Adds an oval (ellipse) to the path with the specified bounds.
    pub fn add_oval(&mut self, oval_bounds: &ImpellerRect) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPathBuilderAddOval(self.path_builder, oval_bounds as *const ImpellerRect);
        }
    }

    /// Adds a rounded rectangle to the path with the given bounds and rounding
    /// radii.
    pub fn add_rounded_rect(
        &mut self,
        rect: &ImpellerRect,
        rounding_radii: &ImpellerRoundingRadii,
    ) {
        // SAFETY: Simple FFI call with safe input parameters.
        unsafe {
            ImpellerPathBuilderAddRoundedRect(
                self.path_builder,
                rect as *const ImpellerRect,
                rounding_radii as *const ImpellerRoundingRadii,
            );
        }
    }

    /// Closes the current path, adding a line segment from the current cursor
    /// position to the initial staring point, if necessary.
    pub fn close(&mut self) {
        // SAFETY: Simple FFI call with only the local Impeller object reference.
        unsafe {
            ImpellerPathBuilderClose(self.path_builder);
        }
    }

    /// Returns the raw `ImpellerPathBuilder` pointer from this `PathBuilder`.
    ///
    /// # Safety
    ///
    /// Primarily intended for making FFI calls to the Impeller C API.
    ///
    /// Impeller objects are internally reference-counted, and the caller is responsible
    /// for ensuring that the internal reference count is maintained properly.  See documentation at
    /// https://github.com/flutter/engine/blob/main/impeller/toolkit/interop/README.md#reference-management
    /// for details.
    pub unsafe fn as_impeller_path_builder(&self) -> ImpellerPathBuilder {
        self.path_builder
    }
}

impl Drop for PathBuilder {
    fn drop(&mut self) {
        // SAFETY: The internal `path_builder` reference is maintained properly by this
        // implementation and is safe to release.
        unsafe {
            ImpellerPathBuilderRelease(self.path_builder);
        }
    }
}

/// SAFETY: PathBuilder instances are thread-compatible.
unsafe impl Send for PathBuilder {}
