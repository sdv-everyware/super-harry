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

#version 300 es

precision highp float;

// This represents a stencil buffer bound as a texture
// lowp for Mesa compatibility
uniform lowp usampler2D stencil_tex;

in vec2 v_UV1;

out vec4 color;

uniform sampler2D u_BaseColorSampler;

void main() {
    // Just overwrite the alpha channel of the target with the texture mask value.
    uint stencil_as_alpha = texture(stencil_tex, v_UV1).r;
    color = vec4(1.0, 1.0, 1.0, float(stencil_as_alpha)/255.0);
}

