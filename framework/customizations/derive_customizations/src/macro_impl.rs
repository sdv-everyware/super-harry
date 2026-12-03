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

// This file contains the implementation details for the proc macros in lib.rs.
// It's compiled as a separate crate for testing purposes, so some items
// used by lib.rs might appear unused to the linter in this context.
#![allow(dead_code, unused_imports)]

use darling::{ast, FromField};
use darling::{FromDeriveInput, FromVariant};
use proc_macro2::{Ident, Span};
use quote::quote;
use syn::{parse, PathSegment, Type, TypePath, TypeTuple};

pub(crate) const DEFAULT_VISIBILITY_CUSTOMIZER: &str = "DefaultVisibilityCustomizer";
pub(crate) const DEFAULT_DISPLAY_CUSTOMIZER: &str = "DefaultDisplayCustomizer";
pub(crate) const DEFAULT_TEXT_CONTENT_CUSTOMIZER: &str = "DefaultTextCustomizer";
pub(crate) const DEFAULT_INTO_CUSTOMIZER: &str = "DefaultIntoCustomizer";

/// Represents a struct with #[derive(DesignDocument)]
#[derive(Debug, FromDeriveInput)]
#[darling(attributes(DesignDocument), supports(struct_named))]
pub(crate) struct DocModelStructureReceiver {
    /// The struct name.
    pub(crate) ident: Ident,

    /// Receive only fields in the body.
    pub(crate) data: ast::Data<(), DocModelFieldReceiver>,

    /// If DesignDocument(root) was given.
    pub(crate) root: Option<bool>,
}

/// Represents the fields marked with #[Design(...)] on a DesignDocument struct.
#[derive(Debug, FromField)]
#[darling(attributes(Design))]
pub(crate) struct DocModelFieldReceiver {
    /// The identifier of the field
    pub(crate) ident: Option<Ident>,
    /// Has to be "ty". Represents the type of the field.
    pub(crate) ty: Type,
    /// The declared "figma node" id, if any.
    pub(crate) node: Option<String>,
    /// If the field is interactive
    pub(crate) interactive: Option<bool>,
    /// The customizer that is optionally declared for Design attributes.
    pub(crate) customizer: Option<Ident>,
    /// If the field is marked as a nested Document model. Nested document models will be parsed
    /// separately, but they will apply the customizations the same way.
    pub(crate) nested: Option<bool>,
    /// The animation block name associated with this field, if any.
    pub(crate) animation: Option<String>,
}

/// Represents an Enum and it's fields.
/// Only accepts "unit type" simple enums. Example:
///
/// #[derive(Clone, Debug, Default, IntoVariantCustomizer)]
/// pub enum GearVariant {
///     #[default]
///     #[DesignVariant(variant = "#cluster/prnd=P")]
///     P,
///     #[DesignVariant(variant = "#cluster/prnd=R")]
///     R,
///     #[DesignVariant(variant = "#cluster/prnd=N")]
///     N,
///     #[DesignVariant(variant = "#cluster/prnd=D")]
///     D,
/// }
#[derive(Debug, FromDeriveInput)]
#[darling(supports(enum_unit, struct_named))]
pub(crate) struct IntoVariantReceiver {
    /// The struct or enum name.
    pub(crate) ident: Ident,

    /// Receive enum variants or struct fields.
    pub(crate) data: ast::Data<IntoVariantCustomizerFieldReceiver, IntoVariantStructFieldReceiver>,
}

/// Represents a struct field.
#[derive(Debug, Clone, FromField)]
#[darling(attributes(Design))]
pub(crate) struct IntoVariantStructFieldReceiver {
    /// The name of the field.
    pub(crate) ident: Option<Ident>,
    /// The type of the field.
    pub(crate) ty: Type,
    /// Flag to indicate this field is the source of variants.
    #[darling(default)]
    pub(crate) variant_source: bool,
    /// The animation block name associated with this field, if any.
    pub(crate) animation: Option<String>,
}

