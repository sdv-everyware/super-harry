# Android Platform Implementation for HAR

This crate provides the Android-specific implementation of the High Availability
Renderer (HAR) platform abstractions defined in the `har-platform-api` crate. It
enables HAR applications, like `harry-app`, to run on Android-based systems,
including emulators and SDVMedia targets.

## Overview

`har-platform-android` bridges the generic HAR framework with the Android
operating system by implementing the traits and functionalities required by
`har-platform-api` using Android-specific mechanisms.

This includes:

- **Looper/Graphics**: Interfacing with Android's `SurfaceFlinger` and EGL for
  windowing and GLES context management. It supports both standard Android
  surfaces and a shared library-based looper for overlay scenarios.
- **Audio**: Implementing audio playback using Android's audio system.
- **Camera**: Accessing camera hardware on Android. The
  `cfg(target_os = "android")` suggests JNI or NDK camera APIs are used.
- **Vehicle Data**: Providing access to vehicle properties, likely through
  Android Automotive's VHAL (Vehicle Hardware Abstraction Layer) or emulated
  data for development.
- **User Input**: (Currently less defined in the provided `lib.rs`) Would
  involve handling Android input events.
- **Tracing**: Integrating with Android's tracing infrastructure (e.g.,
  `ATrace`) when the `tracing-android` feature is enabled.
- **Test Support**: Providing platform-specific test utilities if the
  `platform-test-support` feature is enabled.

## Key Modules

- **`looper`**: (Conditional on `target_os = "android"`) Implements the
  `har-platform-api::looper::PlatformLooper` for Android. This involves managing
  Android `Surface`s, EGL contexts, and the main event loop for rendering.
  - Supports a shared library looper (`android-shared-looper` feature) for
    scenarios where Harry renders as an overlay within another Android
    application.
  - Supports SDV-specific system integration (`sdv-sys` feature) which might
    involve direct DRM/KMS interaction on SDV platforms if `har-gl-context` is
    used.
- **`audio`**: Implements the `har-platform-api::audio::v2::AudioApiFactory` and
  related traits for Android audio playback.
- **`camera`**: (Conditional on `target_os = "android"`) Implements
  `har-platform-api::camera::CameraHal` for accessing Android camera devices.
- **`vehicle_data`**: Implements
  `har-platform-api::vehicle_data::VehicleDataHal` for Android, providing
  vehicle property data.
- **`tracing`**: (Conditional on `target_os = "android"`) Provides integration
  with Android system tracing when the `tracing-android` feature is active.
- **`test_support`**: (Conditional on `platform-test-support` feature)
  Implements platform-specific testing utilities for Android.

## Features

- `sdv-sys`: Enables specific EGL/graphics context handling for SDV (Software
  Defined Vehicle) media systems, potentially using `har-gl-context` for more
  direct hardware access.
- `android-shared-looper`: Enables a looper implementation designed to run Harry
  as a shared library, rendering into a surface provided by a host Android
  application.
- `tracing-android`: Integrates with Android's native tracing capabilities.
- `platform-test-support`: Enables test-specific functionalities.

## Building and running `harry-app` on Android

Building for the Android target can be difficult because it currently relies on
several pre-built libraries and a pre-built emulator.

## Build for Android

In order to facilitate integrated native/android development without hardware a
native Android emulator build of Harry is available.

This native binary runs in an Android emulator, allowing developers to see both
Android and Harry rendered elements composited together.

The instructions below require some knowledge of Android development.

### Build environment setup

- We currently install the Android SDK 34 Release (API 34 in an SDK install
  manager like Android Studio.)
- We currently install the Android NDK (side by side) version 25.2.9519653.

In your build environment the following variables should be exported (adjust the
exact paths to match your system install):

- `export ANDROID_HOME=${HOME}/Android/Sdk/`
- `export ANDROID_SDK_ROOT=${HOME}/Android/Sdk/`
- `export ANDROID_NDK_HOME=${HOME}/Android/Sdk/ndk/25.2.9519653/`

### Rust Setup

Building for Android requires that Rust has the proper Android targets
installed.

This can be done by running the `install-rust-toolchains.sh` script at the
repository root. Or refer to the script to see how to do it manually.

To check whether the correct toolchains are installed run:

```
>> rustup target list | grep android
aarch64-linux-android (installed)
arm-linux-androideabi
armv7-linux-androideabi (installed)
i686-linux-android (installed)
thumbv7neon-linux-androideabi
x86_64-linux-android (installed)
```

The `x86_64-linux-android` target is required for Emulator builds.

The `aarch64-linux-android` target is required for SDVMedia builds.

### Building and updating libharrysys.so (if necessary)

If the `libharrysys.so` file needs to be updated (typically it wil not) this can
be done as follows:

Assuming a writable system.

```
lunch gcar_harry_x86_64-userdebug
m libharrysys
adb push ./out/target/product/emulator_car64_x86_64/symbols/system/lib64/libharrysys.so /system/lib64/
```

or just build the emulator image and run it: `m -j && emulator -writable-system`

### Build

Our android build is currently a complex two-step cross-compilation process, so
we capture the build in a script. Script parameters can control what Android
targets to build for:

```
# build for all default targets, android emulator and sdv media with arm architectures
./scripts/build-harry-android.sh

# build for just SDVMedia
./scripts/build-harry-android.sh -t sdv -a arm64

# build for just cuttlefish
./scripts/build-harry-android.sh -t sdv -a x86_64

# build for just the android emulator.
./scripts/build-harry-android.sh -t android -a x86_64

```

## Uploading a Compiled `harry-app` to the emulator.

The binary cannot be launched on the host machine as it was built for Android.

## Emulator setup

Please contact our team for our latest emulator release.

Name of the emulator target: \`gcar_harry_x86_64-userdebug\`\`.

Launch the emulator: `./emulator -writable-system -no-snapshot`

### Remount Emulator System partitions as writable

Verity is disabled in gcar_harry_x86_64, which allows the user to remount the
system partition as wrtiable. This is a multistep process for the first time.
Before running the remount command please allow the system to boot properly.
Other commands can be executed once the boot animation is visible.

```
adb root
adb remount
adb reboot
adb root
adb remount
```

### Bin

To upload a new build without rebuilding the emulator image:
`adb push ./target/x86_64-linux-android/debug/harry-app /bin/harrysys`

### Resources

`adb push assets /etc/harry/`

## Building an Deploying an Android Package to an Emulator

To assist QA and obviate the need for them to build for android, it's possible
to create a pre-built android package containing all necessary emulator
artifacts.

This can be done via:

```
./scripts/emulator-build-package.sh
```

This creates a standard .zip file package like:

```
build/android/display-safety-android-2023.09.18-04.49.PM-4ebd2f6.zip
```

In order to upload the package contents to a running emulator, specify this .zip
file as an argument to `scripts/emulator-push-harry.`

```
./scripts/emulator-push-harry build/android/display-safety-android-2023.09.18-04.49.PM-4ebd2f6.zip
```

## Run harry

`adb shell /bin/harry`

## Support scripts for emulator (see scripts folder)

The scripts below require

- a rooted (userdebug) emulator variant
- that the emulator was started with `-writable-system`
- contains libharrysys (part of the prebuilt shared emulator: gcar_harry\_\*)

### ./scripts/emulator-remount-writable

Running this script executes all the steps to remount the system partitions as
writable. The emulator still needs to be started with `-writable-system`.

### ./scripts/emulator-push-harry

Runs emulator-remount-writable then uploads all known resources and binaries to
the emulator.

### scripts/emulator-run-harry

Executes the /bin/harry app on the device.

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
