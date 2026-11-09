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

//! This crate provides the HarUiModel and NoDesignTokensOrVariables derive macros.
//!
//! The `HarUiModel` macro derives a default implementation of the `HarUiModel` trait,
//! providing a stub for the `LocalizedContentProvider` that always returns the design
//! default locale and no localized resources.
//!
//! The `NoDesignTokensOrVariables` macro derives an implementation of the
//! `DesignTokensAndVariablesProvider` trait that does nothing.

use proc_macro::TokenStream;
use quote::quote;
use syn::DeriveInput;

/// Derives a default implementation of HarUiModel.
#[proc_macro_derive(HarUiModel)]
pub fn impl_har_ui_model(item: TokenStream) -> TokenStream {
    let ast: DeriveInput = syn::parse(item).unwrap();
    let name = &ast.ident;
    quote! {
        struct LocalizedContentProviderStub;

        impl har_platform_api::i18n::api::LocalizedContentProvider
            for LocalizedContentProviderStub
        {
            fn set_locale(&mut self, _locale: &har_platform_api::i18n::locale::Locale) {}

            fn current_locale(&self) -> &har_platform_api::i18n::locale::Locale {
                // Locale value to just use defaults from serialized design.
                &har_platform_api::i18n::locale::Locale::DesignDefault
            }

            fn localize(&self,
                _locale: &har_platform_api::i18n::locale::Locale,
                _resource_name: &String
            ) -> Option<har_platform_api::i18n::localized_resource::LocalizedResource> {
                None
            }
        }

        impl harry::ui_model::HarUiModel for #name {
            fn set_locale(&mut self, _locale: &har_platform_api::i18n::locale::Locale) {}

            fn get_localized_content_provider(&self)
                -> std::sync::Arc<std::sync::Mutex<
                    dyn har_platform_api::i18n::api::LocalizedContentProvider + Send>> {
                std::sync::Arc::new(
                    std::sync::Mutex::new(
                        LocalizedContentProviderStub {}))
            }
        }
    }
    .into()
}

/// Derives an implementation of a DeisngTokensAndVariableProvider which always returns None.
#[proc_macro_derive(NoDesignTokensOrVariables)]
pub fn impl_no_design_tokens_or_variables(item: TokenStream) -> TokenStream {
    let ast: DeriveInput = syn::parse(item).unwrap();
    let name = &ast.ident;
    quote! {
        impl harry::design_tokens_and_variables::DesignTokensAndVariablesProvider for #name {}
    }
    .into()
}