/// Represents an enum variant marked with #[DesignVariant(variant = "...")]
/// or #[Design(animation = "...")].
#[derive(Debug, Clone, FromVariant)]
#[darling(attributes(DesignVariant, Design))]
pub(crate) struct IntoVariantCustomizerFieldReceiver {
    /// The name of the enum variant.
    pub(crate) ident: Ident,
    /// The variant = "..." declaration on the enum variant.
    #[darling(default)]
    pub(crate) variant: Option<String>,
    /// The animation block name associated with this variant, if any.
    pub(crate) animation: Option<String>,
}

/// The parsed model for the Document model.
#[derive(Debug)]
pub(crate) struct ParsedDocModel {
    pub(crate) model_ident: Ident,
    pub(crate) customizers_struct_ident: Ident,
    pub(crate) fields: Vec<ParsedField>,
    // The `is_root` field is present in the source data, but it's not used here.
    #[allow(dead_code)]
    pub(crate) is_root: bool,
}

/// A parsed field on the document model.
#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum ParsedField {
    DesignValue(DesignField),
    DesignNested(DesignNestedField),
}

/// A parsed #[Design(node = "...", customizer = "...")] declaration.
#[derive(Debug)]
pub(crate) struct DesignField {
    pub(crate) ident: Ident,
    #[allow(dead_code)]
    pub(crate) field_type_ident: Ident,
    pub(crate) node_id: String,
    pub(crate) interactive: Option<bool>,
    pub(crate) animation: Option<String>,
    pub(crate) customizer_type: Option<Type>,
    pub(crate) customizer_field_ident: Ident,
    pub(crate) ty: Type,
    pub(crate) explicit_customizer: bool,
}

/// A parsed #[Design(nested = true)] declaration.
#[derive(Debug)]
pub(crate) struct DesignNestedField {
    pub(crate) ident: Ident,
    pub(crate) ty: Type,
}

pub(crate) fn generate_into_variant_customizer_impl(
    receiver: IntoVariantReceiver,
) -> proc_macro2::TokenStream {
    let ident = &receiver.ident;
    match receiver.data {
        ast::Data::Enum(variants) => {
            let match_cases = variants.iter().map(|field| {
                let variant_ident = &field.ident;
                let customization_value =
                    field.variant.as_deref().unwrap_or_else(|| variant_ident.to_string().leak());
                quote::quote! {
                    #ident::#variant_ident => #customization_value.to_string(),
                }
            });

            let variant_strings: Vec<_> =
                variants.iter().filter_map(|field| field.variant.as_deref()).collect();
            let get_expected_variants_impl = quote::quote! {
                #[automatically_derived]
                impl customizations::GetExpectedVariants for #ident {
                    fn get_expected_variants() -> customizations::ExpectedVariantSets {
                        vec![vec![#(#variant_strings.to_string()),*]]
                    }
                }
            };

            let expanded_code = quote::quote! {
                #[automatically_derived]
                impl From<#ident> for customizations::CustomizerOutput {
                    fn from(value: #ident) -> Self {
                        customizations::CustomizerOutput::new_finished(customizations::render_customizations::RenderCustomization::Variant(
                            match value {
                                #(#match_cases)*
                            }
                        ))
                    }
                }

                #get_expected_variants_impl
            };
            expanded_code
        }
        ast::Data::Struct(fields) => {
            let source_fields: Vec<_> = fields.iter().filter(|f| f.variant_source).collect();

            if source_fields.is_empty() {
                panic!("Struct must have at least one field marked with #[Design(variant_source)]");
            }

            if source_fields.len() == 1 {
                let source_field = source_fields[0];
                let field_ident = source_field.ident.as_ref().unwrap();
                let field_ty = &source_field.ty;

                let get_expected_variants_impl = quote::quote! {
                    #[automatically_derived]
                    impl customizations::GetExpectedVariants for #ident {
                        fn get_expected_variants() -> Vec<Vec<String>> {
                            <#field_ty as customizations::GetExpectedVariants>::get_expected_variants()
                        }
                    }
                };

                let from_impl = quote::quote! {
                    #[automatically_derived]
                    impl From<#ident> for customizations::CustomizerOutput {
                        fn from(val: #ident) -> Self {
                            val.#field_ident.into()
                        }
                    }
                };

                quote::quote! {
                    #get_expected_variants_impl
                    #from_impl
                }
            } else {
                let field_tys: Vec<_> = source_fields.iter().map(|f| &f.ty).collect();

                let get_expected_variants_impl = quote::quote! {
                    #[automatically_derived]
                    impl customizations::GetExpectedVariants for #ident {
                        fn get_expected_variants() -> Vec<Vec<String>> {
                            let mut inputs = Vec::new();
                            #(inputs.push(<#field_tys as customizations::GetExpectedVariants>::get_expected_variants());)*
                            customizations::cross_product(inputs)
                        }
                    }
                };

                quote::quote! {
                    #get_expected_variants_impl
                }
            }
        }
    }
}

