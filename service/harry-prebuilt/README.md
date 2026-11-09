# Harry Prebuilt

This directory contains prebuilt binaries and assets for the Harry application.

## Description
It defines `cc_prebuilt_binary` modules for `harry` (the main application) and `harry_har_graphics`. It also handles the installation of various assets (fonts, audio, configs, documents) via `prebuilt_etc`.

### Modules
- `harry_app_prebuilt`: The main Harry binary.
- `harry_har_graphics`: A prebuilt binary using `libhar_graphics`.
- Asset modules: Various `prebuilt_etc` modules for installing configuration and resource files.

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
