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

pub(crate) fn to_camel_case(s: &str) -> String {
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

pub(crate) fn map_glsl_to_rust_type(glsl_ty: &str) -> &str {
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
