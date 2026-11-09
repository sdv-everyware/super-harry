// Copyright (C) 2024 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

/// ContinuousCubicBezierControlPoints contains an algorithm to return control points to create a continuous cubic bezier.
///
/// ControlPoints solves for the X and Y coordinates independently, so for 2D points/spline, you will
/// make a ControlPoints instance for X and a separate one for Y.
#[derive(Debug)]
pub struct ContinuousCubicBezierControlPoints {
    /// The array of first control points for each Bezier segment.
    pub p1: Vec<f32>,
    /// The array of second control points for each Bezier segment.
    pub p2: Vec<f32>,
}
impl ContinuousCubicBezierControlPoints {
    /// Solve ControlPoints for a single axis.
    ///
    /// This method was derived from <https://www.particleincell.com/2012/bezier-splines/>
    pub fn from_knots(k: Vec<f32>) -> ContinuousCubicBezierControlPoints {
        let n = k.len() - 1;
        let mut p1 = Vec::with_capacity(n);
        let mut p2 = Vec::with_capacity(n);

        for _ in 0..n {
            p1.push(0.0);
            p2.push(0.0);
        }

        let mut a = Vec::new();
        let mut b = Vec::new();
        let mut c = Vec::new();
        let mut r = Vec::new();

        a.push(0.0);
        b.push(2.0);
        c.push(1.0);
        r.push(k[0] + 2.0 * k[1]);

        for i in 1..(n - 1) {
            a.push(1.0);
            b.push(4.0);
            c.push(1.0);
            r.push(4.0 * k[i] + 2.0 * k[i + 1]);
        }

        a.push(2.0);
        b.push(7.0);
        c.push(0.0);
        r.push(8.0 * k[n - 1] + k[n]);

        // Solve Ax=b using Thomas algorithm
        for i in 1..n {
            let m = a[i] / b[i - 1];
            b[i] -= m * c[i - 1];
            r[i] -= m * r[i - 1];
        }

        // Compute p1
        p1[n - 1] = r[n - 1] / b[n - 1];
        for i in (0..(n - 1)).rev() {
            p1[i] = (r[i] - c[i] * p1[i + 1]) / b[i];
        }

        // Compute p2
        for i in 0..(n - 1) {
            p2[i] = (r[i] - c[i] * p1[i + 1]) / b[i];
        }
        p2[n - 1] = 0.5 * (k[n] + p1[n - 1]);

        ContinuousCubicBezierControlPoints { p1, p2 }
    }
}
