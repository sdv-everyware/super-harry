# Copyright (C) 2026 The Android Open Source Project
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#      http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

import os


def main():
    script_dir = os.path.dirname(os.path.abspath(__file__))
    output_dir = os.path.join(script_dir, "svg_tests")
    os.makedirs(output_dir, exist_ok=True)

    print(f"Generating SVG tests into: {output_dir}")

    svg_files = {}

    # Helper to register an SVG
    def add_svg(name, width, height, body):
        svg_content = f"""<svg width="{width}" height="{height}" viewBox="0 0 {width} {height}" xmlns="http://www.w3.org/2000/svg">
{body}
</svg>"""
        svg_files[name] = svg_content

    # ==========================================
    # Tier 1: Feature Coverage (8 per feature)
    # ==========================================

    # --- Feature 1.1: Paths ---
    # Path 1: Simple Line Segments
    add_svg(
        "t1_path_lines",
        100,
        100,
        '<path d="M 10 10 L 90 10 L 90 90 L 10 90 Z" fill="#ff5555" stroke="#333" stroke-width="4"/>',
    )
    # Path 2: Quadratic Bezier curves
    add_svg(
        "t1_path_quadratic",
        100,
        100,
        '<path d="M 10 50 Q 50 10 90 50 Q 50 90 10 50 Z" fill="#55ff55" stroke="#333" stroke-width="4"/>',
    )
    # Path 3: Cubic Bezier curves
    add_svg(
        "t1_path_cubic",
        100,
        100,
        '<path d="M 10 50 C 10 10, 90 10, 90 50 C 90 90, 10 90, 10 50 Z" fill="#5555ff" stroke="#333" stroke-width="4"/>',
    )
    # Path 4: Arcs
    add_svg(
        "t1_path_arc",
        100,
        100,
        '<path d="M 10 50 A 40 40 0 1 1 90 50 A 40 40 0 1 1 10 50 Z" fill="#ffff55" stroke="#333" stroke-width="4"/>',
    )
    # Path 5: Compound Paths (subpaths)
    add_svg(
        "t1_path_compound",
        100,
        100,
        '<path d="M 10 10 H 90 V 90 H 10 Z M 30 30 V 70 H 70 V 30 Z" fill="#ff55ff" stroke="#333" stroke-width="4" fill-rule="evenodd"/>',
    )
    # Path 6: Mixed commands path
    add_svg(
        "t1_path_mixed",
        100,
        100,
        '<path d="M 10 10 H 90 V 40 Q 50 90 10 40 Z" fill="#55ffff" stroke="#333" stroke-width="3"/>',
    )
    # Path 7: Path with open curve (no Close command)
    add_svg(
        "t1_path_open",
        100,
        100,
        '<path d="M 10 80 Q 50 10 90 80" fill="none" stroke="#ff8800" stroke-width="6"/>',
    )
    # Path 8: Multiple subpaths with separate fills/strokes
    add_svg(
        "t1_path_multi_sub",
        100,
        100,
        '<path d="M 10 30 H 40 V 70 H 10 Z M 60 30 H 90 V 70 H 60 Z" fill="#00aa88" stroke="#333" stroke-width="2"/>',
    )

    # --- Feature 1.2: Shapes ---
    # Shape 1: Rectangle (no corner radius)
    add_svg(
        "t1_shape_rect",
        100,
        100,
        '<rect x="15" y="15" width="70" height="70" fill="#ff3333" stroke="#222" stroke-width="5"/>',
    )
    # Shape 2: Round Rectangle
    add_svg(
        "t1_shape_round_rect",
        100,
        100,
        '<rect x="15" y="15" width="70" height="70" rx="15" ry="15" fill="#33ff33" stroke="#222" stroke-width="5"/>',
    )
    # Shape 3: Circle
    add_svg(
        "t1_shape_circle",
        100,
        100,
        '<circle cx="50" cy="50" r="40" fill="#3333ff" stroke="#222" stroke-width="5"/>',
    )
    # Shape 4: Ellipse
    add_svg(
        "t1_shape_ellipse",
        100,
        100,
        '<ellipse cx="50" cy="50" rx="40" ry="25" fill="#ffff33" stroke="#222" stroke-width="5"/>',
    )
    # Shape 5: Polygon (Triangle)
    add_svg(
        "t1_shape_polygon",
        100,
        100,
        '<polygon points="50,15 90,85 10,85" fill="#ff33ff" stroke="#222" stroke-width="5"/>',
    )
    # Shape 6: Polyline
    add_svg(
        "t1_shape_polyline",
        100,
        100,
        '<polyline points="10,50 30,20 50,80 70,20 90,50" fill="none" stroke="#33ffff" stroke-width="6"/>',
    )
    # Shape 7: Square
    add_svg(
        "t1_shape_square",
        100,
        100,
        '<rect x="20" y="20" width="60" height="60" fill="#ff8800" stroke="#333" stroke-width="3"/>',
    )
    # Shape 8: Star (Polygon)
    add_svg(
        "t1_shape_star",
        100,
        100,
        '<polygon points="50,5 64,36 98,36 70,57 81,91 50,70 19,91 30,57 2,36 36,36" fill="#8800ff" stroke="#333" stroke-width="2"/>',
    )

    # --- Feature 1.3: Transforms ---
    # Transform 1: Translate
    add_svg(
        "t1_transform_translate",
        100,
        100,
        '<rect x="0" y="0" width="40" height="40" fill="#ff5555" transform="translate(30, 30)"/>',
    )
    # Transform 2: Rotate
    add_svg(
        "t1_transform_rotate",
        100,
        100,
        '<rect x="30" y="30" width="40" height="40" fill="#55ff55" transform="rotate(45, 50, 50)"/>',
    )
    # Transform 3: Scale
    add_svg(
        "t1_transform_scale",
        100,
        100,
        '<rect x="20" y="20" width="30" height="30" fill="#5555ff" transform="scale(2)"/>',
    )
    # Transform 4: SkewX
    add_svg(
        "t1_transform_skewx",
        100,
        100,
        '<rect x="25" y="25" width="50" height="50" fill="#ffff55" transform="skewX(20)"/>',
    )
    # Transform 5: SkewY
    add_svg(
        "t1_transform_skewy",
        100,
        100,
        '<rect x="25" y="25" width="50" height="50" fill="#ff55ff" transform="skewY(20)"/>',
    )
    # Transform 6: Matrix (2D affine)
    add_svg(
        "t1_transform_matrix",
        100,
        100,
        '<rect x="20" y="20" width="40" height="40" fill="#55ffff" transform="matrix(1 0.5 -0.5 1 20 0)"/>',
    )
    # Transform 7: Nested transforms (grouped transform + child transform)
    add_svg(
        "t1_transform_nested",
        100,
        100,
        '<g transform="translate(50,50)"><circle cx="0" cy="0" r="20" fill="#ff3333" transform="scale(1.5, 0.7) rotate(30)"/></g>',
    )
    # Transform 8: Translate + Scale + Rotate combination
    add_svg(
        "t1_transform_combo",
        100,
        100,
        '<rect x="10" y="10" width="45" height="45" fill="#33cc33" transform="translate(20,20) rotate(15) scale(0.8)"/>',
    )

    # --- Feature 1.4: Fills/Strokes ---
    # Fill/Stroke 1: Solid Fill and Stroke
    add_svg(
        "t1_fill_stroke_solid",
        100,
        100,
        '<rect x="15" y="15" width="70" height="70" fill="#ff4444" stroke="#44ff44" stroke-width="8"/>',
    )
    # Fill/Stroke 2: Nonzero fill rule
    add_svg(
        "t1_fill_stroke_nonzero",
        100,
        100,
        '<path d="M 10 10 H 90 V 90 H 10 Z M 30 30 H 70 V 70 H 30 Z" fill="#3333ff" fill-rule="nonzero"/>',
    )
    # Fill/Stroke 3: Evenodd fill rule
    add_svg(
        "t1_fill_stroke_evenodd",
        100,
        100,
        '<path d="M 10 10 H 90 V 90 H 10 Z M 30 30 H 70 V 70 H 30 Z" fill="#3333ff" fill-rule="evenodd"/>',
    )
    # Fill/Stroke 4: Stroke Cap Butt
    add_svg(
        "t1_fill_stroke_cap_butt",
        100,
        100,
        '<path d="M 20 30 H 80 M 20 70 H 80" stroke="#ff00ff" stroke-width="12" stroke-linecap="butt"/>',
    )
    # Fill/Stroke 5: Stroke Cap Round
    add_svg(
        "t1_fill_stroke_cap_round",
        100,
        100,
        '<path d="M 20 30 H 80 M 20 70 H 80" stroke="#ff00ff" stroke-width="12" stroke-linecap="round"/>',
    )
    # Fill/Stroke 6: Stroke Cap Square
    add_svg(
        "t1_fill_stroke_cap_square",
        100,
        100,
        '<path d="M 20 30 H 80 M 20 70 H 80" stroke="#ff00ff" stroke-width="12" stroke-linecap="square"/>',
    )
    # Fill/Stroke 7: Stroke Join Miter
    add_svg(
        "t1_fill_stroke_join_miter",
        100,
        100,
        '<polyline points="10,80 50,20 90,80" fill="none" stroke="#00ffff" stroke-width="15" stroke-linejoin="miter" stroke-miterlimit="4"/>',
    )
    # Fill/Stroke 8: Stroke Join Round/Bevel
    add_svg(
        "t1_fill_stroke_join_bevel",
        100,
        100,
        '<polyline points="10,80 50,20 90,80" fill="none" stroke="#00ffff" stroke-width="15" stroke-linejoin="bevel"/>',
    )

    # --- Feature 1.5: Gradients ---
    # Gradient 1: Horizontal Linear Gradient
    add_svg(
        "t1_gradient_linear_h",
        100,
        100,
        '<defs><linearGradient id="g1" x1="0" y1="0" x2="1" y2="0">'
        '<stop offset="0%" stop-color="#ff0000"/><stop offset="100%" stop-color="#0000ff"/>'
        "</linearGradient></defs>"
        '<rect x="10" y="10" width="80" height="80" fill="url(#g1)"/>',
    )
    # Gradient 2: Vertical Linear Gradient
    add_svg(
        "t1_gradient_linear_v",
        100,
        100,
        '<defs><linearGradient id="g2" x1="0" y1="0" x2="0" y2="1">'
        '<stop offset="0%" stop-color="#ffff00"/><stop offset="100%" stop-color="#ff00ff"/>'
        "</linearGradient></defs>"
        '<rect x="10" y="10" width="80" height="80" fill="url(#g2)"/>',
    )
    # Gradient 3: Diagonal Linear Gradient
    add_svg(
        "t1_gradient_linear_diag",
        100,
        100,
        '<defs><linearGradient id="g3" x1="0" y1="0" x2="1" y2="1">'
        '<stop offset="0%" stop-color="#00ff00"/><stop offset="50%" stop-color="#ffffff"/><stop offset="100%" stop-color="#ff0000"/>'
        "</linearGradient></defs>"
        '<rect x="10" y="10" width="80" height="80" fill="url(#g3)"/>',
    )
    # Gradient 4: Radial Gradient Centered
    add_svg(
        "t1_gradient_radial_center",
        100,
        100,
        '<defs><radialGradient id="g4" cx="0.5" cy="0.5" r="0.5">'
        '<stop offset="0%" stop-color="#ff0000" stop-opacity="1"/>'
        '<stop offset="100%" stop-color="#00ff00" stop-opacity="0"/>'
        "</radialGradient></defs>"
        '<rect x="10" y="10" width="80" height="80" fill="url(#g4)"/>',
    )
    # Gradient 5: Multiple stops linear gradient
    add_svg(
        "t1_gradient_linear_multi_stop",
        100,
        100,
        '<defs><linearGradient id="g5" x1="0" y1="0" x2="1" y2="0">'
        '<stop offset="0%" stop-color="#ff0000"/>'
        '<stop offset="25%" stop-color="#ffff00"/>'
        '<stop offset="50%" stop-color="#00ff00"/>'
        '<stop offset="75%" stop-color="#00ffff"/>'
        '<stop offset="100%" stop-color="#0000ff"/>'
        "</linearGradient></defs>"
        '<rect x="10" y="10" width="80" height="80" fill="url(#g5)"/>',
    )
    # Gradient 6: Linear Gradient Stroke
    add_svg(
        "t1_gradient_linear_stroke",
        100,
        100,
        '<defs><linearGradient id="g6" x1="0" y1="0" x2="1" y2="1">'
        '<stop offset="0%" stop-color="#ff00ff"/><stop offset="100%" stop-color="#00ffff"/>'
        "</linearGradient></defs>"
        '<rect x="15" y="15" width="70" height="70" fill="none" stroke="url(#g6)" stroke-width="10"/>',
    )
    # Gradient 7: Radial Gradient Stroke
    add_svg(
        "t1_gradient_radial_stroke",
        100,
        100,
        '<defs><radialGradient id="g7" cx="0.5" cy="0.5" r="0.5">'
        '<stop offset="0%" stop-color="#000000"/><stop offset="100%" stop-color="#ff8800"/>'
        "</radialGradient></defs>"
        '<circle cx="50" cy="50" r="35" fill="none" stroke="url(#g7)" stroke-width="12"/>',
    )
    # Gradient 8: Semi-transparent gradients
    add_svg(
        "t1_gradient_transparent",
        100,
        100,
        '<defs><linearGradient id="g8" x1="0" y1="0" x2="1" y2="0">'
        '<stop offset="0%" stop-color="#ff0000" stop-opacity="0.8"/>'
        '<stop offset="100%" stop-color="#000000" stop-opacity="0.1"/>'
        "</linearGradient></defs>"
        '<rect x="10" y="10" width="80" height="80" fill="url(#g8)"/>',
    )

    # --- Feature 1.6: Grouping ---
    # Grouping 1: Simple Group with Children
    add_svg(
        "t1_group_simple",
        100,
        100,
        '<g><rect x="10" y="10" width="30" height="30" fill="#f00"/>'
        '<rect x="50" y="50" width="40" height="40" fill="#0f0"/></g>',
    )
    # Grouping 2: Group with Transform
    add_svg(
        "t1_group_transform",
        100,
        100,
        '<g transform="rotate(45, 50, 50)">'
        '<rect x="25" y="25" width="50" height="50" fill="#ff00ff" stroke="#000" stroke-width="2"/>'
        "</g>",
    )
    # Grouping 3: Group with Opacity
    add_svg(
        "t1_group_opacity",
        100,
        100,
        '<g opacity="0.6">'
        '<circle cx="35" cy="50" r="25" fill="#ff0000"/>'
        '<circle cx="65" cy="50" r="25" fill="#0000ff"/>'
        "</g>",
    )
    # Grouping 4: Group overriding attributes (fill/stroke)
    add_svg(
        "t1_group_overrides",
        100,
        100,
        '<g fill="#ffff00" stroke="#ff0000" stroke-width="3">'
        '<circle cx="30" cy="50" r="20"/>'
        '<rect x="55" y="30" width="30" height="40"/>'
        "</g>",
    )
    # Grouping 5: Nested groups
    add_svg(
        "t1_group_nested",
        100,
        100,
        '<g transform="translate(10, 10)">'
        '<g transform="scale(0.8)">'
        '<rect x="10" y="10" width="80" height="80" fill="#00ffcc"/>'
        "</g>"
        "</g>",
    )
    # Grouping 6: Group with mixed opacity and transform
    add_svg(
        "t1_group_complex",
        100,
        100,
        '<g opacity="0.7" transform="translate(10, 0) rotate(10, 50, 50)">'
        '<rect x="20" y="20" width="40" height="60" fill="#0000ff"/>'
        '<circle cx="60" cy="50" r="20" fill="#ff00ff"/>'
        "</g>",
    )
    # Grouping 7: Group with nested transforms and strokes
    add_svg(
        "t1_group_nested_transforms",
        100,
        100,
        '<g transform="translate(20,20)"><g transform="rotate(30)">'
        '<rect x="0" y="0" width="30" height="30" fill="none" stroke="#ff3333" stroke-width="4"/>'
        "</g></g>",
    )
    # Grouping 8: Multiple siblings groups
    add_svg(
        "t1_group_siblings",
        100,
        100,
        '<g fill="#ff5555"><rect x="10" y="10" width="30" height="30"/></g>'
        '<g fill="#5555ff"><rect x="60" y="60" width="30" height="30"/></g>',
    )

    # --- Feature 1.7: Defs/Use ---
    # Defs/Use 1: Basic Use of Rect
    add_svg(
        "t1_defs_use_basic",
        100,
        100,
        '<defs><rect id="r1" x="0" y="0" width="40" height="40" fill="#ff3333"/></defs>'
        '<use href="#r1" x="10" y="10"/>'
        '<use href="#r1" x="50" y="50"/>',
    )
    # Defs/Use 2: Use of Path
    add_svg(
        "t1_defs_use_path",
        100,
        100,
        '<defs><path id="p1" d="M 0 20 L 20 0 L 40 20 Z" fill="#00ff00" stroke="#000" stroke-width="2"/></defs>'
        '<use href="#p1" x="10" y="20"/>'
        '<use href="#p1" x="50" y="50"/>',
    )
    # Defs/Use 3: Use of Group
    add_svg(
        "t1_defs_use_group",
        100,
        100,
        '<defs><g id="g_def"><rect x="0" y="0" width="20" height="20" fill="#0000ff"/>'
        '<circle cx="30" cy="10" r="10" fill="#ff00ff"/></g></defs>'
        '<use href="#g_def" x="10" y="20"/>'
        '<use href="#g_def" x="50" y="60"/>',
    )
    # Defs/Use 4: Use with overridden fill
    add_svg(
        "t1_defs_use_fill_override",
        100,
        100,
        '<defs><rect id="r_no_fill" x="0" y="0" width="30" height="30"/></defs>'
        '<use href="#r_no_fill" x="10" y="30" fill="#ff0000"/>'
        '<use href="#r_no_fill" x="60" y="30" fill="#ffff00"/>',
    )
    # Defs/Use 5: Nested Defs/Use (use references another use/group)
    add_svg(
        "t1_defs_use_nested",
        100,
        100,
        "<defs>"
        '<rect id="base_rect" x="0" y="0" width="20" height="20" fill="#00ffff"/>'
        '<g id="compound_use"><use href="#base_rect" x="0" y="0"/><use href="#base_rect" x="25" y="25"/></g>'
        "</defs>"
        '<use href="#compound_use" x="20" y="20"/>',
    )
    # Defs/Use 6: Use with scaling transform
    add_svg(
        "t1_defs_use_transform",
        100,
        100,
        '<defs><rect id="r_trans" x="0" y="0" width="20" height="20" fill="#ff8800"/></defs>'
        '<use href="#r_trans" x="20" y="20" transform="scale(2)"/>',
    )
    # Defs/Use 7: Use of polygon with opacity
    add_svg(
        "t1_defs_use_opacity",
        100,
        100,
        '<defs><polygon id="tri" points="15,0 30,30 0,30" fill="#8800ff"/></defs>'
        '<use href="#tri" x="10" y="30" opacity="0.5"/>'
        '<use href="#tri" x="50" y="30" opacity="0.9"/>',
    )
    # Defs/Use 8: Multiple nested uses
    add_svg(
        "t1_defs_use_deep",
        100,
        100,
        "<defs>"
        '<circle id="c_deep" cx="10" cy="10" r="10" fill="#33cc33"/>'
        '<g id="g_deep"><use href="#c_deep" x="0" y="0"/><use href="#c_deep" x="20" y="0"/></g>'
        "</defs>"
        '<use href="#g_deep" x="30" y="40"/>',
    )

    # ==========================================
    # Tier 2: Boundary & Corner Cases (6 per feature)
    # ==========================================

    # --- Feature 2.1: Empty/Zero Bounds ---
    # Case 1: Empty path
    add_svg("t2_bounds_empty_path", 100, 100, '<path d="" fill="#ff0000"/>')
    # Case 2: Path with only Move command
    add_svg(
        "t2_bounds_move_only",
        100,
        100,
        '<path d="M 50 50" fill="#00ff00" stroke="#000" stroke-width="4"/>',
    )
    # Case 3: Rectangle with zero size
    add_svg(
        "t2_bounds_zero_rect",
        100,
        100,
        '<rect x="10" y="10" width="0" height="0" fill="#0000ff"/>',
    )
    # Case 4: Circle with zero radius
    add_svg(
        "t2_bounds_zero_circle",
        100,
        100,
        '<circle cx="50" cy="50" r="0" fill="#ffff00"/>',
    )
    # Case 5: Ellipse with zero rx/ry
    add_svg(
        "t2_bounds_zero_ellipse",
        100,
        100,
        '<ellipse cx="50" cy="50" rx="0" ry="20" fill="#ff00ff"/>',
    )
    # Case 6: Polyline with empty/no points
    add_svg(
        "t2_bounds_empty_polyline",
        100,
        100,
        '<polyline points="" stroke="#00ffff" stroke-width="2"/>',
    )

    # --- Feature 2.2: Extremely Thick Strokes ---
    # Case 1: Stroke width equal to shape dimensions
    add_svg(
        "t2_stroke_thick_equal",
        100,
        100,
        '<rect x="25" y="25" width="50" height="50" fill="#ff3333" stroke="#222" stroke-width="50"/>',
    )
    # Case 2: Stroke width much larger than shape dimensions
    add_svg(
        "t2_stroke_thick_huge",
        100,
        100,
        '<circle cx="50" cy="50" r="10" fill="#33ff33" stroke="#000" stroke-width="80"/>',
    )
    # Case 3: Path with extremely small stroke width
    add_svg(
        "t2_stroke_thin_extreme",
        100,
        100,
        '<rect x="10" y="10" width="80" height="80" fill="#3333ff" stroke="#000" stroke-width="0.000001"/>',
    )
    # Case 4: Zero stroke width
    add_svg(
        "t2_stroke_zero_width",
        100,
        100,
        '<rect x="10" y="10" width="80" height="80" fill="#ffff00" stroke="#000" stroke-width="0"/>',
    )
    # Case 5: Extremely thick line segment
    add_svg(
        "t2_stroke_thick_line",
        100,
        100,
        '<line x1="10" y1="50" x2="90" y2="50" stroke="#ff00ff" stroke-width="90"/>',
    )
    # Case 6: Thick stroke on tiny ellipse
    add_svg(
        "t2_stroke_thick_ellipse",
        100,
        100,
        '<ellipse cx="50" cy="50" rx="5" ry="5" fill="#00ffff" stroke="#333" stroke-width="60"/>',
    )

    # --- Feature 2.3: Invalid / Fallback Values ---
    # Case 1: Invalid color name (should fallback/render transparent or default)
    add_svg(
        "t2_invalid_color",
        100,
        100,
        '<rect x="10" y="10" width="80" height="80" fill="not-a-color-xyz" stroke="#000" stroke-width="4"/>',
    )
    # Case 2: Negative stroke width
    add_svg(
        "t2_invalid_stroke_width",
        100,
        100,
        '<rect x="10" y="10" width="80" height="80" fill="#00ff00" stroke="#000" stroke-width="-5"/>',
    )
    # Case 3: Negative radius
    add_svg(
        "t2_invalid_radius",
        100,
        100,
        '<circle cx="50" cy="50" r="-20" fill="#0000ff"/>',
    )
    # Case 4: Out of bounds opacity (> 1.0)
    add_svg(
        "t2_invalid_opacity_high",
        100,
        100,
        '<rect x="10" y="10" width="80" height="80" fill="#ffff00" opacity="2.5"/>',
    )
    # Case 5: Out of bounds opacity (< 0.0)
    add_svg(
        "t2_invalid_opacity_low",
        100,
        100,
        '<rect x="10" y="10" width="80" height="80" fill="#ff00ff" opacity="-0.5"/>',
    )
    # Case 6: Path with invalid commands (should parse up to error or skip)
    add_svg(
        "t2_invalid_path_cmds",
        100,
        100,
        '<path d="M 10 10 L 90 10 X 90 90 L 10 90 Z" fill="#00ffff" stroke="#000" stroke-width="4"/>',
    )

    # --- Feature 2.4: Extreme Gradient Coordinates ---
    # Case 1: Linear gradient with identical start/end points
    add_svg(
        "t2_gradient_extreme_coincident",
        100,
        100,
        '<defs><linearGradient id="eg1" x1="0.5" y1="0.5" x2="0.5" y2="0.5">'
        '<stop offset="0%" stop-color="#ff0000"/><stop offset="100%" stop-color="#0000ff"/>'
        "</linearGradient></defs>"
        '<rect x="10" y="10" width="80" height="80" fill="url(#eg1)"/>',
    )
    # Case 2: Linear gradient stops out of order (0.8 then 0.2)
    add_svg(
        "t2_gradient_stops_out_of_order",
        100,
        100,
        '<defs><linearGradient id="eg2" x1="0" y1="0" x2="1" y2="0">'
        '<stop offset="80%" stop-color="#ff0000"/><stop offset="20%" stop-color="#0000ff"/>'
        "</linearGradient></defs>"
        '<rect x="10" y="10" width="80" height="80" fill="url(#eg2)"/>',
    )
    # Case 3: Gradient with no stops
    add_svg(
        "t2_gradient_no_stops",
        100,
        100,
        '<defs><linearGradient id="eg3" x1="0" y1="0" x2="1" y2="1"></linearGradient></defs>'
        '<rect x="10" y="10" width="80" height="80" fill="url(#eg3)"/>',
    )
    # Case 4: Gradient with 1 stop
    add_svg(
        "t2_gradient_one_stop",
        100,
        100,
        '<defs><linearGradient id="eg4" x1="0" y1="0" x2="1" y2="1">'
        '<stop offset="50%" stop-color="#00ff00"/>'
        "</linearGradient></defs>"
        '<rect x="10" y="10" width="80" height="80" fill="url(#eg4)"/>',
    )
    # Case 5: Radial gradient with zero radius
    add_svg(
        "t2_gradient_radial_zero_r",
        100,
        100,
        '<defs><radialGradient id="eg5" cx="0.5" cy="0.5" r="0">'
        '<stop offset="0%" stop-color="#ffff00"/><stop offset="100%" stop-color="#ff0000"/>'
        "</radialGradient></defs>"
        '<rect x="10" y="10" width="80" height="80" fill="url(#eg5)"/>',
    )
    # Case 6: Gradient stops with offsets outside [0, 1]
    add_svg(
        "t2_gradient_stops_outside",
        100,
        100,
        '<defs><linearGradient id="eg6" x1="0" y1="0" x2="1" y2="0">'
        '<stop offset="-0.5" stop-color="#ff00ff"/>'
        '<stop offset="1.5" stop-color="#00ffff"/>'
        "</linearGradient></defs>"
        '<rect x="10" y="10" width="80" height="80" fill="url(#eg6)"/>',
    )

    # ==========================================
    # Tier 3: Cross-Feature Combinations (10 cases)
    # ==========================================

    # Combo 1: Path + Matrix transform + Diagonal Linear Gradient
    add_svg(
        "t3_combo_bezier_matrix_gradient",
        100,
        100,
        '<defs><linearGradient id="c_g1" x1="0" y1="0" x2="1" y2="1">'
        '<stop offset="0%" stop-color="#ff3333"/><stop offset="100%" stop-color="#3333ff"/>'
        "</linearGradient></defs>"
        '<path d="M 10 50 Q 50 10 90 50 L 90 90 Z" fill="url(#c_g1)" transform="matrix(0.8 0.3 -0.3 0.8 15 5)"/>',
    )

    # Combo 2: Group with Rotation transform + Rect + Circle + Solid stroke & fill
    add_svg(
        "t3_combo_group_rotate_shapes",
        100,
        100,
        '<g transform="rotate(30, 50, 50)">'
        '<rect x="15" y="15" width="40" height="40" fill="#ffaa00" stroke="#333" stroke-width="4"/>'
        '<circle cx="70" cy="70" r="20" fill="#00aaff" stroke="#333" stroke-width="4"/>'
        "</g>",
    )

    # Combo 3: Defs/Use + Scale transform + Radial Gradient fill
    add_svg(
        "t3_combo_defs_use_scale_radial",
        100,
        100,
        "<defs>"
        '<radialGradient id="c_g2" cx="0.5" cy="0.5" r="0.5">'
        '<stop offset="0%" stop-color="#ffffff"/><stop offset="100%" stop-color="#ff00ff"/>'
        "</radialGradient>"
        '<rect id="c_r1" x="0" y="0" width="30" height="30" fill="url(#c_g2)"/>'
        "</defs>"
        '<use href="#c_r1" x="10" y="10" transform="scale(1.5)"/>'
        '<use href="#c_r1" x="30" y="30" transform="scale(0.8)"/>',
    )

    # Combo 4: Compound path (evenodd fill rule) + Group opacity + Translation
    add_svg(
        "t3_combo_compound_evenodd_opacity",
        100,
        100,
        '<g opacity="0.75" transform="translate(10, 10)">'
        '<path d="M 10 10 H 70 V 70 H 10 Z M 25 25 V 55 H 55 V 25 Z" fill="#00ff88" stroke="#000" stroke-width="3" fill-rule="evenodd"/>'
        "</g>",
    )

    # Combo 5: Polyline + Stroke miter limit + Linear Gradient stroke
    add_svg(
        "t3_combo_polyline_miter_gradient_stroke",
        100,
        100,
        '<defs><linearGradient id="c_g3" x1="0" y1="0" x2="1" y2="0">'
        '<stop offset="0%" stop-color="#ff0000"/><stop offset="100%" stop-color="#ffff00"/>'
        "</linearGradient></defs>"
        '<polyline points="10,80 30,10 50,80 70,10 90,80" fill="none" stroke="url(#c_g3)" stroke-width="8" stroke-linejoin="miter" stroke-miterlimit="2"/>',
    )

    # Combo 6: Defs/Use referencing a group containing paths and shapes + Matrix transform + Skew
    add_svg(
        "t3_combo_use_group_matrix_skew",
        100,
        100,
        "<defs>"
        '<g id="c_group">'
        '<path d="M 10 10 L 30 10 L 20 30 Z" fill="#ff0055"/>'
        '<circle cx="20" cy="20" r="10" fill="none" stroke="#000" stroke-width="2"/>'
        "</g>"
        "</defs>"
        '<use href="#c_group" transform="matrix(1 0 0.5 1 20 10) skewX(10)"/>',
    )

    # Combo 7: Path with arcs + Radial Gradient stroke + Linear Gradient fill
    add_svg(
        "t3_combo_path_arc_dual_gradients",
        100,
        100,
        "<defs>"
        '<linearGradient id="c_fill" x1="0" y1="0" x2="1" y2="1">'
        '<stop offset="0%" stop-color="#ff8800"/><stop offset="100%" stop-color="#ffff00"/>'
        "</linearGradient>"
        '<radialGradient id="c_stroke" cx="0.5" cy="0.5" r="0.5">'
        '<stop offset="0%" stop-color="#000000"/><stop offset="100%" stop-color="#00ffff"/>'
        "</radialGradient>"
        "</defs>"
        '<path d="M 20 50 A 30 30 0 0 1 80 50 A 30 30 0 0 1 20 50 Z" fill="url(#c_fill)" stroke="url(#c_stroke)" stroke-width="10"/>',
    )

    # Combo 8: Group with Group transform + nested shapes with individual transforms and solid fills
    add_svg(
        "t3_combo_nested_transforms_shapes",
        100,
        100,
        '<g transform="translate(10,10) scale(0.9)">'
        '<rect x="10" y="10" width="30" height="30" fill="#ff4444" transform="rotate(20, 25, 25)"/>'
        '<circle cx="65" cy="65" r="20" fill="#4444ff" transform="scale(1.2) translate(-10, -10)"/>'
        "</g>",
    )

    # Combo 9: Use referencing group with linear gradient fill + group opacity
    add_svg(
        "t3_combo_use_gradient_group_opacity",
        100,
        100,
        "<defs>"
        '<linearGradient id="c_g4" x1="0" y1="0" x2="0" y2="1">'
        '<stop offset="0%" stop-color="#00ffff"/><stop offset="100%" stop-color="#000088"/>'
        "</linearGradient>"
        '<g id="c_g4_def" fill="url(#c_g4)">'
        '<rect x="0" y="0" width="40" height="40"/>'
        '<circle cx="20" cy="60" r="15"/>'
        "</g>"
        "</defs>"
        '<use href="#c_g4_def" x="30" y="10" opacity="0.7"/>',
    )

    # Combo 10: Compound path (nonzero fill rule) + Diagonal gradient fill + miter join stroke
    add_svg(
        "t3_combo_compound_nonzero_gradient_miter",
        100,
        100,
        '<defs><linearGradient id="c_g5" x1="0" y1="0" x2="1" y2="1">'
        '<stop offset="0%" stop-color="#ff00ff"/><stop offset="100%" stop-color="#000000"/>'
        "</linearGradient></defs>"
        '<path d="M 10 10 H 90 V 90 H 10 Z M 30 30 H 70 V 70 H 30 Z" fill="url(#c_g5)" fill-rule="nonzero" stroke="#ff0000" stroke-width="4" stroke-linejoin="miter"/>',
    )

    # ==========================================
    # Tier 4: Real-World Scenarios (8 cases)
    # ==========================================

    # Case 1: Dial / Gauge (speedometer with ticks, pointer, bounding circle)
    add_svg(
        "t4_gauge_speedometer",
        100,
        100,
        '<circle cx="50" cy="50" r="45" fill="#111" stroke="#eee" stroke-width="3"/>'
        "<!-- Ticks -->"
        '<path d="M 15 50 H 20 M 50 15 V 20 M 80 50 H 85" stroke="#fff" stroke-width="2"/>'
        "<!-- Pointer/Needle -->"
        '<path d="M 50 50 L 75 25" stroke="#ff3333" stroke-width="4" stroke-linecap="round"/>'
        '<circle cx="50" cy="50" r="6" fill="#ff3333"/>'
        '<circle cx="50" cy="50" r="2" fill="#fff"/>',
    )

    # Case 2: Battery Icon (battery outline, charging lightning bolt/fill segments)
    add_svg(
        "t4_icon_battery",
        100,
        100,
        "<!-- Battery Body -->"
        '<rect x="15" y="30" width="60" height="40" rx="5" ry="5" fill="none" stroke="#fff" stroke-width="4"/>'
        "<!-- Battery Tip -->"
        '<rect x="75" y="42" width="8" height="16" rx="2" ry="2" fill="#fff"/>'
        "<!-- Charge level (Green) -->"
        '<rect x="21" y="35" width="22" height="30" fill="#33ff33"/>'
        '<rect x="47" y="35" width="22" height="30" fill="#33ff33"/>',
    )

    # Case 3: Gear / Settings Icon (toothed outer wheel, circular center cutout)
    add_svg(
        "t4_icon_gear",
        100,
        100,
        '<g transform="translate(50,50)" fill="#888" stroke="#333" stroke-width="2">'
        "  <!-- Teeth -->"
        '  <rect x="-8" y="-45" width="16" height="90" rx="3"/>'
        '  <rect x="-8" y="-45" width="16" height="90" rx="3" transform="rotate(45)"/>'
        '  <rect x="-8" y="-45" width="16" height="90" rx="3" transform="rotate(90)"/>'
        '  <rect x="-8" y="-45" width="16" height="90" rx="3" transform="rotate(135)"/>'
        "  <!-- Outer Center Body -->"
        '  <circle cx="0" cy="0" r="33"/>'
        "  <!-- Center cutout (needs to be punched out, we use evenodd or solid overlay of background color) -->"
        "  <!-- Since evenodd works on paths, we construct the gear as a single path instead or overlay black for simplicity -->"
        "</g>"
        "<!-- For genuine rendering parity, we construct it as a single compound path using evenodd rule -->"
        '<path d="M 50 15 A 35 35 0 1 1 49.9 15 Z M 50 35 A 15 15 0 1 0 50.1 35 Z" fill="#888" fill-rule="evenodd" stroke="#333" stroke-width="2"/>',
    )

    # Case 4: Engine Telltale (engine shape, lines representing warning/status)
    add_svg(
        "t4_telltale_engine",
        100,
        100,
        '<g fill="#ffaa00" stroke="#ffaa00" stroke-width="1">'
        "  <!-- Engine main box -->"
        '  <rect x="25" y="35" width="40" height="30" rx="2"/>'
        "  <!-- Left fan/pump block -->"
        '  <rect x="15" y="42" width="10" height="16"/>'
        "  <!-- Top air intake -->"
        '  <path d="M 40 35 L 45 25 H 55 L 60 35 Z"/>'
        "  <!-- Right propeller block -->"
        '  <polygon points="65,40 78,35 78,65 65,60"/>'
        "</g>"
        "<!-- Cutout details (black overlay) -->"
        '<circle cx="45" cy="50" r="5" fill="#000"/>',
    )

    # Case 5: Fuel Gauge (arc outline, fuel pump icon, indicator needle)
    add_svg(
        "t4_gauge_fuel",
        100,
        100,
        "<!-- Arc outline -->"
        '<path d="M 20 70 A 35 35 0 0 1 80 70" fill="none" stroke="#444" stroke-width="6" stroke-linecap="round"/>'
        '<path d="M 20 70 A 35 35 0 0 1 50 35" fill="none" stroke="#ff3333" stroke-width="6"/>'
        '<path d="M 50 35 A 35 35 0 0 1 80 70" fill="none" stroke="#33ff33" stroke-width="6"/>'
        "<!-- needle -->"
        '<line x1="50" y1="70" x2="30" y2="45" stroke="#fff" stroke-width="3" stroke-linecap="round"/>'
        '<circle cx="50" cy="70" r="5" fill="#fff"/>',
    )

    # Case 6: Warning Triangle telltale (triangle outline, exclamation mark in the center)
    add_svg(
        "t4_telltale_warning_triangle",
        100,
        100,
        "<!-- Outer Triangle -->"
        '<polygon points="50,15 90,85 10,85" fill="#ffcc00" stroke="#ff8800" stroke-width="4" stroke-linejoin="round"/>'
        "<!-- Exclamation Mark -->"
        '<path d="M 50 35 V 60" stroke="#000" stroke-width="6" stroke-linecap="round"/>'
        '<circle cx="50" cy="75" r="4.5" fill="#000"/>',
    )

    # Case 7: High Beam Telltale (headlight shape with rays)
    add_svg(
        "t4_telltale_high_beam",
        100,
        100,
        '<g fill="#3388ff" stroke="#3388ff" stroke-width="2">'
        "  <!-- Headlight body -->"
        '  <path d="M 50 30 C 65 30 80 40 80 50 C 80 60 65 70 50 70 H 45 V 30 Z"/>'
        "  <!-- Rays -->"
        '  <line x1="15" y1="35" x2="35" y2="35" stroke-width="4"/>'
        '  <line x1="15" y1="45" x2="35" y2="45" stroke-width="4"/>'
        '  <line x1="15" y1="55" x2="35" y2="55" stroke-width="4"/>'
        '  <line x1="15" y1="65" x2="35" y2="65" stroke-width="4"/>'
        "</g>",
    )

    # Case 8: Tire Pressure Warning Telltale (tread pattern, exclamation mark, parentheses brackets)
    add_svg(
        "t4_telltale_tire_pressure",
        100,
        100,
        '<g fill="none" stroke="#ffaa00" stroke-width="4" stroke-linecap="round">'
        "  <!-- Curved sides -->"
        '  <path d="M 25 30 A 30 35 0 0 0 25 70"/>'
        '  <path d="M 75 30 A 30 35 0 0 1 75 70"/>'
        "  <!-- Bottom treads -->"
        '  <path d="M 28 73 H 72"/>'
        '  <path d="M 33 73 V 79 M 41 73 V 79 M 49 73 V 79 M 57 73 V 79 M 65 73 V 79 M 72 73 V 79" stroke-width="3"/>'
        "  <!-- Exclamation Mark -->"
        '  <path d="M 50 38 V 56" stroke-width="5"/>'
        '  <circle cx="50" cy="65" r="3" fill="#ffaa00" stroke="none"/>'
        "</g>",
    )

    # ==========================================
    # Write all the generated SVGs
    # ==========================================
    for name, content in svg_files.items():
        filepath = os.path.join(output_dir, f"{name}.svg")
        with open(filepath, "w") as f:
            f.write(content)

    print(f"Successfully generated {len(svg_files)} SVG test files.")


if __name__ == "__main__":
    main()
