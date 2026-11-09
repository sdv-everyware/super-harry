# HAR Platform Test Suite

## Overview

This crate contains a suite of integration tests designed to verify that a
specific platform's implementation of the `har-platform-api` abstractions
correctly supports a High Availability Renderer (HAR) application. These tests
are intended to be run directly on target hardware or emulators for Linux
and Android.

The primary goal is to ensure that each platform's implementation of crucial
subsystems—such as the main event looper, graphics context, vehicle data access,
user input, camera, and audio—behaves as expected by the HAR framework.

The HAR (High Availability Renderer) Test Suite is a collection of integration
level tests mean to be run on target platforms.

To support a High Availability Renderer, platforms must provide implementations
of abstractions as defined in the
[`har-platform-api` crate](../har-platform-api/README.md). For example, to
support Vehicle Data access (whether CAN bus, VHAL or other) platforms must
provide an implementation as defined by the `PlatformVehicleData` trait.

The tests in this crate exercise platform implementations and the outcome of
these tests (whether test failures or generated artifacts) determine if the
platform implementation can run a High Availability Renderer.

## Key Modules (within the test suite itself)

- **`har_platform_impl`**: Likely contains helper functions or fixtures to
  obtain an instance of the current platform's `har-platform-api` implementation
  for testing.
- **`helpers`**: Provides common utility functions used across various test
  files, such as setting up test environments, specific assertions, or logging
  test progress.

# Tests Structure

This crate largely leverages Rust Cargo based integration test infrastructure,
so the structure is fairly simple.

Tests are defined by the contents of the `tests` directory. Each file contains N
tests and each test is tagged by the `#[test]` tag.

For example:

- `tests/vehicle_data_tests.rs`: Vehicle data subsystem tests.
- `tests/looper_tests.rs`: Application main loop, window and GL context tests.
- `tests/user_input_tests.rs`: User input subsystem tests.
- `tests/test_support_tests.rs`: Test only dedicated support to take
  screenshots, run vehicle data scenarios, emulate user input etc.
- `tests/camera_integration_tests.rs`: Camera subsystem integration tests.

Each separate `.rs` file in `tests` results in a separate test binary that needs
to be uploaded and run on the target platform during a test run.

Each separate `.rs` file can contain N tests. Tests are run as determined by the
Rust Cargo test infrastructure, so test code is not generally run the main
thread to help handle test `panic`s and errors.

## Adding Tests

To introduce new tests, introduce new dedicated modules into the `tests`
directory. Some additional support may be necessary for individual platforms to
upload/run these tests but simply adding valid test code to `tests` should
result in a new test binary.

# Building and Running Tests

## Linux

Since Linux (or the generic GLinux distro we use for development) is not an
actual target automotive platform, we do not run include these tests in our
default linux test infrastructure. Still it is possible to build and run on
Linux. But do note platform implementations are largely emulated and only
headless mode (no visible window) is currently supported.

To build and run on linux run:

```
./crates/har-platform-tests/scripts/run-tests-linux.sh
```

## Android (SDV Media, AAOS IVI, etc.)

Below command would build test binaries for Android devices:

```
 ./crates/utils/har-platform-tests/scripts/build-tests-android.sh -a [arm64|x86_64]
```

If the command is done successfully, it will generate test binaires under
`${DS_HOME}target/${BUILD_TARGET}/[release|debug]/deps/` where `${DS_HOME}` is
the top of the HAR implementation repo; for example, below shows the result of
above build command with `-a arm64` option:

```
  Executable unittests src/lib.rs (target/aarch64-linux-android/debug/deps/har_platform_tests-2c3d2a24237990ee)
  Executable tests/camera_integration_test.rs (target/aarch64-linux-android/debug/deps/camera_integration_test-2052e10aba9c808e)
  Executable tests/looper_tests.rs (target/aarch64-linux-android/debug/deps/looper_tests-afeb5ac11893ebb0)
  Executable tests/test_support_tests.rs (target/aarch64-linux-android/debug/deps/test_support_tests-f947d302b40412de)
  Executable tests/user_input_tests.rs (target/aarch64-linux-android/debug/deps/user_input_tests-74251d98d079555d)
  Executable tests/vehicle_data_tests_1.rs (target/aarch64-linux-android/debug/deps/vehicle_data_tests_1-50b4bc99773d5c78)
```

Because `cargo` does not support remote test executions, this crate contains a
script that automatically uploads built test binaries to the DUT and then
execute; for example, below command will build test binaries for Android device
with `$ANDROID_SERIAL`, upload them to `$TEST_DIR`, and then execute them.

```
./crates/utils/har-platform-tests/scripts/run-tests-android.sh  -s $ANDROID_SERIAL -t $TEST_DIR -a $TARGET_ARCH
```

Alternatively, this can also be done manually. For example,

```
# Create a directory to contain HAR integration test binaries.
> adb shell mkdir -p /data/local/tests/har
# Upload test binaries to a created directory. Here we upload only looper_test binary.
> adb push target/aarch64-linux-android/debug/deps/looper_tests-afeb5ac11893ebb0 /data/local/tests/har
# Execute an uploaded test.
> adb shell /data/local/tests/har/looper_tests-afeb5ac11893ebb0
```

### Camera integration test

Please note that a camera integration test may fail when a HAR application is
using the same camera device while the camera framework (v4l2, for example) does
not allow multiple process to access the same device concurrently. If this is
the case, please terminate an application before executing a camera integration
test.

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
