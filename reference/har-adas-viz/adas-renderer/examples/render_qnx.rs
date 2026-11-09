// Copyright (C) 2026 The Android Open Source Project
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
//! QNX Render Example
//!
//! This example attempts to perform off-screen rendering on a QNX target environment.
//! Note that the functionality is heavily gated by `#[cfg(target_os = "nto")]`.
//! When compiled for other operating systems, this example simply exits immediately.

#[cfg(target_os = "nto")]
use std::fs::File;
#[cfg(target_os = "nto")]
use std::io::BufReader;
#[cfg(target_os = "nto")]
use std::io::Cursor;
#[cfg(target_os = "nto")]
use std::time::Instant;

#[cfg(target_os = "nto")]
extern crate adas_renderer;
#[cfg(target_os = "nto")]
use adas_renderer::{
    model::Uniform, CameraSpec, MaterialCustomization, MaterialName, NodeCustomization,
    RenderCommand, Renderer,
};

/// Entry point for the render_qnx example (non-QNX stub).
///
/// This stub just prints a message when run on unsupported platforms.
#[cfg(not(target_os = "nto"))]
fn main() {
    println!("This example only runs on QNX (nto) or Linux with appropriate stubs.");
}

/// Entry point for the render_qnx example.
///
/// Initializes the QNX specific rendering process.
/// This example attempts to perform off-screen rendering on a QNX target environment.
/// Note that the functionality is heavily gated by `#[cfg(target_os = "nto")]`.
/// When compiled for other operating systems, this example simply exits immediately.

