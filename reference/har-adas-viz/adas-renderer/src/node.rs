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
// See the License for the specific language governing permissions and
// limitations under the License.

/// NodeCustomization is used to specify override transforms, visibility and opacities at a
/// node level (opacity can also be changed using MaterialOverride).
#[derive(Clone, PartialEq, Debug)]
pub struct NodeCustomization<'a> {
    /// The name of the node to customize.
    pub name: &'a str,
    /// An optional transform to multiply into the node.
    pub transform: Option<glam::Mat4>,
    /// An optional change to the node's visibility.
    pub visible: Option<bool>,
    /// An optional change to the node's opacity
    pub opacity: Option<f32>,
}

impl<'a> NodeCustomization<'a> {
    /// Create a new customization specifying a structural transform override.
    pub fn transform(name: &'a str, transform: glam::Mat4) -> NodeCustomization<'a> {
        NodeCustomization { name, transform: Some(transform), visible: None, opacity: None }
    }
    /// Create a new customization overriding the node's visibility.
    pub fn visible(name: &'a str, visible: bool) -> NodeCustomization<'a> {
        NodeCustomization { name, transform: None, visible: Some(visible), opacity: None }
    }
    /// Create a new customization overriding the node's geometry opacity.
    pub fn opacity(name: &'a str, opacity: f32) -> NodeCustomization<'a> {
        NodeCustomization { name, transform: None, visible: None, opacity: Some(opacity) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;

    #[test]
    fn test_node_customization_builders() {
        let tx = Mat4::IDENTITY;

        let c_tx = NodeCustomization::transform("node_a", tx);
        assert_eq!(c_tx.name, "node_a");
        assert_eq!(c_tx.transform, Some(tx));
        assert_eq!(c_tx.visible, None);
        assert_eq!(c_tx.opacity, None);

        let c_vis = NodeCustomization::visible("node_b", false);
        assert_eq!(c_vis.name, "node_b");
        assert_eq!(c_vis.transform, None);
        assert_eq!(c_vis.visible, Some(false));
        assert_eq!(c_vis.opacity, None);

        let c_op = NodeCustomization::opacity("node_c", 0.5);
        assert_eq!(c_op.name, "node_c");
        assert_eq!(c_op.transform, None);
        assert_eq!(c_op.visible, None);
        assert_eq!(c_op.opacity, Some(0.5));
    }
}
