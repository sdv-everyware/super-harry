# HARRY APEX Package (`com.google.sdv.display_safety.har`)

This directory contains the APEX build definitions, manifests, and init configurations for packaging the High Availability Renderer (HARRY) as an Android APEX module.

---

## Deployment Modes

HARRY supports two APEX deployment modes configured at build time:

| Property | `apex_bootstrap` (Default) | `apex_updatable` |
| :--- | :--- | :--- |
| **Primary Use Case** | Ultra-early boot / instrument cluster cold-start | Development, live asset iteration & testing |
| **`apexd` Activation Stage** | `post-early-init` (bootstrap namespace) | Standard late-boot (`apex.all.ready=true`) |
| **APEX Manifest** | `apex_bootstrap_manifest.json` (`"bootstrap": true`) | `apex_updatable_manifest.json` |
| **`updatable` Property** | `false` | `true` |
| **Assets Location** | Read-only in APEX payload (`/apex/.../assets/`) | Extracted/synced to `/data/.../assets/` |
| **Active Init Service** | `harry` (class `core`) | `harry_rw_data` (class `main`, `updatable`) |
| **Init Trigger** | `on post-early-init && property:ro.boot.sdv.har.start_harry=true && property:ro.boot.sdv.har.enable_harry_rw_data=` | `on property:apex.all.ready=true && property:ro.boot.sdv.har.start_harry=true && property:ro.boot.sdv.har.enable_harry_rw_data=true` |

---

## Build Configuration

The deployment mode is selected using the Soong config variable `HAR_DEPLOYMENT_TYPE` under the `HARRY_APP` namespace:

### 1. Default Mode (`apex_bootstrap`)
```bash
# Standard build defaults to bootstrap mode
m droid
```

### 2. Updatable Mode (`apex_updatable`)
```bash
SOONG_CONFIG_HARRY_APP_HAR_DEPLOYMENT_TYPE=apex_updatable m droid
```

---

## Runtime Boot Flags

Startup behavior is controlled by the following boot properties (configurable via bootconfig):

* **`ro.boot.sdv.har.start_harry=true`** *(Default: `true` in `sample_harry.mk`)*
  * Master switch required to launch HARRY at boot (gates both `service harry` and `service harry_rw_data`).
* **`ro.boot.sdv.har.enable_harry_rw_data=true`**
  * Enables updatable assets mode (`service harry_rw_data`). Runs `init_data_folder.sh` to extract assets to `/data/com.google.sdv.display_safety.har/assets/` upon `apex.all.ready=true`.
  * When **blank/unset**, bootstrap mode (`service harry`) runs instead out of `post-early-init`.
* **`ro.boot.sdv.har.start_fake_camera=true`** *(Optional)*
  * Starts background `ffmpeg` service to stream fake camera test video to `/dev/video10`.
* **`ro.boot.sdv.harplatform.test_harness=true`** *(Optional)*
  * Enables test harness mode and sets `ro.boot.display_safety.skip_demo_seq true`.

---

## Testing on Cuttlefish

### 1. Test Bootstrap Mode (`apex_bootstrap`)
```bash
# Build
lunch aosp_cf_x86_64_sdv_media-trunk_staging-userdebug
m droid

# Launch CVD
cvd create --config=sdv_media_instance1_2disp

# Verify
adb shell getprop init.svc.harry          # -> running
adb shell getprop init.svc.harry_rw_data  # -> (empty)
```

### 2. Test Updatable Mode (`apex_updatable`)
```bash
# Build
SOONG_CONFIG_HARRY_APP_HAR_DEPLOYMENT_TYPE=apex_updatable m droid

# Launch CVD with boot property
cvd create --config=sdv_media_instance1_2disp --extra_bootconfig_args="androidboot.sdv.har.enable_harry_rw_data=true"

# Verify
adb shell getprop ro.boot.sdv.har.enable_harry_rw_data # -> true
adb shell getprop init.svc.harry_rw_data               # -> running
adb shell getprop init.svc.harry                       # -> (empty)
```

---

## Directory Structure

* **`Android.bp`**: Module definitions (`har_apex`, `har_apex_defaults`, APEX prebuilts).
* **`apex_bootstrap_manifest.json`**: APEX manifest for bootstrap mode containing `"bootstrap": true`.
* **`apex_updatable_manifest.json`**: APEX manifest for standard updatable mode.
* **`init.display_safety.har.rc`**: Init services (`harry`, `harry_rw_data`) and property triggers.
* **`init_data_folder.sh`**: Shell script executed on `apex.all.ready=true` to extract and sync APEX assets to `/data/com.google.sdv.display_safety.har/`.
* **`file_contexts`**: SELinux file labeling contexts for the APEX package contents.
* **`keys/`**: Signing keys and certificates for `com.google.sdv.display_safety.har`.
