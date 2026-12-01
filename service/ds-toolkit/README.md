# ds-toolkit

A command-line tool for launching and flashing multiple components for Display Safety.

## Commands

### `launch`

Launch CVDs (Cuttlefish Virtual Devices). This command generates a configuration file and then uses it to launch the CVDs.
**Note**: If launched with only one of `-mb` or `-ib`, `ds_toolkit` dynamically prunes the unrequested VM instance and any overlays from the multi-cvd configuration, enabling single-VM Cuttlefish environments.

### `flash`

Flash hardware devices. This command can either use local build directories or fetch AB builds. When using AB builds, it fetches the necessary artifacts (image zip, kernel, flasher bundle), unzips them, and executes the flash script.
**Note**: Only one component (SDV_MEDIA or SDV_IVI) can be flashed at a time. Defaults to SDV_MEDIA.

### `fetch`

Fetch artifacts for AB builds without flashing. This command creates subdirectories for each component and downloads the artifacts there.
**Note**: To fetch DriverUI artifacts, use the `-db` flag. This flag is mutually exclusive with other fetch flags (`-ib`, `-mb`, `-it`, `-mt`).

### `gen_config`

Generate the configuration file without launching or flashing.

## Arguments

*   `--ip`: Device IP address for flashing. Required for the `flash` command. Defaults to the `DEVICE_IP` environment variable if set.
*   `-o`, `--output-file`: Path to the output configuration file.
*   `-mb`, `--sdv_media_build`, `--sdv-media-build`: Build ID or path to the SDV Media build directory.
*   `-mt`, `--sdv_media_target`, `--sdv-media-target`: Target name for the SDV Media build.
*   `-ib`, `--sdv_ivi_build`, `--sdv-ivi-build`: Build ID or path to the SDV IVI build directory.
*   `-it`, `--sdv_ivi_target`, `--sdv-ivi-target`: Target name for the SDV IVI build.
*   `-ht`, `--host_tools`, `--host-tools`: (For `launch` and `gen_config` commands) Path to the host tools directory (e.g., `/path/to/out/host/linux-x86`). Allowed only when at least one build is a local or default build (not an AB build). When provided, it populates the `host_package` field in the generated multi-cvd configuration.
*   `-db`, `--driverui_build`, `--driverui-build`: (For `fetch` command) Build ID for the DriverUI build. If no value is provided, fetches the latest build from the `main-car-apps-dev` branch.
*   `-dt`, `--driverui_target`, `--driverui-target`: (For `fetch` command) Target name for the DriverUI build. Defaults to `car_apps_gradle-all`.
*   `--signed`: (For `fetch` command) Fetch the signed version of DriverUI (`driver-ui-platform-release.apk`). Defaults to false. If `$ANDROID_BUILD_TOP` is defined, the file is renamed to `DriverUI.apk` upon download.
*   `-d`, `--dir`: (For `fetch` command) Directory to download artifacts to. Defaults to current directory (or specific path for DriverUI if not provided).
*   `--dry-run`: (For `flash` command) Print the flash command without executing it.
*   `--host-trace`, `--host_trace`: (For `flash` command) Enable host tracing on QNX when flashing. Defaults to false to accelerate local flashing cycles.
*   `--mode`: (For `gen_config` command) Mode for which to generate the configuration (`launch` or `flash`). Defaults to `launch`.
*   `--enable-mode-test-harness`, `--enable_mode_test_harness`: Add extra bootconfig argument for setting `androidboot.sdv.harplatform.test_harness=1` in the Cuttlefish JSON template for `launch`, and use the test harness flash configuration when flashing.
*   `--enable-mode-dev`, `--enable_mode_dev`: Add extra bootconfig argument for setting `androidboot.sdv.har.enable_harry_rw_data=true` in the Cuttlefish JSON template for `launch`, and use the dev flash configuration when flashing.

## Default AB Targets

When fetching or flashing using build IDs, the following default targets are used if not specified:

### `LAUNCH` (CVD)
*   **SDV_MEDIA**: `sdv_media_har_cf-trunk_staging-userdebug`
*   **SDV_IVI**: `cluster_cf_x86_64_auto_ds-trunk_staging-userdebug`

### `FLASH` (Hardware)
*   **SDV_MEDIA**: `sdv_media_har_qc8255-trunk_staging-userdebug`
*   **SDV_IVI**: `cluster_sdv_ivi_qc8255_ds-trunk_staging-userdebug`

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
