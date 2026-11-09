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

use std::sync::Arc;
use std::sync::Mutex;

use crate::design_tokens_and_variables::local_variable_collection::LocalVariableCollection;
use crate::design_tokens_and_variables::DesignTokensAndVariablesProvider;
use customizations::render_customizations::RenderCustomizations;
use customizations::DesignDocument;
use customizations::DesignDocumentRoot;
use har_platform_api::i18n::api::LocalizedContentProvider;
use har_platform_api::i18n::locale::Locale;

/// Grouping trait for supertraits required for HAR UI Models.
///
/// This can be implemented or derived using macros from the `har-ui-model-derive` crate.
pub trait HarUiModel:
    DesignDocument + DesignDocumentRoot + DesignTokensAndVariablesProvider
{
    /// Sets the locale for the UI model.
    fn set_locale(&mut self, locale: &Locale);

    /// Returns the localized content provider.
    fn get_localized_content_provider(&self) -> Arc<Mutex<dyn LocalizedContentProvider + Send>>;

    /// Returns the local variable collection.
    fn get_local_variable_collection(&self) -> Option<LocalVariableCollection> {
        None
    }

    /// Applies debug outlines to the given customizations.
    fn apply_debug_outlines(&self, _customizations: &mut RenderCustomizations) {}
}
