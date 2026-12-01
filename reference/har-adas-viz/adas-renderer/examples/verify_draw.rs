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
//! Verify Draw Example
//!
//! This example demonstrates a basic headless render using `adas-renderer` and `surfman`.
//! It initializes an off-screen OpenGL context, renders a simple geometry (a triangle),
//! and reads the pixels back from the framebuffer to verify the rendering pipeline.

use adas_renderer::{model, Camera, RenderCommand, Renderer};
use glam::{Mat4, Vec3};
use glow::HasContext;
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io;
use surfman::declare_surfman;
use surfman::{Connection, ContextAttributeFlags, ContextAttributes, GLVersion};

declare_surfman!();

/// Entry point for the verify_draw example.
///
/// Sets up a Surfman hardware adapter and offscreen context, configures a framebuffer,
/// renders a triangle to it, and reads back the resulting pixels.
fn main() {
    let connection = Connection::new().unwrap();
    let adapter = connection.create_hardware_adapter().unwrap();
    let device = connection.create_device(&adapter).unwrap();

    let context_attributes =
        ContextAttributes { version: GLVersion::new(3, 3), flags: ContextAttributeFlags::DEPTH };
    let context_descriptor = device.create_context_descriptor(&context_attributes).unwrap();
    let mut context = device.create_context(&context_descriptor, None).unwrap();

    device.make_context_current(&context).unwrap();

    // SAFETY: The Surfman device and context have been successfully created and made current.
    let gl = unsafe {
        glow::Context::from_loader_function(|symbol| device.get_proc_address(&context, symbol))
    };

    let width = 100;
    let height = 100;

    // SAFETY: OpenGL wrapper functions are called with a valid active glow context.
    let (_fbo, _color_tex) = unsafe {
        let fbo = gl.create_framebuffer().unwrap();
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));

        let color_tex = gl.create_texture().unwrap();
        gl.bind_texture(glow::TEXTURE_2D, Some(color_tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            width as i32,
            height as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(color_tex),
            0,
        );

        let depth_renderbuffer = gl.create_renderbuffer().unwrap();
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth_renderbuffer));
        gl.renderbuffer_storage(
            glow::RENDERBUFFER,
            glow::DEPTH_COMPONENT24,
            width as i32,
            height as i32,
        );
        gl.framebuffer_renderbuffer(
            glow::FRAMEBUFFER,
            glow::DEPTH_ATTACHMENT,
            glow::RENDERBUFFER,
            Some(depth_renderbuffer),
        );

        if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
            panic!("Framebuffer incomplete");
        }
        (fbo, color_tex)
    };

    let base_path =
        if std::path::Path::new("service/harry-prebuilt/data/assets/common/adas").exists() {
            std::path::Path::new("service/harry-prebuilt/data/assets/common/adas")
        } else {
            std::path::Path::new("../../../service/harry-prebuilt/data/assets/common/adas")
        };

    let mut renderer = Renderer::new(
        |symbol| device.get_proc_address(&context, symbol),
        io::BufReader::new(
            File::open(base_path.join("run/road_scene/field/ggx/specular.ktx2"))
                .expect("Need specular.ktx2"),
        ),
        io::BufReader::new(
            File::open(base_path.join("run/road_scene/field/lambertian/diffuse.ktx2"))
                .expect("Need diffuse.ktx2"),
        ),
        io::BufReader::new(
            File::open(base_path.join("run/road_scene/lut_ggx.bin")).expect("Need lut_ggx.bin"),
        ),
    )
    .unwrap();

    renderer.viewport(width, height);

    // Create a simple geometry: a large red triangle
    let vertices = vec![
        model::Vertex {
            position: [-0.8, -0.8, 0.0],
            color_0: [1.0, 0.0, 0.0, 1.0],
            ..Default::default()
        },
        model::Vertex {
            position: [0.8, -0.8, 0.0],
            color_0: [1.0, 0.0, 0.0, 1.0],
            ..Default::default()
        },
        model::Vertex {
            position: [0.0, 0.8, 0.0],
            color_0: [1.0, 0.0, 0.0, 1.0],
            ..Default::default()
        },
    ];
    let indices = vec![0, 1, 2];

    let v_shader = "#version 300 es
layout(location = 0) in vec3 a_Position;
layout(location = 5) in vec4 a_Color;
out vec4 v_Color;
uniform mat4 u_ViewProjectionMatrix;
uniform mat4 u_ModelMatrix;
uniform float u_Opacity;
void main() {
    v_Color = a_Color;
    gl_Position = u_ViewProjectionMatrix * u_ModelMatrix * vec4(a_Position, 1.0);
}";
    let f_shader = "#version 300 es
precision highp float;
in vec4 v_Color;
layout(location = 0) out vec4 o_Color;
void main() {
    o_Color = v_Color;
    o_Color.a = 1.0;
}";

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    v_shader.hash(&mut hasher);
    f_shader.hash(&mut hasher);

    let shader = model::Shader {
        vertex_source: v_shader.to_string().into(),
        fragment_source: f_shader.to_string().into(),
        hash: hasher.finish(),
        uniforms: vec![model::Uniform::ModelMatrix, model::Uniform::ViewProjectionMatrix].into(),
        blend: false,
        double_sided: true,
    };

    let geom_primitives = vec![adas_renderer::RenderGeometryPrimitive {
        index_offset: 0,
        count: 3,
        shader,
        material_name: None,
    }];
    let geometry = renderer.load_geometry(&vertices, &indices, &geom_primitives, &[]);

    let camera = Camera {
        position: Vec3::new(0.0, 0.0, 2.0),
        view_matrix: Mat4::IDENTITY,
        projection_matrix: Mat4::IDENTITY,
    };

    let commands = vec![
        RenderCommand::Clear { r: 0.0, g: 1.0, b: 0.0, a: 1.0 }, // Clear to green
        RenderCommand::Geometry {
            geometry: &geometry,
            transform: Mat4::IDENTITY,
            material: None,
            z_order: None,
        },
    ];

    renderer.draw(&camera, &commands);

    // SAFETY: The buffer is pre-allocated with enough space for the pixels being read.
    let pixels = unsafe {
        let mut buffer = vec![0u8; (width * height * 4) as usize];
        gl.read_pixels(
            0,
            0,
            width as i32,
            height as i32,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelPackData::Slice(Some(&mut buffer)),
        );
        buffer
    };

    let mut red_pixels = 0;
    let mut green_pixels = 0;
    for i in 0..pixels.len() / 4 {
        let r = pixels[i * 4];
        let g = pixels[i * 4 + 1];
        let b = pixels[i * 4 + 2];
        if r > 200 && g < 50 && b < 50 {
            red_pixels += 1;
        } else if r < 50 && g > 200 && b < 50 {
            green_pixels += 1;
        }
    }

    println!("Detected {} red, {} green out of {}", red_pixels, green_pixels, width * height);

    device.destroy_context(&mut context).unwrap();
}