pub(crate) fn parse_doc_model_structure(
    receiver: DocModelStructureReceiver,
    struct_ident: &Ident,
) -> ParsedDocModel {
    let fields = receiver
        .data
        .take_struct()
        .expect("DesignDocument only supports structs")
        .iter()
        .filter_map(process_field)
        .collect();

    ParsedDocModel {
        model_ident: receiver.ident,
        customizers_struct_ident: Ident::new(
            &format!("{}Customizers", struct_ident),
            struct_ident.span(),
        ),
        fields,
        is_root: receiver.root.unwrap_or(false),
    }
}

fn get_type_argument(ty: &Type) -> Option<Ident> {
    if let Type::Path(TypePath { path, .. }) = ty {
        if let Some(segment) = path.segments.last() {
            if let syn::PathArguments::AngleBracketed(args) = &segment.arguments {
                if let Some(syn::GenericArgument::Type(Type::Path(TypePath {
                    path: inner_path,
                    ..
                }))) = args.args.first()
                {
                    return inner_path.segments.last().map(|s| s.ident.clone());
                }
            }
        }
    }
    None
}

fn process_field(field_receiver: &DocModelFieldReceiver) -> Option<ParsedField> {
    let field_ident = field_receiver.ident.as_ref().cloned()?;

    if field_receiver.nested.unwrap_or(false) {
        Some(ParsedField::DesignNested(DesignNestedField {
            ident: field_ident,
            ty: field_receiver.ty.clone(),
        }))
    } else if let Some(node_id) = field_receiver.node.as_ref() {
        let field_type_ident = get_field_type_ident(&field_receiver.ty);
        let field_type_argument_ident = get_type_argument(&field_receiver.ty);
        let customizer_type = determine_customizer_type(
            field_receiver,
            &field_type_ident,
            &field_ident,
            field_type_argument_ident.as_ref(),
        );
        let customizer_field_ident =
            Ident::new(&format!("{}_customizer", field_ident), field_ident.span());

        Some(ParsedField::DesignValue(DesignField {
            ident: field_ident,
            field_type_ident,
            node_id: node_id.clone(),
            customizer_type,
            customizer_field_ident,
            interactive: field_receiver.interactive,
            animation: field_receiver.animation.clone(),
            ty: field_receiver.ty.clone(),
            explicit_customizer: field_receiver.customizer.is_some(),
        }))
    } else {
        None // Skip fields not relevant to DesignDocument
    }
}

