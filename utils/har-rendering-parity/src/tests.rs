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

use std::collections::hash_map::DefaultHasher;
use std::hash::Hash;
use std::hash::Hasher;

use harry::design_tokens_and_variables::DesignTokensAndVariables;
use harry::design_tokens_and_variables::VariableMode;
use serde::Serialize;

#[derive(Clone, Debug, Serialize, Hash)]
pub struct RenderingOptions {
    pub theme: Option<&'static str>,

    #[serde(skip_serializing)]
    pub variable_mode: Option<&'static str>,
}

impl RenderingOptions {
    pub fn as_design_tokens_and_variables(&self) -> DesignTokensAndVariables {
        let mut design_tokens_and_variables = DesignTokensAndVariables::default();
        if let Some(theme) = self.theme {
            design_tokens_and_variables.collection_name = Some(theme.to_string());
        }
        if let Some(variable_mode) = self.variable_mode {
            design_tokens_and_variables.variable_mode = VariableMode::named(variable_mode);
        }
        design_tokens_and_variables
    }
}

/// A single parity test
#[derive(Clone, Debug, Serialize)]
pub struct ParityTest {
    /// A human readable test name.
    pub name: &'static str,
    /// The document id of the associated figma document.
    pub doc_id: &'static str,
    /// The root node in the associated figma document.
    pub node: &'static str,

    pub rendering_options: Option<RenderingOptions>,

    /// A filename associated with this test to be used in caching the doc.
    pub design_compose_document_path: Option<&'static str>,
    /// The corresponding golden image file. This is optional as it may not exist.
    pub design_compose_screenshot_path: Option<&'static str>,
}

impl ParityTest {
    pub fn design_filename(&self) -> String {
        let mut dh = DefaultHasher::new();
        self.rendering_options.hash(&mut dh);
        let node_sanitized = self.node.replace('#', "").replace(' ', "_");
        format!("{}_{}_{}.dcf", self.doc_id, node_sanitized, dh.finish())
    }

    pub fn image_filename(&self) -> String {
        let mut dh = DefaultHasher::new();
        self.rendering_options.hash(&mut dh);
        let node_sanitized = self.node.replace('#', "").replace(' ', "_");
        format!("{}_{}_{}.png", self.doc_id, node_sanitized, dh.finish())
    }
}

