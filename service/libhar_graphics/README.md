# libhar_graphics

This module provides the native graphics rendering library for Har.

WARNING: This is an early version of a renderer and is **DEPRECATED**.
It interacts with the Android SurfaceFlinger, which is not available on SDV-based systems.
Therefore, it is **not in use** on `sdv_media_*` devices and its use is not recommended.

## Description
`libhar_graphics` is a C++ shared library responsible for graphics rendering operations, used by the Harry application. It wraps OpenGL ES and EGL functionality.

License
-------

Copyright 2025 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

     http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