fn determine_customizer_type(
    field_receiver: &DocModelFieldReceiver,
    field_type_ident: &Ident,
    field_ident: &Ident,
    field_type_argument: Option<&Ident>,
) -> Option<Type> {
    if field_type_ident == "unit" {
        // If there is a customizer, we should allow it even if it's a unit type.
        if field_receiver.customizer.is_some() {
            if let Some(customizer_ident) = field_receiver.customizer.clone() {
                let type_path = TypePath { qself: None, path: customizer_ident.into() };
                return Some(Type::Path(type_path));
            }
        }
        return None;
    }

    if let Some(customizer_ident) = field_receiver.customizer.clone() {
        let type_path = TypePath { qself: None, path: customizer_ident.into() };
        return Some(Type::Path(type_path));
    }

    if field_type_ident == "List" {
        if let Some(type_arg) = field_type_argument {
            let customizer_type_str = format!("DefaultListCustomizer<{}>", type_arg);
            return Some(
                syn::parse_str(&customizer_type_str).expect("Failed to parse list customizer type"),
            );
        }
    }

    let type_for_customizer = field_type_argument.unwrap_or(field_type_ident);
    let default_customizer_name = match type_for_customizer.to_string().as_str() {
        "bool" => DEFAULT_VISIBILITY_CUSTOMIZER,
        "DisplayState" => DEFAULT_DISPLAY_CUSTOMIZER,
        "String" => DEFAULT_TEXT_CONTENT_CUSTOMIZER,
        _ => DEFAULT_INTO_CUSTOMIZER,
    };
    let ident = Ident::new(default_customizer_name, field_ident.span());
    let type_path = TypePath { qself: None, path: ident.into() };
    Some(Type::Path(type_path))
}

