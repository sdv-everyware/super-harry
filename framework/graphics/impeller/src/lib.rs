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

//! Impeller bindings crate
//! This crate provides a safe Rust API around the C++ Impeller rendering engine.

mod color_filter;
mod color_source;
mod context;
mod display_list;
mod display_list_builder;
mod fragment_program;
mod glyph_info;
mod image_filter;
mod line_metrics;
mod mask_filter;
mod paint;
mod paragraph;
mod paragraph_builder;
mod paragraph_style;
mod path;
mod path_builder;
mod surface;
mod text_decoration;
mod texture;
mod typography_context;
mod vulkan_swapchain;

/// Impeller bindings module
pub mod impeller;

// Impeller Objects
pub use color_filter::ColorFilter;
pub use color_source::ColorSource;
pub use context::Context;
pub use display_list::DisplayList;
pub use display_list_builder::DisplayListBuilder;
pub use fragment_program::FragmentProgram;
pub use glyph_info::GlyphInfo;
pub use image_filter::ImageFilter;
pub use line_metrics::LineMetrics;
pub use mask_filter::MaskFilter;
pub use paint::Paint;
pub use paragraph::Paragraph;
pub use paragraph_builder::ParagraphBuilder;
pub use paragraph_style::ParagraphStyle;
pub use path::Path;
pub use path_builder::PathBuilder;
pub use surface::Surface;
pub use text_decoration::TextDecoration;
pub use text_decoration::TextDecorationType;
pub use texture::Texture;
pub use typography_context::TypographyContext;
pub use vulkan_swapchain::VulkanSwapchain;

// Impeller Enums
pub use impeller_rs_bindgen::ImpellerBlendMode;
pub use impeller_rs_bindgen::ImpellerBlurStyle;
pub use impeller_rs_bindgen::ImpellerClipOperation;
pub use impeller_rs_bindgen::ImpellerColorSpace;
pub use impeller_rs_bindgen::ImpellerDrawStyle;
pub use impeller_rs_bindgen::ImpellerFillType;
pub use impeller_rs_bindgen::ImpellerFontStyle;
pub use impeller_rs_bindgen::ImpellerFontWeight;
pub use impeller_rs_bindgen::ImpellerPixelFormat;
pub use impeller_rs_bindgen::ImpellerStrokeCap;
pub use impeller_rs_bindgen::ImpellerStrokeJoin;
pub use impeller_rs_bindgen::ImpellerTextAlignment;
pub use impeller_rs_bindgen::ImpellerTextDirection;
pub use impeller_rs_bindgen::ImpellerTextureSampling;
pub use impeller_rs_bindgen::ImpellerTileMode;

// Impeller Structs
pub use impeller_rs_bindgen::ImpellerColor;
pub use impeller_rs_bindgen::ImpellerColorMatrix;
pub use impeller_rs_bindgen::ImpellerContextVulkanInfo;
pub use impeller_rs_bindgen::ImpellerContextVulkanSettings;
pub use impeller_rs_bindgen::ImpellerISize;
pub use impeller_rs_bindgen::ImpellerMapping;
pub use impeller_rs_bindgen::ImpellerMatrix;
pub use impeller_rs_bindgen::ImpellerPoint;
pub use impeller_rs_bindgen::ImpellerRect;
pub use impeller_rs_bindgen::ImpellerRoundingRadii;
pub use impeller_rs_bindgen::ImpellerSize;
pub use impeller_rs_bindgen::ImpellerTextDecorationStyle;
pub use impeller_rs_bindgen::ImpellerTextureDescriptor;
