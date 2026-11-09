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
macro_rules! define_resources {
    ($($group:ident { $($name:ident = $value:expr),* }),*) => {
        pub struct Resources {
           $(pub $group: $group),*
        }
        $(pub struct $group {
            $(pub $name: u32),*
        } )*
        impl Resources {
            pub const fn new() -> Self {
                Self {
                    $($group: $group {
                        $($name: $value),*
                    }),*
                }
            }
        }
        pub const R: Resources = Resources::new();
    };
}
define_resources! {
    string {
        notosans = 0,
        opensans = 1,
        xephyr = 7
    },
    binary {
        harry = 2,
        some_app = 3,
        thing = 4
    },
    image {
        background = 5,
        icon = 6

    }
}