pub(crate) fn generate_design_document_impl(model: ParsedDocModel) -> proc_macro2::TokenStream {
    let model_ident = &model.model_ident;
    let customizers_struct_ident = &model.customizers_struct_ident;

    let mut apply_impls = Vec::new();
    let mut customizer_declarations = Vec::new();
    let mut customizer_initializations = Vec::new();
    let mut metadata_entries = Vec::new();
    let mut field_consts = Vec::new();
    let mut nested_metadata_extensions = Vec::new();
    let mut full_metadata_entries = Vec::new();
    let mut expected_variants_calls = Vec::new();

    for field in &model.fields {
        match field {
            ParsedField::DesignValue(design_field) => {
                let field_ident = &design_field.ident;
                let node_id = &design_field.node_id;
                let field_str = field_ident.to_string();
                let interactive = design_field.interactive.unwrap_or(false);

                let screaming_field = field_str.to_uppercase();
                let const_ident =
                    Ident::new(&format!("NODE_ID_{}", screaming_field), field_ident.span());

                field_consts.push(quote! {
                    pub const #const_ident: &'static str = #node_id;
                });
                metadata_entries.push(quote! {
                    customizations::DocumentNodeMetadata {
                        field_name: #field_str,
                        node_id: #node_id,
                        interactive: #interactive,
                        component_name: None,
                        variants: None,
                    }
                });

                full_metadata_entries.push(quote! {
                    customizations::DocumentNodeMetadata {
                        field_name: #field_str,
                        node_id: #node_id,
                        interactive: #interactive,
                        component_name: None,
                        variants: None,
                    }
                });

                let field_ty = &design_field.ty;
                expected_variants_calls.push(quote::quote! {
                    variants.extend((&None::<#field_ty>).__get_expected_variants());
                });

                if let Some(customizer_type) = &design_field.customizer_type {
                    let customizer_field_ident = &design_field.customizer_field_ident;

                    customizer_declarations.push(quote! {
                        pub #customizer_field_ident: #customizer_type,
                    });

                    customizer_initializations.push(quote! {
                        #customizer_field_ident: Default::default(),
                    });
                    // The result is moved into the table, not copied: apply runs on every frame,
                    // and the result of a list holds the tables of all its items.
                    apply_impls.push(quote! {
                        let value = self.#field_ident.clone();
                        let customizer_result = self.customizers.#customizer_field_ident.format(value);
                        update_policies.push(customizer_result.update_policy);
                        customizations.set(#node_id, customizer_result.result);
                    });
                }
                // Only customize the interactive property when explicitly asked. This allows the
                // future Figma actions feature to work for the no-override cases.
                if let Some(interactive_val) = design_field.interactive {
                    apply_impls.push(
                        quote! { customizations.set_interactive(#node_id, #interactive_val); },
                    );
                }
                if let Some(anim_val) = &design_field.animation {
                    apply_impls.push(quote! {
                        use customizations::AnimationOverride;
                        use har_types::animation::AnimationName;
                        customizations.set_animation_override(
                            #node_id,
                            AnimationOverride::PlayNamed(
                                AnimationName::from(#anim_val.as_str())
                            )
                        );
                    });
                }
            }
            ParsedField::DesignNested(nested_field) => {
                let field_ident = &nested_field.ident;
                let field_ty = &nested_field.ty;
                apply_impls.push(quote! {
                    let result = self.#field_ident.apply(customizations);
                    for policy in result {
                        update_policies.push(policy.clone());
                    }
                });
                nested_metadata_extensions.push(quote! {
                    nodes.extend(<#field_ty as customizations::DesignDocumentMetadata>::metadata());
                });
                expected_variants_calls.push(quote::quote! {
                    variants.extend((&None::<#field_ty>).__get_expected_variants());
                });
            }
        }
    }

    let expanded_code = quote! {
        use customizations::default_customizers::*;
        use customizations::render_customizations::*;
        use customizations::*;

        #[automatically_derived]
        impl DesignDocument for #model_ident {
            fn apply(&mut self, customizations: &mut RenderCustomizations) -> Vec<UpdatePolicy> {
                let mut update_policies = Vec::new();
                #(#apply_impls)*
                update_policies
            }
        }

        #[automatically_derived]
        impl #model_ident {
            pub const METADATA: &'static [customizations::DocumentNodeMetadata] = &[
                #(#metadata_entries),*
            ];
            #(#field_consts)*
        }

        #[automatically_derived]
        impl customizations::DesignDocumentMetadata for #model_ident {
            fn metadata() -> Vec<customizations::DocumentNodeMetadata> {
                let mut nodes = vec![
                    #(#full_metadata_entries),*
                ];
                #(#nested_metadata_extensions)*
                nodes
            }
        }

        #[automatically_derived]
        impl customizations::GetExpectedVariants for #model_ident {
            fn get_expected_variants() -> customizations::ExpectedVariantSets {
                let mut variants = Vec::new();
                #(#expected_variants_calls)*
                let mut seen = std::collections::HashSet::new();
                variants.retain(|v| seen.insert(v.clone()));
                variants
            }
        }

        #[derive(Clone, Debug)]
        #[automatically_derived]
        pub struct #customizers_struct_ident {
            #(#customizer_declarations)*
        }

        #[automatically_derived]
        impl Default for #customizers_struct_ident {
            fn default() -> Self {
                #customizers_struct_ident {
                    #(#customizer_initializations)*
                }
            }
        }
    };
    expanded_code
}

fn get_field_type_ident(ty: &Type) -> Ident {
    match ty {
        Type::Path(TypePath { path, .. }) => {
            // Get the last segment of the path, which is usually the type identifier.
            // This handles simple types like `String` or `bool` as well as more complex paths like `std::string::String`.
            // It also handles generic types like `Option<String>` by returning `Option`.
            // For more sophisticated type analysis, a more robust solution might be needed.
            path.segments
                .last()
                .map(|segment: &PathSegment| segment.ident.clone())
                .expect("Type path must have at least one segment.")
        }
        Type::Tuple(TypeTuple { elems, .. }) if elems.is_empty() => {
            Ident::new("unit", Span::call_site())
        }
        _ => panic!("Unsupported field type for DesignDocument: {:?}", ty),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use darling::FromDeriveInput;
    use quote::quote;
    use syn::{parse_str, DeriveInput};

    #[test]
    fn test_get_field_type_ident_simple() {
        let ty: Type = parse_str("String").unwrap();
        assert_eq!(get_field_type_ident(&ty).to_string(), "String");
    }

    #[test]
    fn test_get_field_type_ident_path() {
        let ty: Type = parse_str("std::string::String").unwrap();
        assert_eq!(get_field_type_ident(&ty).to_string(), "String");
    }

    #[test]
    fn test_determine_customizer_type_generic() {
        let ty: Type = parse_str("Option<String>").unwrap();
        assert_eq!(get_field_type_ident(&ty).to_string(), "Option");
    }

    #[test]
    fn test_determine_customizer_type_unit_with_customizer() {
        let ty: Type = parse_str("()").unwrap();
        let field_ident = Ident::new("my_field", Span::call_site());
        let field_type_ident = get_field_type_ident(&ty);
        let customizer_ident = Ident::new("MyCustomizer", Span::call_site());
        let field_receiver = DocModelFieldReceiver {
            ident: Some(field_ident.clone()),
            ty,
            node: None,
            interactive: None,
            customizer: Some(customizer_ident.clone()),
            nested: None,
            animation: None,
        };
        let customizer =
            determine_customizer_type(&field_receiver, &field_type_ident, &field_ident, None);

        assert!(
            customizer.is_some(),
            "Should return customizer for unit type if explicitly specified"
        );
        let type_string = quote!(#customizer).to_string();
        assert_eq!(type_string, "MyCustomizer");
    }

    #[test]
    fn test_get_field_type_ident_unit() {
        let ty: Type = parse_str("()").unwrap();
        assert_eq!(get_field_type_ident(&ty).to_string(), "unit");
    }

    #[test]
    fn test_get_type_argument_generic() {
        let ty: Type = parse_str("Option<String>").unwrap();
        assert_eq!(get_type_argument(&ty).unwrap().to_string(), "String");
    }

    #[test]
    fn test_get_type_argument_simple() {
        let ty: Type = parse_str("String").unwrap();
        assert!(get_type_argument(&ty).is_none());
    }

    #[test]
    fn test_determine_customizer_type_bool() {
        let ty: Type = parse_str("bool").unwrap();
        let field_ident = Ident::new("my_field", Span::call_site());
        let field_type_ident = get_field_type_ident(&ty);
        let field_receiver = DocModelFieldReceiver {
            ident: Some(field_ident.clone()),
            ty,
            node: None,
            interactive: None,
            customizer: None,
            nested: None,
            animation: None,
        };
        let customizer =
            determine_customizer_type(&field_receiver, &field_type_ident, &field_ident, None)
                .unwrap();
        let type_string = quote!(#customizer).to_string();
        assert_eq!(type_string, "DefaultVisibilityCustomizer");
    }

    #[test]
    fn test_determine_customizer_type_string() {
        let ty: Type = parse_str("String").unwrap();
        let field_ident = Ident::new("my_field", Span::call_site());
        let field_type_ident = get_field_type_ident(&ty);
        let field_receiver = DocModelFieldReceiver {
            ident: Some(field_ident.clone()),
            ty,
            node: None,
            interactive: None,
            customizer: None,
            nested: None,
            animation: None,
        };
        let customizer =
            determine_customizer_type(&field_receiver, &field_type_ident, &field_ident, None)
                .unwrap();
        let type_string = quote!(#customizer).to_string();
        assert_eq!(type_string, "DefaultTextCustomizer");
    }

    #[test]
    fn test_determine_customizer_type_other() {
        let ty: Type = parse_str("i32").unwrap();
        let field_ident = Ident::new("my_field", Span::call_site());
        let field_type_ident = get_field_type_ident(&ty);
        let field_receiver = DocModelFieldReceiver {
            ident: Some(field_ident.clone()),
            ty,
            node: None,
            interactive: None,
            customizer: None,
            nested: None,
            animation: None,
        };
        let customizer =
            determine_customizer_type(&field_receiver, &field_type_ident, &field_ident, None)
                .unwrap();
        let type_string = quote!(#customizer).to_string();
        assert_eq!(type_string, "DefaultIntoCustomizer");
    }

    #[test]
    fn test_determine_customizer_type_override() {
        let ty: Type = parse_str("bool").unwrap();
        let field_ident = Ident::new("my_field", Span::call_site());
        let field_type_ident = get_field_type_ident(&ty);
        let customizer_ident = Ident::new("MyCustomizer", Span::call_site());
        let field_receiver = DocModelFieldReceiver {
            ident: Some(field_ident.clone()),
            ty,
            node: None,
            interactive: None,
            customizer: Some(customizer_ident.clone()),
            nested: None,
            animation: None,
        };
        let customizer =
            determine_customizer_type(&field_receiver, &field_type_ident, &field_ident, None)
                .unwrap();
        let type_string = quote!(#customizer).to_string();
        assert_eq!(type_string, "MyCustomizer");
    }

    #[test]
    fn test_determine_customizer_type_with_generic() {
        let ty: Type = parse_str("Option<bool>").unwrap();
        let field_ident = Ident::new("my_field", Span::call_site());
        let field_type_ident = get_field_type_ident(&ty); // This will be "Option"
        let field_type_argument = get_type_argument(&ty); // This will be Some("bool")
        let field_receiver = DocModelFieldReceiver {
            ident: Some(field_ident.clone()),
            ty,
            node: None,
            interactive: None,
            customizer: None,
            nested: None,
            animation: None,
        };
        let customizer = determine_customizer_type(
            &field_receiver,
            &field_type_ident,
            &field_ident,
            field_type_argument.as_ref(),
        )
        .unwrap();
        let type_string = quote!(#customizer).to_string();
        // With the new logic, this should be DefaultVisibilityCustomizer
        assert_eq!(type_string, "DefaultVisibilityCustomizer");
    }

    #[test]
    fn test_determine_customizer_type_list() {
        let ty: Type = parse_str("List<String>").unwrap();
        let field_ident = Ident::new("my_list_field", Span::call_site());
        let field_type_ident = get_field_type_ident(&ty); // "List"
        let field_type_argument = get_type_argument(&ty); // Some("String")
        let field_receiver = DocModelFieldReceiver {
            ident: Some(field_ident.clone()),
            ty,
            node: None,
            interactive: None,
            customizer: None,
            nested: None,
            animation: None,
        };
        let customizer = determine_customizer_type(
            &field_receiver,
            &field_type_ident,
            &field_ident,
            field_type_argument.as_ref(),
        )
        .unwrap();
        let type_string = quote!(#customizer).to_string().replace(' ', "");
        assert_eq!(type_string, "DefaultListCustomizer<String>");
    }

    #[test]
    fn test_parse_doc_model_structure() {
        let input: DeriveInput = parse_str(
            r#"
            #[derive(DesignDocument)]
            struct MyDoc {
                #[Design(node = "node1")]
                field1: bool,
                #[Design(nested = true)]
                nested_doc: OtherDoc,
            }
        "#,
        )
        .unwrap();
        let receiver = DocModelStructureReceiver::from_derive_input(&input).unwrap();
        let model = parse_doc_model_structure(receiver, &input.ident);

        assert_eq!(model.model_ident.to_string(), "MyDoc");
        assert_eq!(model.customizers_struct_ident.to_string(), "MyDocCustomizers");
        assert_eq!(model.fields.len(), 2);
        assert!(!model.is_root);

        if let ParsedField::DesignValue(field) = &model.fields[0] {
            assert_eq!(field.ident.to_string(), "field1");
            assert_eq!(field.node_id, "node1");
        } else {
            panic!("Expected DesignValue field");
        }

        if let ParsedField::DesignNested(field) = &model.fields[1] {
            assert_eq!(field.ident.to_string(), "nested_doc");
        } else {
            panic!("Expected DesignNested field");
        }
    }

    #[test]
    fn test_parse_doc_model_with_animation() {
        let input: DeriveInput = parse_str(
            r#"
            #[derive(DesignDocument)]
            struct MyDoc {
                #[Design(node = "node1", animation = "FadeIn")]
                field1: bool,
            }
        "#,
        )
        .unwrap();
        let receiver = DocModelStructureReceiver::from_derive_input(&input).unwrap();
        let model = parse_doc_model_structure(receiver, &input.ident);

        if let ParsedField::DesignValue(field) = &model.fields[0] {
            assert_eq!(field.animation, Some("FadeIn".to_string()));
        } else {
            panic!("Expected DesignValue field");
        }
    }
}
