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

//! Procedural macros for the ADAS visualization framework.

use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::{ToTokens, quote};
use std::env;
use std::fs;
use std::path::PathBuf;
use syn::{Data, DeriveInput, Fields, Meta, parse_macro_input};

#[derive(Debug)]
struct GlslUniform {
    ty: String,
    name: String,
}

/// Derives the `ShaderMaterial` trait for the given struct, generating the necessary GLSL mapping logic.
#[proc_macro_derive(ShaderMaterial, attributes(shader))]
pub fn shader_material_derive(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;

    // 1. Extract shader paths from the #[shader(...)] attribute
    let mut vertex_path = None;
    let mut fragment_path = None;
    let mut double_sided = true;
    let mut blend = true;

    for attr in input.attrs.iter() {
        if attr.path().is_ident("shader") {
            let nested = attr
                .parse_args_with(
                    syn::punctuated::Punctuated::<Meta, syn::Token![,]>::parse_terminated,
                )
                .unwrap();
            for meta in nested {
                if let Meta::NameValue(nv) = meta {
                    if nv.path.is_ident("vertex") {
                        if let syn::Expr::Lit(expr_lit) = &nv.value
                            && let syn::Lit::Str(lit_str) = &expr_lit.lit
                        {
                            vertex_path = Some(lit_str.value());
                        }
                    } else if nv.path.is_ident("fragment") {
                        if let syn::Expr::Lit(expr_lit) = &nv.value
                            && let syn::Lit::Str(lit_str) = &expr_lit.lit
                        {
                            fragment_path = Some(lit_str.value());
                        }
                    } else if nv.path.is_ident("double_sided") {
                        if let syn::Expr::Lit(expr_lit) = &nv.value
                            && let syn::Lit::Bool(lit_bool) = &expr_lit.lit
                        {
                            double_sided = lit_bool.value;
                        }
                    } else if nv.path.is_ident("blend")
                        && let syn::Expr::Lit(expr_lit) = &nv.value
                        && let syn::Lit::Bool(lit_bool) = &expr_lit.lit
                    {
                        blend = lit_bool.value;
                    }
                }
            }
        }
    }

    if vertex_path.is_none() || fragment_path.is_none() {
        return syn::Error::new(
            Span::call_site(),
            "#[shader(vertex = \"...\", fragment = \"...\")] attribute is required",
        )
        .to_compile_error()
        .into();
    }

    let vertex_path = vertex_path.unwrap();
    let fragment_path = fragment_path.unwrap();

    // 2. Read GLSL files
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set");
    let base_path = PathBuf::from(manifest_dir).join("src");

    let vert_full_path = base_path.join(&vertex_path);
    let frag_full_path = base_path.join(&fragment_path);

    let vert_src = match fs::read_to_string(&vert_full_path) {
        Ok(src) => src,
        Err(e) => {
            return syn::Error::new(
                Span::call_site(),
                format!("Failed to read vertex shader at {}: {}", vert_full_path.display(), e),
            )
            .to_compile_error()
            .into();
        }
    };

    let frag_src = match fs::read_to_string(&frag_full_path) {
        Ok(src) => src,
        Err(e) => {
            return syn::Error::new(
                Span::call_site(),
                format!("Failed to read fragment shader at {}: {}", frag_full_path.display(), e),
            )
            .to_compile_error()
            .into();
        }
    };

    // 3. Parse uniforms from GLSL
    let mut glsl_uniforms: Vec<GlslUniform> = vec![];
    for line in vert_src.lines().chain(frag_src.lines()) {
        let trimmed = line.trim();
        if trimmed.starts_with("uniform ") {
            let mut parts: Vec<&str> = trimmed.split_whitespace().collect();
            // remove "uniform"
            parts.remove(0);

            // remove optional precision qualifiers
            if !parts.is_empty()
                && (parts[0] == "lowp" || parts[0] == "mediump" || parts[0] == "highp")
            {
                parts.remove(0);
            }

            if parts.len() >= 2 {
                let ty = parts[0].to_string();
                let mut name = parts[1].trim_end_matches(';');
                if let Some(bracket_idx) = name.find('[') {
                    name = &name[..bracket_idx];
                }
                glsl_uniforms.push(GlslUniform { ty, name: name.to_string() });
            }
        }
    }

    // Standard uniforms provided by the renderer
    let built_in_uniforms = ["u_ModelMatrix", "u_ViewProjectionMatrix", "u_CameraPosition"];

    // 4. Validate struct fields against GLSL uniforms
    let mut struct_fields = vec![];
    if let Data::Struct(data_struct) = &input.data
        && let Fields::Named(fields_named) = &data_struct.fields
    {
        for field in &fields_named.named {
            if let Some(ident) = &field.ident {
                struct_fields.push((ident.to_string(), field.ty.clone(), field.ident.clone()));
            }
        }
    }

    let mut errors = vec![];
    let mut uniform_mappings = vec![];

    for (rust_name, ty, ident) in &struct_fields {
        let ty_str = ty.to_token_stream().to_string().replace(" ", "");

        // Find match in GLSL
        let matched_uniform = glsl_uniforms.iter().find(|u| {
            u.name == *rust_name
                || u.name == format!("u_{}", rust_name)
                || u.name == format!("u_{}", to_camel_case(rust_name))
                || u.name.to_lowercase() == rust_name.to_lowercase()
                || u.name.to_lowercase() == format!("u_{}", rust_name).to_lowercase()
                || u.name.to_lowercase() == format!("u{}", rust_name).to_lowercase()
                || (rust_name == "opacity" && u.name == "u_Opacity")
                || (rust_name == "fade_start" && u.name == "u_FadeStart")
                || (rust_name == "fade_end" && u.name == "u_FadeEnd")
                || (rust_name == "rear_fade_start" && u.name == "u_RearFadeStart")
                || (rust_name == "rear_fade_end" && u.name == "u_RearFadeEnd")
                || (rust_name == "color" && u.name == "u_BaseColorFactor")
                || (rust_name == "base_color_factor" && u.name == "u_BaseColorFactor")
                || (rust_name == "alpha_cutoff" && u.name == "u_AlphaCutoff")
        });

        if let Some(glsl_u) = matched_uniform {
            // Check type match conceptually
            let type_matches = match (ty_str.as_str(), glsl_u.ty.as_str()) {
                ("f32", "float") => true,
                ("i32", "int") => true,
                ("[f32;2]", "vec2") | ("Vector2<f32>", "vec2") => true,
                ("[f32;3]", "vec3") | ("Vector3<f32>", "vec3") => true,
                ("[f32;4]", "vec4") | ("Vector4<f32>", "vec4") => true,
                ("Color", "vec4") => true, // viz_framework::Color typically mapped to vec4
                _ => false,
            };

            if !type_matches {
                errors.push(syn::Error::new(
                    ident.as_ref().unwrap().span(),
                    format!("Type mismatch: Rust field '{}' is of type '{}', but GLSL uniform '{}' is '{}'.", rust_name, ty_str, glsl_u.name, glsl_u.ty),
                ).to_compile_error());
            }

            // Create the conversion mapping
            let glsl_name = &glsl_u.name;
            let mapping = match rust_name.as_str() {
                "color" | "base_color_factor" if glsl_name == "u_BaseColorFactor" => quote! {
                    adas_renderer::model::Uniform::BaseColorFactor(self.#ident.as_f32_array())
                },
                "alpha_cutoff" | "alpha_factor"
                    if glsl_name == "u_AlphaCutoff" || glsl_name == "u_AlphaFactor" =>
                {
                    quote! {
                        adas_renderer::model::Uniform::AlphaCutoff(self.#ident)
                    }
                }
                _ => {
                    match glsl_u.ty.as_str() {
                        "float" => quote! {
                            adas_renderer::model::Uniform::UniformFloat(std::borrow::Cow::Borrowed(#glsl_name), self.#ident)
                        },
                        "vec2" => quote! {
                            adas_renderer::model::Uniform::UniformVec2(std::borrow::Cow::Borrowed(#glsl_name), self.#ident)
                        },
                        "vec3" => quote! {
                            adas_renderer::model::Uniform::UniformVec3(std::borrow::Cow::Borrowed(#glsl_name), self.#ident)
                        },
                        "vec4" => quote! {
                            adas_renderer::model::Uniform::UniformVec4(std::borrow::Cow::Borrowed(#glsl_name), self.#ident)
                        },
                        "int" => quote! {
                            // Assuming UniformInt exists or we can map it. For now, float is most common.
                            // We will map it to UniformFloat or add UniformInt if adas-renderer supports it.
                            // Looking at the implementation of adas-renderer, it seems UniformInt doesn't exist, we might have to use UniformFloat.
                            // I'll leave it as a compiler error if not supported.
                            compile_error!("Integer uniforms not fully mapped yet.")
                        },
                        _ => quote! {
                            compile_error!("Unsupported GLSL type.")
                        },
                    }
                }
            };
            uniform_mappings.push(mapping);
        } else {
            errors.push(syn::Error::new(
                ident.as_ref().unwrap().span(),
                format!("Error: Field '{}' declared in struct but missing from GLSL files. Did you forget to declare it in the shader?", rust_name),
            ).to_compile_error());
        }
    }

    // Check for uniforms in GLSL that are missing from Rust
    for glsl_u in &glsl_uniforms {
        if built_in_uniforms.contains(&glsl_u.name.as_str()) {
            continue;
        }

        // We also want to skip some other common standard uniforms that might be populated manually
        if glsl_u.name == "u_BaseColorFactor"
            || glsl_u.name == "u_AlphaCutoff"
            || glsl_u.name == "u_BaseColorTexture"
        {
            // It's ok if they aren't in the struct, they might be provided through standard Material customizer or not needed
            continue;
        }

        let has_match = struct_fields.iter().any(|(rust_name, _, _)| {
            rust_name == &glsl_u.name
                || format!("u_{}", rust_name) == glsl_u.name
                || format!("u_{}", to_camel_case(rust_name)) == glsl_u.name
                || glsl_u.name.to_lowercase() == rust_name.to_lowercase()
                || glsl_u.name.to_lowercase() == format!("u_{}", rust_name).to_lowercase()
                || glsl_u.name.to_lowercase() == format!("u{}", rust_name).to_lowercase()
                || (rust_name == "opacity" && glsl_u.name == "u_Opacity")
                || (rust_name == "fade_start" && glsl_u.name == "u_FadeStart")
                || (rust_name == "fade_end" && glsl_u.name == "u_FadeEnd")
                || (rust_name == "rear_fade_start" && glsl_u.name == "u_RearFadeStart")
                || (rust_name == "rear_fade_end" && glsl_u.name == "u_RearFadeEnd")
                || (rust_name == "saturation_factor" && glsl_u.name == "u_SaturationFactor")
                || (rust_name == "min_x" && glsl_u.name == "u_MinX")
                || (rust_name == "max_x" && glsl_u.name == "u_MaxX")
                || (rust_name == "min_z" && glsl_u.name == "u_MinZ")
                || (rust_name == "max_z" && glsl_u.name == "u_MaxZ")
        });

        if !has_match {
            errors.push(syn::Error::new(
                Span::call_site(),
                format!("Error: Uniform '{}' declared in GLSL but missing from Rust struct. Please add '{}: {}' to the struct.", glsl_u.name, glsl_u.name.replace("u_", "").to_lowercase(), map_glsl_to_rust_type(&glsl_u.ty)),
            ).to_compile_error());
        }
    }

    if !errors.is_empty() {
        return quote! {
            #(#errors)*
        }
        .into();
    }

    let expanded = quote! {
        impl Into<smallvec::SmallVec<[adas_renderer::model::Uniform; 8]>> for &#name {
            fn into(self) -> smallvec::SmallVec<[adas_renderer::model::Uniform; 8]> {
                smallvec::smallvec![
                    #(#uniform_mappings),*
                ]
            }
        }
        impl Into<smallvec::SmallVec<[adas_renderer::model::Uniform; 8]>> for #name {
            fn into(self) -> smallvec::SmallVec<[adas_renderer::model::Uniform; 8]> {
                (&self).into()
            }
        }

        impl viz_framework::ShaderMaterialTrait for #name {
            fn build_shader() -> adas_renderer::model::Shader {
                static SHADER: std::sync::OnceLock<adas_renderer::model::Shader> = std::sync::OnceLock::new();
                SHADER.get_or_init(|| {
                    let v_shader = include_str!(#vertex_path);
                    let f_shader = include_str!(#fragment_path);

                    let mut uniforms: Vec<adas_renderer::model::Uniform> = vec![
                        adas_renderer::model::Uniform::ModelMatrix,
                        adas_renderer::model::Uniform::ViewProjectionMatrix,
                    ];
                    let material_uniforms: smallvec::SmallVec<[adas_renderer::model::Uniform; 8]> = <Self as std::default::Default>::default().into();
                    uniforms.extend(material_uniforms);

                    let mut s = std::collections::hash_map::DefaultHasher::new();
                    std::hash::Hash::hash(&v_shader, &mut s);
                    std::hash::Hash::hash(&f_shader, &mut s);

                    adas_renderer::model::Shader {
                        vertex_source: std::borrow::Cow::Borrowed(v_shader),
                        fragment_source: std::borrow::Cow::Borrowed(f_shader),
                        hash: std::hash::Hasher::finish(&s),
                        uniforms: std::borrow::Cow::Borrowed(uniforms.leak()),
                        blend: #blend,
                        double_sided: #double_sided,
                    }
                }).clone()
            }

            fn into_material(self) -> smallvec::SmallVec<[adas_renderer::MaterialCustomization<'static>; 8]> {
                smallvec::smallvec![adas_renderer::MaterialCustomization {
                    name: adas_renderer::MaterialName::Any,
                    uniforms: self.into(),
                }]
            }
        }
    };

    expanded.into()
}

fn to_camel_case(s: &str) -> String {
    let mut result = String::new();
    let mut capitalize_next = true;
    for c in s.chars() {
        if c == '_' {
            capitalize_next = true;
        } else if capitalize_next {
            result.push(c.to_ascii_uppercase());
            capitalize_next = false;
        } else {
            result.push(c);
        }
    }
    result
}

fn map_glsl_to_rust_type(glsl_ty: &str) -> &str {
    match glsl_ty {
        "float" => "f32",
        "vec2" => "[f32; 2]",
        "vec3" => "[f32; 3]",
        "vec4" => "[f32; 4]",
        "int" => "i32",
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_to_camel_case() {
        assert_eq!(to_camel_case("test_case"), "TestCase");
        assert_eq!(to_camel_case("test"), "Test");
    }

    #[test]
    fn test_map_glsl_to_rust_type() {
        assert_eq!(map_glsl_to_rust_type("float"), "f32");
        assert_eq!(map_glsl_to_rust_type("vec2"), "[f32; 2]");
        assert_eq!(map_glsl_to_rust_type("vec3"), "[f32; 3]");
        assert_eq!(map_glsl_to_rust_type("vec4"), "[f32; 4]");
        assert_eq!(map_glsl_to_rust_type("int"), "i32");
        assert_eq!(map_glsl_to_rust_type("other"), "unknown");
    }
}
