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

//!
//! This crate contains implementations of macros to generate the necessary code to customize
//! the behavior of design elements in Figma document nodes.
//!
//! Provides the following macros:
//! - `DesignDocument`: Derives the `DesignDocument` trait for a struct and generates the
//!   necessary code to apply the customizers.
//! - `IntoVariantCustomizer`: Derives the `Customizer` trait for an enum and generates the
//!   necessary code to convert the enum value to a variant customization.

use darling::FromDeriveInput;
use proc_macro::TokenStream;
use syn::parse_macro_input;

/// Module that implements the macros defined below (separate for testing purposes).
mod macro_impl;

/// Implements From<EnumType> for CustomizerResult.
#[proc_macro_derive(IntoVariantCustomizer, attributes(DesignVariant, Design))]
pub fn derive_enum_into_customizer(input: TokenStream) -> TokenStream {
    let parsed_input = parse_macro_input!(input as syn::DeriveInput);
    let receiver = macro_impl::IntoVariantReceiver::from_derive_input(&parsed_input)
        .expect("Failed to parse receiver");
    macro_impl::generate_into_variant_customizer_impl(receiver).into()
}

/// Implements the DesignDocument trait for the struct marked with #[DesignDocument(...)].
#[proc_macro_derive(DesignDocument, attributes(DesignDocument, Design))]
pub fn derive_design_document(input: TokenStream) -> TokenStream {
    let parsed_input = parse_macro_input!(input as syn::DeriveInput);
    let receiver = macro_impl::DocModelStructureReceiver::from_derive_input(&parsed_input)
        .expect("Failed to parse struct receiver");

    let parsed_model = macro_impl::parse_doc_model_structure(receiver, &parsed_input.ident);
    macro_impl::generate_design_document_impl(parsed_model).into()
}