#[cfg(target_os = "nto")]
fn main() {
    let startup = Instant::now();
    let move_camera = true;

    let width = 1920;
    let height = 720;

    let windowed_context =
        qnx_sys::QNXWindow::new(1, width, height).expect("Failed to create QNX window.");

    windowed_context.make_current().unwrap();

    println!("{:?} / window created", Instant::now().duration_since(startup));

    let mut renderer = Renderer::new(
        |s| {
            let addr = qnx_sys::get_proc_address(s).unwrap();
            addr as *const _
        },
        BufReader::new(Cursor::new(include_bytes!(
            "../../../resources/run/road_scene/field/ggx/specular.ktx2"
        ))),
        BufReader::new(Cursor::new(include_bytes!(
            "../../../resources/run/road_scene/field/lambertian/diffuse.ktx2"
        ))),
        BufReader::new(Cursor::new(include_bytes!(
            "../../../resources/run/road_scene/lut_ggx.bin"
        ))),
    )
    .unwrap();

    println!("{:?} / Renderer created", Instant::now().duration_since(startup));

    // If we load multiple models then shaders can be shared across them (but textures aren't shared between models).
    // Load the model.
    let model = renderer
        .load_model_collection(BufReader::new(Cursor::new(include_bytes!(
            "../../../resources/run/road_scene/visualization.modelcollection"
        ))))
        .unwrap();

    println!("{:?} / Models loaded", Instant::now().duration_since(startup));

    let mut camera_spec = CameraSpec::new(width as f32 / height as f32);
    let car_bounds = model[0].bounding_box();
    camera_spec.fit_view_to_bounds(&car_bounds.min, &car_bounds.max);

    // Figure out the bounds to translate by when the keyboard is pressed.
    let dx = car_bounds.max[0] - car_bounds.min[0];
    let dy = car_bounds.max[2] - car_bounds.min[2];

    let mut mouse_down = false;
    let mut mouse_pos = (0.0, 0.0);
    let mut mouse_start = (0.0, 0.0);
    let mut last_frame = 0.0;

    let mut x = 0.0;
    let mut y = 0.0;
    let mut count = 1;

    // These customizations match the node names in the Jaguar CX-75 model
    // we have.
    let colors = [
        vec![MaterialCustomization {
            name: MaterialName::Specific("--none--"),
            uniforms: vec![
                Uniform::BaseColorFactor([0.8, 0.8, 0.8, 1.0]),
                Uniform::MetallicFactor(1.0),
                Uniform::RoughnessFactor(0.0),
            ],
        }],
        vec![MaterialCustomization {
            name: MaterialName::Specific("body_paint"),
            uniforms: vec![
                Uniform::BaseColorFactor([0.8, 0.8, 0.8, 1.0]),
                Uniform::MetallicFactor(1.0),
                Uniform::RoughnessFactor(0.0),
            ],
        }],
        vec![MaterialCustomization {
            name: MaterialName::Any,
            uniforms: vec![
                Uniform::BaseColorFactor([0.1, 0.8, 0.2, 1.0]),
                Uniform::MetallicFactor(0.0),
                Uniform::RoughnessFactor(0.8),
            ],
        }],
        vec![MaterialCustomization {
            name: MaterialName::Specific("body_paint"),
            uniforms: vec![Uniform::BaseColorFactor([0.2, 0.1, 0.8, 1.0])],
        }],
        vec![MaterialCustomization {
            name: MaterialName::Specific("body_paint"),
            uniforms: vec![Uniform::BaseColorFactor([0.8, 0.1, 0.2, 1.0])],
        }],
        vec![MaterialCustomization {
            name: MaterialName::Specific("body_paint"),
            uniforms: vec![Uniform::BaseColorFactor([0.2, 0.8, 0.1, 1.0])],
        }],
        vec![MaterialCustomization {
            name: MaterialName::Specific("body_paint"),
            uniforms: vec![Uniform::BaseColorFactor([0.1, 0.2, 0.8, 1.0])],
        }],
    ];

    println!(
        "{:?} / Setup camera and customizations. Starting main loop.",
        Instant::now().duration_since(startup)
    );

    'outer: loop {
        // TODO:(johnoneil) Why can't I call this every frame?
        //windowed_context.make_current().unwrap();

        let now = Instant::now().duration_since(startup).as_secs_f32();

        if move_camera {
            camera_spec.rotate(0.0, (now - last_frame) * 20.0);
        }

        camera_spec.set_aspect_ratio(width as f32 / height as f32);
        renderer.viewport(width as u32, height as u32);

        last_frame = now;

        let camera = camera_spec.into_camera();

        let mut render_commands = Vec::new();
        render_commands.push(RenderCommand::Clear { r: 0.1, g: 0.1, b: 0.1, a: 1.0 });

        let angle = (now * 180.0) % 360.0; // 1 rotation every 2 seconds
        let tire_rotation = glam::Mat4::from_rotation_x(angle.to_radians());
        let back_rotation = glam::Mat4::from_rotation_x((-(angle * 2.0) % 360.0).to_radians());
        let funny_rotation = glam::Mat4::from_rotation_y(angle.to_radians());
        let tire1_transform = NodeCustomization::transform("tire_front_left", tire_rotation); // Front driver tire rotates
        let tire2_transform = NodeCustomization::transform("tire_front_right", tire_rotation); // Front passenger tire rotates
        let tire3_transform = NodeCustomization::transform("tire_rear_left", back_rotation); // Rear driver tire rotates a bit faster
        let tire4_transform = NodeCustomization::transform("tire_rear_right", funny_rotation); // Rear passenger tire rotates on the wrong axis!
        let tire_transforms =
            vec![tire1_transform, tire2_transform, tire3_transform, tire4_transform];

        // Render all of the models contained in the file in a row;
        for i in 1..model.len() {
            // Scale this model to have the same width (if it's centered) as the first model, and translate it
            // so that it doesn't overlap.
            let model_tx =
                glam::Mat4::from_translation(glam::Vec3::new(-dx * (i + 1) as f32, 0.0, 0.0))
                    * glam::Mat4::from_scale(glam::Vec3::splat(
                        model[0].bounding_box().max[0] / model[i].bounding_box().max[0],
                    ));

            render_commands.push(RenderCommand::Model {
                model: &model[i],
                transform: model_tx,
                opacity: 0.2,
                material: None,
                node_customizations: None,
                alpha_mask_value: None,
            });
        }

        for i in 0..count {
            render_commands.push(RenderCommand::Model {
                model: &model[0],
                transform: glam::Mat4::from_translation(glam::Vec3::new(
                    x + (i as f32) * dx,
                    0.0,
                    y,
                )),
                opacity: 1.0 - (i as f32 / count as f32),
                material: Some(colors[i % colors.len()].clone()),
                node_customizations: Some(tire_transforms.clone()),
                alpha_mask_value: None,
            });
        }

        renderer.draw(&camera, render_commands.as_slice());

        // Present rendered frame
        // NOTE: This should block until the next vsync and the
        // rendered image has been presented to the screen. See
        // the associated `USE_SWAP_INTERVAL` sections of the
        // `qnx_sys` crate.
        windowed_context.swap_buffers().unwrap();

        // println!(
        //     "{:?} / Frame.",
        //     Instant::now().duration_since(startup)
        // );
    }
}
