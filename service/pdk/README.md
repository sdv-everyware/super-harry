### Instructions to initialize Display Safety PDK

#### Prerequisites
[Set up your build environment](https://source.android.com/docs/setup/build/building#initialize). This is required to be able to use `repo` and the `${T}` variable referenced below.

1. Create a `local_manifests` directory under `<repo_root>/.repo/` if it doesn't exist - `mkdir -p
   ${T}/.repo/local_manifests`
2. Copy `display-safety.xml` to `<repo root>/.repo/local_manifests` - `cp
   ${T}/packages/services/display_safety/service/pdk/display-safety.xml ${T}/.repo/local_manifests`
3. Sync your repository by running `repo sync`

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
