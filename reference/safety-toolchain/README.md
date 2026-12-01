# Safety Design Toolchain

Consolidated suite of safety-critical design compilation, calibration, training,
and reporting tools for **Display Safety (HAR)**.

--------------------------------------------------------------------------------

## 📂 Directory Overview

*   **[`compiler/`](compiler/)**: The **Safety Design Compiler**. It compiles
    Figma design documents (`.dcf` files) into structured coordinates
    (`data.json`) and cropped pixel buffers.
*   **[`calibration/`](calibration/)**: Computer Vision (CV) calibration and
    deep learning model training tools. Includes Sobel-based feature detectors,
    RANSAC templating, and TFLite training scripts.
*   **[`reports/`](reports/)**: The **Human-Readable Report Generator (HRRG)**
    and Approval tool. Compiles visual layout compliance reports and secures
    them via a SHA-256 approval ledger.

--------------------------------------------------------------------------------

## 🚀 1. Safety Design Compiler

Compiles high-fidelity Figma layout sheets into structured pixel matrices used
by the safety monitor.

### Execution Options

#### Option A: Standalone Host Execution (Cargo)

Runs headlessly on your Linux development environment. For complete instructions
and a detailed CLI options guide, see
[Running the Design Compiler](compiler/RUNNING.md).

```bash
# Build the host compiler binary
cargo build -p har-design-compiler --bin safety-design-compiler --features headless --no-default-features

# Execute design compilation
cargo run -p har-design-compiler --bin safety-design-compiler --features headless --no-default-features -- \
  --config-file-path <path-to-safety-config.json> \
  --artifacts-output-dir <path-to-output-artifacts-dir> \
  --documents-path <path-to-figma-docs-dir> \
  --fonts-path <path-to-fonts-dir>
```

#### Option B: Target Device Execution (Soong / ADB)

For executing the design compiler on a target device or Cuttlefish emulator, the
legacy wrapper shell script is no longer used. Instead, the binary is executed
directly via `adb shell`.

For complete instructions and examples, see
[Running the Design Compiler](compiler/RUNNING.md).

--------------------------------------------------------------------------------

## 🔍 2. CV Calibration & TFLite Training

Calibrates traditional computer vision parameters (ColorCheck thresholds, RANSAC
feature coordinates) and trains TFLite models for advanced telltale tracking.

### Telltale Model Batch Training

Trains custom convolutional networks on extracted telltale icon states:

```bash
./reference/safety-toolchain/calibration/batch_train_telltales.sh \
  --artifacts-dir <path-to-compiler-output-dir>
```

### Differential CV Calibration

Calibrates Sobel edge parameters, template coordinates, and average RGBA
tolerances by comparing ON and OFF frames:

```bash
python3 reference/safety-toolchain/calibration/calibrate_cv.py \
  --data <path-to-data.json> \
  --on <path-to-screenshot-all-on.png> \
  --off <path-to-screenshot-all-off.png> \
  --add-missing \
  --output <path-to-calibrated-data.json>
```

--------------------------------------------------------------------------------

## 📊 3. Visual Compliance Reports & Approval

Compiles all extracted coordinate assets and design layouts into a visual
checklist for validation by automotive safety engineers.

### Run Report Generator (HRRG)

```bash
# Host compilation
m human_readable_report_generator

# Run report generation
./out/host/linux-x86/bin/human_readable_report_generator \
  -d <path-to-compiler-output-dir> \
  -o <path-to-report-destination-dir>
```

### Approve Safety Assets (HRR Approval)

Once visually verified, the safety engineer signs the ledger to lock down
coordinate hashes:

```bash
# Build approval binary
cargo build --release --bin approve-hrr

# Sign the report
cargo run --release --bin approve-hrr -- \
  --file-path <path-to-compliance-report.html> \
  --approver-name "Your Name" \
  --approver-email "email@google.com" \
  --output-path <path-to-telltale-assets-dir>
```

Generates `approval_file.json` containing a secure cryptographic hash of the
approved assets to prevent layout tampering.

--------------------------------------------------------------------------------

## 🔄 4. Target Device Automation (run-and-pull.sh)

A helper script is provided at
`packages/services/display_safety/scripts/run-and-pull.sh` to automate the
stop-compile-calibrate-deploy flow on a target device or Cuttlefish emulator.

This script:

1.  Stops the rendering service (`harry`).
2.  Cleans old target artifacts.
3.  Runs the design compiler on the device.
4.  Saves compiler logs.
5.  Pulls compiler artifacts to the host.
6.  If the `sm_dynamic_roi_enabled` flag is enabled on the device, it runs host
    calibration (`calibrate_cv.py`) using the pulled screenshots and pushes the
    calibrated `data.json` back to the device.

### How to Run

1.  Ensure the Python environment on your host has the required dependencies
    installed. You can use `uv` (recommended) to manage the environment:

    ```bash
    uv venv
    source .venv/bin/activate
    uv pip install -r requirements.txt
    ```

    Alternatively, using standard virtualenv:

    ```bash
    python3 -m venv .venv
    source .venv/bin/activate
    pip install -r requirements.txt
    ```

2.  Configure the flag on the device if you want to use CV-based monitoring
    (requires device reboot):

    ```bash
    adb root
    adb shell aflags enable com.android.car.displaysafety.sm_dynamic_roi_enabled
    adb reboot
    ```

3.  Run the automation script from the `packages/services/display_safety`
    directory:

    ```bash
    adb root
    ./scripts/run-and-pull.sh -s <device_serial>
    ```

4.  Restart the services on the device:

    ```bash
    adb shell start harry
    adb shell start har_safety_monitor
    ```
