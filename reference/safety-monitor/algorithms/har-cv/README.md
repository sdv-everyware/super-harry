# HAR CV Robustness Testing

This directory contains the tools and tests for evaluating Computer Vision (CV)
algorithm robustness against diverse background conditions (e.g., 3D cockpits)
and simulated lighting effects (e.g., icon fading).

## 🛠 Tools

-   **`har_cv_test_harness`**: A standalone binary that automates the "Composite
    -> Capture -> Detect" pipeline. It loads a background image, overlays
    telltales with specified opacity, and runs detection.
-   **`verify_robustness.py`**: A helper script to facilitate running the
    harness and managing test data.

## ✨ Improvements & Bug Fixes

-   **ROI Efficiency**: Template matching now correctly uses cropped ROI data
    instead of the full screen buffer, significantly improving performance.
-   **Pixel Format Accuracy**: Corrected `DrmFourcc::Argb8888` byte order
    handling to match hardware observations (RGBA), ensuring consistent
    detection across all CV algorithms.
-   **Restored Documentation**: Detailed internal documentation for the DRM/GBM
    capture process has been restored to `libhar_screencap`.
-   **Safe Defaults**: Reverted excessively high calibration tolerances to safe
    defaults to prevent false positives.

## 🧪 Running Tests

### 1. Host-based Unit Tests (Fastest)

The robustness suite is integrated into the standard unit tests and can run
directly on your Linux host.

```bash
# Run all CV tests including robustness cases
atest --host har_cv_test
```

### 2. Manual Harness Execution (Host)

You can run the harness manually against a JSON scene definition:

```bash
# Build the harness
m har_cv_test_harness

# Run with test data
./out/host/linux-x86/bin/har_cv_test_harness \
  reference/safety-monitor/algorithms/har-cv/test_data \
  reference/safety-monitor/algorithms/har-cv/test_data/test_suite.json
```

### 3. Running on Device (Target)

To verify behavior on the actual Android/Cuttlefish target:

```bash
# Build for target
m har_cv_test_harness

# Push data and run
adb push reference/safety-monitor/algorithms/har-cv/test_data /data/local/tmp/har-cv-test
adb push out/target/product/sdv_har_cf/system/bin/har_cv_test_harness /data/local/tmp/
adb shell LD_LIBRARY_PATH=/data/local/tmp /data/local/tmp/har_cv_test_harness \
  /data/local/tmp/har-cv-test \
  /data/local/tmp/har-cv-test/test_suite.json
```

## 📂 Test Data Structure

-   `test_data/bg_3d_cockpit.png`: A representative 3D environment background.
-   `test_data/*.png`: Telltale templates used for compositing.
-   `test_data/test_suite.json`: Defines "Scenes" with telltale placements,
    opacities, and expected CV tasks.

## 📈 Adding New Scenes

To add a new robustness case, update `test_suite.json` or add a new `#[test]`
function to `tests/robustness.rs` following the existing patterns.