// Tests are maintained by the Design Compose team.
// Binary serialized docs (i.e. ".dcf" files) are cached in `./submodules/automotive-design-compose/integration-tests/validation/src/main/assets/figma/`
// Refer to the document in question in Figma via the `doc_id` member. For example:
// https://www.figma.com/design/JIjE9oKQbq8ipi66ab5UaK/ where JIjE9oKQbq8ipi66ab5UaK is `doc_id`.
// If you don't have access to specific docs, contact the `automotive-design-compose` maintainers.
// Test dimensions are driven by the dimension of the `node` member in the design doc. It might be possible to obviate the need
// to specify this in time.
pub const TESTS: [ParityTest; 43] = [
    ParityTest {
        // 0
        name: "Layout Test Stage",
        doc_id: "Gv63fYTzpeH2ZtxP4go31E",
        node: "#stage",
        rendering_options: None,
        design_compose_document_path: Some("LayoutTestsDoc_Gv63fYTzpeH2ZtxP4go31E.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Layout-Tests.png"),
    },
    ParityTest {
        // 1
        name: "Layout Test Stuff",
        doc_id: "Gv63fYTzpeH2ZtxP4go31E",
        node: "#stage-stuff",
        rendering_options: None,
        design_compose_document_path: Some("LayoutTestsDoc_Gv63fYTzpeH2ZtxP4go31E.dcf"),
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 2
        name: "Layout Test Children",
        doc_id: "Gv63fYTzpeH2ZtxP4go31E",
        node: "#stage-children",
        rendering_options: None,
        design_compose_document_path: Some("LayoutTestsDoc_Gv63fYTzpeH2ZtxP4go31E.dcf"),
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 3
        name: "Layout Test Rotations",
        doc_id: "Gv63fYTzpeH2ZtxP4go31E",
        node: "#stage-rotations",
        rendering_options: None,
        design_compose_document_path: Some("LayoutTestsDoc_Gv63fYTzpeH2ZtxP4go31E.dcf"),
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 4
        name: "Layout Test Text",
        doc_id: "Gv63fYTzpeH2ZtxP4go31E",
        node: "#stagetext",
        rendering_options: None,
        design_compose_document_path: Some("LayoutTestsDoc_Gv63fYTzpeH2ZtxP4go31E.dcf"),
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 5
        name: "Layout Test Constraints",
        doc_id: "Gv63fYTzpeH2ZtxP4go31E",
        node: "#stage-constraints",
        rendering_options: None,
        design_compose_document_path: Some("LayoutTestsDoc_Gv63fYTzpeH2ZtxP4go31E.dcf"),
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 6
        name: "Layout Test Line",
        doc_id: "Gv63fYTzpeH2ZtxP4go31E",
        node: "#stageline",
        rendering_options: None,
        design_compose_document_path: Some("LayoutTestsDoc_Gv63fYTzpeH2ZtxP4go31E.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/1px-Separator.png"),
    },
    ParityTest {
        // 7
        name: "Absolute Layout Alignment Test",
        doc_id: "JIjE9oKQbq8ipi66ab5UaK",
        node: "#Test",
        rendering_options: None,
        design_compose_document_path: Some("AlignmentTestDoc_JIjE9oKQbq8ipi66ab5UaK.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Alignment.png"),
    },
    ParityTest {
        // 8
        name: "Absolute Layout Alignment AutoLayout Test",
        doc_id: "JIjE9oKQbq8ipi66ab5UaK",
        node: "#AutoLayout",
        rendering_options: None,
        design_compose_document_path: Some("AlignmentTestDoc_JIjE9oKQbq8ipi66ab5UaK.dcf"),
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 9
        name: "Absolute Layout Alignment Vector Alignment Test",
        doc_id: "JIjE9oKQbq8ipi66ab5UaK",
        node: "#VectorAlignment",
        rendering_options: None,
        design_compose_document_path: None,
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 10
        name: "Absolute Layout Alignment Text Alignment Test",
        doc_id: "JIjE9oKQbq8ipi66ab5UaK",
        node: "#TextAlignment",
        rendering_options: None,
        design_compose_document_path: None,
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 11
        name: "Blendmode Tests",
        doc_id: "ZqX5i5g6inv9tANIwMMXUV",
        node: "#stage",
        rendering_options: None,
        design_compose_document_path: Some("BlendModeTestDoc_ZqX5i5g6inv9tANIwMMXUV.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Blend-Modes.png"),
    },
    ParityTest {
        // 12
        name: "Custom Brush Test",
        doc_id: "oetCBVw8gCAxmCNllXx7zO",
        node: "#MainFrame",
        rendering_options: None,
        design_compose_document_path: Some("CustomBrushTestDoc_oetCBVw8gCAxmCNllXx7zO.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Custom-Brush.png"),
    },
    ParityTest {
        // 13
        name: "Compositing Test",
        doc_id: "9g0jn7KXNloRmOZIGze2Rr",
        node: "#MainFrame",
        rendering_options: None,
        design_compose_document_path: None,
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 14
        name: "Constraints Test",
        doc_id: "KuHLbsKA23DjZPhhgHqt71",
        node: "#Horizontal",
        rendering_options: None,
        design_compose_document_path: Some("ConstraintsDoc_KuHLbsKA23DjZPhhgHqt71.dcf"),
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 15
        name: "Constraints Test",
        doc_id: "KuHLbsKA23DjZPhhgHqt71",
        node: "#Vertical",
        rendering_options: None,
        design_compose_document_path: Some("ConstraintsDoc_KuHLbsKA23DjZPhhgHqt71.dcf"),
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 16
        name: "Cross Axis Fill",
        doc_id: "GPr1cx4n3zBPwLhqlSL1ba",
        node: "#stage",
        rendering_options: None,
        design_compose_document_path: Some("CrossAxisFillTestDoc_GPr1cx4n3zBPwLhqlSL1ba.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/CrossAxis-Fill.png"),
    },
    ParityTest {
        // 17
        name: "Dials and Gauges Test",
        doc_id: "lZj6E9GtIQQE4HNLpzgETw",
        node: "#stage",
        rendering_options: None,
        design_compose_document_path: Some("DialsGaugesTestDoc_lZj6E9GtIQQE4HNLpzgETw.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Dials-Gauges.png"),
    },
    ParityTest {
        // 18
        name: "Fancy Fills Test",
        doc_id: "xQ9cunHt8VUm6xqJJ2Pjb2",
        node: "#stage",
        rendering_options: None,
        design_compose_document_path: Some("FancyFillTestDoc_xQ9cunHt8VUm6xqJJ2Pjb2.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Fancy-Fills.png"),
    },
    ParityTest {
        // 19
        name: "Fill Container Test",
        doc_id: "dB3q96FkxkTO4czn5NqnxV",
        node: "#stage",
        rendering_options: None,
        design_compose_document_path: Some("FillTestDoc_dB3q96FkxkTO4czn5NqnxV.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Fill-Container.png"),
    },
    ParityTest {
        // 20
        name: "Grid Layout Test",
        doc_id: "MBNjjSbzzKeN7nBjVoewsl",
        node: "#stage",
        rendering_options: None,
        design_compose_document_path: Some("GridLayoutDoc_MBNjjSbzzKeN7nBjVoewsl.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Grid-Layout-Documentation.png"),
    },
    ParityTest {
        // 21
        name: "Widget Grid Test",
        doc_id: "OBhNItd9i9J2LwVYuLxEIx",
        node: "#Main",
        rendering_options: None,
        design_compose_document_path: Some("GridWidgetTestDoc_OBhNItd9i9J2LwVYuLxEIx.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Grid-Widget.png"),
    },
    ParityTest {
        // 22
        name: "Hello World Test",
        doc_id: "pxVlixodJqZL95zo2RzTHl",
        node: "#MainFrame",
        rendering_options: None,
        design_compose_document_path: Some("HelloWorldDoc_pxVlixodJqZL95zo2RzTHl.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Hello.png"),
    },
    ParityTest {
        // 23
        name: "Image Update Test 1",
        doc_id: "oQw7kiy94fvdVouCYBC9T0",
        node: "#Stage",
        rendering_options: None,
        design_compose_document_path: Some("ImageUpdateTestDoc_oQw7kiy94fvdVouCYBC9T0.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Image-Update.png"),
    },
    ParityTest {
        // 24
        name: "Image Update Test 2",
        doc_id: "oQw7kiy94fvdVouCYBC9T0",
        node: "#Stage2",
        rendering_options: None,
        design_compose_document_path: None,
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 25
        name: "Item Spacing Test",
        doc_id: "YXrHBp6C6OaW5ShcCYeGJc",
        node: "#Main",
        rendering_options: None,
        design_compose_document_path: Some("ItemSpacingTestDoc_YXrHBp6C6OaW5ShcCYeGJc.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Item-Spacing.png"),
    },
    ParityTest {
        // 26
        name: "Mask Test",
        doc_id: "mEmdUVEIjvBBbV0kELPy37",
        node: "#MainFrame",
        rendering_options: None,
        design_compose_document_path: Some("MaskTestDoc_mEmdUVEIjvBBbV0kELPy37.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Masks.png"),
    },
    ParityTest {
        // 27
        name: "Shadows Test",
        doc_id: "OqK58Y46IqP4wIgKCWys48",
        node: "#Root",
        rendering_options: None,
        design_compose_document_path: Some("ShadowsTestDoc_OqK58Y46IqP4wIgKCWys48.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Shadows.png"),
    },
    ParityTest {
        // 28
        name: "Shadows Test Strokes",
        doc_id: "OqK58Y46IqP4wIgKCWys48",
        node: "Strokes",
        rendering_options: None,
        design_compose_document_path: Some("ShadowsTestDoc_OqK58Y46IqP4wIgKCWys48.dcf"),
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 29
        name: "Shadows Test With Opacity",
        doc_id: "OqK58Y46IqP4wIgKCWys48",
        node: "With Opacity",
        rendering_options: None,
        design_compose_document_path: Some("ShadowsTestDoc_OqK58Y46IqP4wIgKCWys48.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Shadows.png"),
    },
    ParityTest {
        // 30
        name: "Telltales Test",
        doc_id: "TZgHrKWx8wvQM7UPTyEpmz",
        node: "#Main",
        rendering_options: None,
        design_compose_document_path: Some("TelltaleTestDoc_TZgHrKWx8wvQM7UPTyEpmz.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Telltales.png"),
    },
    ParityTest {
        // 31
        name: "Text Elide Test",
        doc_id: "oQ7nK49Ya5PJ3GpjI5iy8d",
        node: "#stage",
        rendering_options: None,
        design_compose_document_path: Some("TextElideTestDoc_oQ7nK49Ya5PJ3GpjI5iy8d.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Text-Elide.png"),
    },
    ParityTest {
        // 32
        name: "Text Resizing Test",
        doc_id: "kAoYvgHkPzA4J4pALZ3Xhg",
        node: "#MainFrame",
        rendering_options: None,
        design_compose_document_path: None,
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 33
        name: "Variable Border Test",
        doc_id: "MWnVAfW3FupV4VMLNR1m67",
        node: "#MainFrame",
        rendering_options: None,
        design_compose_document_path: Some("VariableBorderTestDoc_MWnVAfW3FupV4VMLNR1m67.dcf"),
        design_compose_screenshot_path: Some("RenderAllExamples/Variable-Borders.png"),
    },
    ParityTest {
        // 34
        name: "Vector Rendering Test",
        doc_id: "Z3ucY0wMAbIwZIa6mLEWIK",
        node: "#stage",
        rendering_options: None,
        design_compose_document_path: None,
        design_compose_screenshot_path: Some("RenderAllExamples/Vector-Rendering.png"),
    },
    ParityTest {
        // 35
        name: "Harry",
        doc_id: "cluster_legacy.dcf",
        node: "#HAR-stage",
        rendering_options: None,
        design_compose_document_path: None,
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 36
        name: "Clip Content test",
        doc_id: "8fNrwkyjNOSka9eIb6zCoi",
        node: "#Root",
        rendering_options: None,
        design_compose_document_path: None,
        design_compose_screenshot_path: None,
    },
    ParityTest {
        // 37
        name: "Theming - Default",
        doc_id: "HhGxvL4aHhP8ALsLNz56TP",
        node: "#stage",
        rendering_options: None,
        design_compose_document_path: None,
        design_compose_screenshot_path: Some("RenderAllExamples/Variable-Modes.png"),
    },
    ParityTest {
        // 38
        name: "Theming - material-theme - Default",
        doc_id: "HhGxvL4aHhP8ALsLNz56TP",
        node: "#stage",
        rendering_options: Some(RenderingOptions {
            theme: Some("material-theme"),
            variable_mode: None,
        }),
        design_compose_document_path: None,
        design_compose_screenshot_path: Some("VariableThemesModes/MaterialFigma.png"),
    },
    ParityTest {
        // 39
        name: "Theming - material-theme - Dark",
        doc_id: "HhGxvL4aHhP8ALsLNz56TP",
        node: "#stage",
        rendering_options: Some(RenderingOptions {
            theme: Some("material-theme"),
            variable_mode: Some("Dark"),
        }),
        design_compose_document_path: None,
        design_compose_screenshot_path: Some("VariableThemesModes/MaterialFigmaDark.png"),
    },
    ParityTest {
        // 40
        name: "Theming - my-theme - Light",
        doc_id: "HhGxvL4aHhP8ALsLNz56TP",
        node: "#stage",
        rendering_options: Some(RenderingOptions {
            theme: Some("my-theme"),
            variable_mode: Some("Light"),
        }),
        design_compose_document_path: None,
        design_compose_screenshot_path: Some("VariableThemesModes/MyThemeFigma.png"),
    },
    ParityTest {
        // 41
        name: "Theming - my-theme",
        doc_id: "HhGxvL4aHhP8ALsLNz56TP",
        node: "#stage",
        rendering_options: Some(RenderingOptions {
            theme: Some("my-theme"),
            variable_mode: Some("Dark"),
        }),
        design_compose_document_path: None,
        design_compose_screenshot_path: Some("VariableThemesModes/MyThemeFigmaDark.png"),
    },
    ParityTest {
        // 42
        name: "HAR Text Test",
        doc_id: "bdRbQ52MXghWcFZZEHvV6K",
        node: "#stage",
        rendering_options: None,
        design_compose_document_path: None,
        design_compose_screenshot_path: None,
    },
    // this download hangs waaay too long.
    // ParityTest {
    //     name: "Very Large File Test",
    //     doc_id: "f5zC8J6uGPzsWLUeE4AW4D",
    //     node: "5 - android auto",
    //     golden: None,
    // },
];

/// Generated by build.rs
pub mod design_compose_parity {
    include!(concat!(env!("OUT_DIR"), "/design_compose_parity.rs"));
}
