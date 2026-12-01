# Running the Safety Design Compiler

This guide describes how to build and execute the **Safety Design Compiler** in
both Linux (host development environment) and Android (target device /
Cuttlefish emulator).

The legacy `run-design-compiler.sh` wrapper script is no longer used; instead,
you should run the compiled binaries directly as described below.

--------------------------------------------------------------------------------

## 🛠️ 1. Command-Line Interface (CLI) Reference

The design compiler accepts the following command-line options:

Option                   | Short | Type     | Description
:----------------------- | :---- | :------- | :----------
`--config-file-path`     | `-c`  | `string` | The path to the safety configuration JSON file (optional).
`--artifacts-output-dir` | `-o`  | `string` | Path for saving the compiled coordinate manifests and image artifacts.
`--documents-path`       |       | `string` | Override path to Figma documents (`.dcf` files).
`--fonts-path`           |       | `string` | Override path to fonts used for text rendering.
`--help`                 | `-h`  |          | Show help and usage information.

--------------------------------------------------------------------------------

## 💻 2. Linux Host Execution (Cargo)

Running the compiler on a Linux host allows for rapid local iteration and
testing without requiring a target device.

### Step 1: Build the Host Binary

Build the host compiler binary (`safety-design-compiler`) from the
`har-design-compiler` workspace package, enabling the `headless` feature:

```bash
cargo build -p har-design-compiler --bin safety-design-compiler --features headless --no-default-features
```

### Step 2: Execute the Compiler

Run the compiler, providing the paths to your local safety configuration, Figma
documents, fonts, and output directory:

```bash
cargo run -p har-design-compiler --bin safety-design-compiler --features headless --no-default-features -- \
  --config-file-path service/harry-prebuilt/data/assets/sdv/config/cluster_display/safety-config.json \
  --documents-path service/harry-prebuilt/data/assets/common/figma/ \
  --fonts-path service/harry-prebuilt/data/assets/common/localization/fonts/ \
  --artifacts-output-dir /tmp/compiler_test_output/
```

--------------------------------------------------------------------------------

## 📱 3. Android Target Execution (Soong / ADB)

For testing layout compilation in the target environment, the compiler can be
run directly on an Android device or Cuttlefish emulator.

### Step 1: Build the Target Binary & APEX

Build the design compiler binary and the `com.google.sdv.display_safety.har`
APEX package:

```bash
m har_design_compiler com.google.sdv.display_safety.har
```

### Step 2: Sync to Device

Flash or incrementally synchronize the built artifacts to your running
Cuttlefish emulator or target device:

```bash
adevice update
```

### Step 3: Prepare the Writable Figma Documents Directory

Because the APEX mount point on the device is read-only, copy the Figma
documents to a writable location in the data directory:

```bash
adb shell mkdir -p /data/com.google.sdv.display_safety.har/assets/common/figma/
adb shell cp -r /apex/com.google.sdv.display_safety.har/etc/harry/assets/common/figma/* /data/com.google.sdv.display_safety.har/assets/common/figma/
```

### Step 4: Execute Directly via ADB

Run the `har_design_compiler` binary on the target using `adb shell`.

> [!IMPORTANT] You must set `LD_LIBRARY_PATH` to include the APEX library
> directories so the binary can locate its dependencies (such as `libimpeller`),
> as well as system/vendor directories for graphics driver support:

```bash
adb shell "LD_LIBRARY_PATH=/apex/com.google.sdv.display_safety.har/lib64:/system/lib64:/vendor/lib64:/apex/com.android.runtime/lib64:/apex/com.android.art/lib64 \
  /apex/com.google.sdv.display_safety.har/bin/har_design_compiler \
  --config-file-path /apex/com.google.sdv.display_safety.har/etc/harry/assets/sdv/config/safety-config.json \
  --artifacts-output-dir /data/com.google.sdv.display_safety.har/assets/common/artifacts/ \
  --documents-path /data/com.google.sdv.display_safety.har/assets/common/figma/ \
  --fonts-path /apex/com.google.sdv.display_safety.har/etc/harry/assets/common/localization/fonts/"
```
