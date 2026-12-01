# Display Safety Audio Vendor PAL Compliance & Performance Test Suite

This directory contains the Vendor Test Suite (VTS) module `VtsHalDisplaySafetyAudioTargetTest` for validating vendor implementations of the Display Safety Audio Platform Abstraction Layer (PAL) interface defined in `com.google.displaysafety.audio.IHarAudioVendor`.

## Purpose

When OEMs or silicon vendors receive or develop updates for their vendor audio daemon (`com.google.displaysafety.audio.service` or custom vendor PAL), this compliance test suite serves as the **Platform Acceptance and Regression Gate**. It enables isolation testing on target hardware to guarantee that new PDK and PAL releases maintain strict interface contracts, valid state transitions, correct error handling, and sub-100ms real-time audio startup performance.

---

## Architecture & Target Overview

* **Module Target Name**: `VtsHalDisplaySafetyAudioTargetTest`
* **Location**: `packages/services/display_safety/service/vts/`
* **Implementation Language**: C++ NDK (`libbinder_ndk`, `com.google.displaysafety.audio-V1-ndk`, `libaidlvintf_gtest_helper`)
* **Service Discovery**: Uses `android::getAidlHalInstanceNames(IHarAudioVendor::descriptor)` to dynamically query VINTF-declared instances.

---

## Test Suite Coverage

The test suite executes 10 comprehensive verification modules:

### 1. VINTF Discovery & Service Binding
* **`ServiceDeclaredAndBound`**: Verifies that the service instance is properly declared in the device VINTF manifest and successfully binds via `AServiceManager_waitForService`.

### 2. Capabilities & Query Operations
* **`QueryPlaybackModeAndCapabilities`**: Queries `getPlaybackMode()` and verifies returned capability flags (`hasVolumeControl`, `hasSpatializationControl`) across all defined semantic `AudioUsage` values:
  * `AudioUsage::MEDIA_PLAYBACK`
  * `AudioUsage::SYSTEM_SOUND`
  * `AudioUsage::SAFETY_CHIME`
  * `AudioUsage::NAVIGATION_GUIDANCE`
  * `AudioUsage::VOICE_ASSISTANT`

### 3. State Machine & Illegal State Enforcement
* **`OperationsOnUnopenedDeviceReturnError`**: Validates the AIDL specification mandate that calling stream operations (`getPcmFormat`, `getPlaybackRate`, `getBufferSizeBytes`, `queuePlayBytes`, `getBytesPendingPlayback`, `flushRemainingBytes`) on an **unopened** or **closed** device must return binder exception code `EX_ILLEGAL_STATE`.

### 4. Device Lifecycle
* **`OpenAndCloseDeviceLifecycle`**: Verifies explicit hardware resource allocation via `openDevice(usage)` and release via `closeDevice(usage)`. Validates that stream properties (PCM format, sample rate, period buffer size) return valid non-zero values while open, and return errors after closing.

### 5. Hardware Controls & Custom Parameters
* **`VolumeAndSpatializationControls`**: Verifies volume attenuation adjustments in millibels (`setVolumeMillibel` / `getVolumeMillibel`) and spatialization toggling (`setSpatialization`).
* **`CustomParametersExchange`**: Verifies vendor-specific custom parameter payload roundtrips (`setCustomParameter` / `getCustomParameter`) up to binder transaction payload bounds (64 KB).

### 6. Streaming & Flush Lifecycle
* **`AudioStreamingAndFlushLifecycle`**:
  * Ingests raw PCM byte chunks via `queuePlayBytes`.
  * Verifies non-blocking buffer status calls (`isReadyForMoreBytes`, `getBytesPendingPlayback`).
  * Initiates buffer drain via `flushRemainingBytes`, retrieves an opaque completion token, polls `hasFlushCompleted`, and tests `stopFlush` abort handling.

### 7. Concurrency & Reliability
* **`ConcurrentAudioUsages`**: Tests simultaneous active streaming across multiple distinct `AudioUsage` channels (e.g. `SAFETY_CHIME` and `SYSTEM_SOUND` active concurrently).
* **`RapidOpenCloseLifecycleStress`**: Stress tests 50+ rapid consecutive `openDevice` / `closeDevice` iterations to detect ALSA card handle or file descriptor leaks.

### 8. Real-Time Latency Acceptance
* **`PerformanceOpenDeviceLatency`**: Measures hardware `openDevice` execution latency and asserts it completes within safety-critical alert time bounds (< 100ms threshold; typical hardware results < 5ms).

---

## How to Run

### Prerequisites

1. Set up the Android build environment and select your device lunch target:
   ```bash
   source build/envsetup.sh
   lunch aosp_cf_arm64_sdv_media-trunk_staging-userdebug
   ```
2. Connect your target device via ADB and verify connectivity:
   ```bash
   adb devices
   ```

### Running the Full Compliance Suite

To execute the entire compliance test suite against a connected target hardware device:

```bash
atest VtsHalDisplaySafetyAudioTargetTest -s <device_serial>
```

*Example for local test device (`172.16.243.14:5556`):*
```bash
atest VtsHalDisplaySafetyAudioTargetTest -s 172.16.243.14:5556
```

### Running Specific Test Categories

You can run individual tests or benchmark filters:

```bash
# Run only latency performance benchmarks
atest VtsHalDisplaySafetyAudioTargetTest -s 172.16.243.14:5556 -- --gtest_filter=*Performance*

# Run stream lifecycle & data ingestion tests
atest VtsHalDisplaySafetyAudioTargetTest -s 172.16.243.14:5556 -- --gtest_filter=*AudioStreaming*

# Run state machine & illegal state enforcement checks
atest VtsHalDisplaySafetyAudioTargetTest -s 172.16.243.14:5556 -- --gtest_filter=*UnopenedDevice*
```

---

## What to Expect

### Expected Test Output

A passing delivery run produces output structured as follows:

```text
arm64-v8a VtsHalDisplaySafetyAudioTargetTest (11 Tests)
[1/11] AidlTestHelper#CheckNoUnimplementedInterfaces: PASSED (0ms)
[2/11] PerInstance/DisplaySafetyAudioHalTest#ServiceDeclaredAndBound/0_com_google_displaysafety_audio_IHarAudioVendor_default: PASSED (6ms)
[3/11] PerInstance/DisplaySafetyAudioHalTest#QueryPlaybackModeAndCapabilities/0_com_google_displaysafety_audio_IHarAudioVendor_default: PASSED (1ms)
[4/11] PerInstance/DisplaySafetyAudioHalTest#OperationsOnUnopenedDeviceReturnError/0_com_google_displaysafety_audio_IHarAudioVendor_default: PASSED (1ms)
[5/11] PerInstance/DisplaySafetyAudioHalTest#OpenAndCloseDeviceLifecycle/0_com_google_displaysafety_audio_IHarAudioVendor_default: PASSED (6ms)
[6/11] PerInstance/DisplaySafetyAudioHalTest#VolumeAndSpatializationControls/0_com_google_displaysafety_audio_IHarAudioVendor_default: PASSED (10ms)
[7/11] PerInstance/DisplaySafetyAudioHalTest#CustomParametersExchange/0_com_google_displaysafety_audio_IHarAudioVendor_default: PASSED (8ms)
[8/11] PerInstance/DisplaySafetyAudioHalTest#AudioStreamingAndFlushLifecycle/0_com_google_displaysafety_audio_IHarAudioVendor_default: PASSED (6ms)
[9/11] PerInstance/DisplaySafetyAudioHalTest#ConcurrentAudioUsages/0_com_google_displaysafety_audio_IHarAudioVendor_default: PASSED (10ms)
[10/11] PerInstance/DisplaySafetyAudioHalTest#RapidOpenCloseLifecycleStress/0_com_google_displaysafety_audio_IHarAudioVendor_default: PASSED (273ms)
[11/11] PerInstance/DisplaySafetyAudioHalTest#PerformanceOpenDeviceLatency/0_com_google_displaysafety_audio_IHarAudioVendor_default: PASSED (4ms)

-------
arm64-v8a VtsHalDisplaySafetyAudioTargetTest: Passed: 11, Failed: 0
All tests passed!
```

### Common Failure Symptoms & Troubleshooting

| Failure Symptom | Cause | Resolution |
|---|---|---|
| `ServiceDeclaredAndBound` FAILED | Service not declared in VINTF or daemon not running. | Verify `manifest.xml` / `compatibility_matrix.xml` includes `com.google.displaysafety.audio.IHarAudioVendor` and service process is active. |
| `OperationsOnUnopenedDeviceReturnError` FAILED | Vendor service does not enforce unopened state checks. | Update vendor service methods to check stream open state and return `EX_ILLEGAL_STATE` exception when unopened. |
| `OpenAndCloseDeviceLifecycle` FAILED | ALSA PCM parameter error or device node missing. | Check `/proc/asound/pcm` and ensure audio device JSON configuration matches actual target hardware ALSA card/device indices. |
| `PerformanceOpenDeviceLatency` FAILED (> 100ms) | Synchronous blocking overhead during hardware initialization. | Optimize vendor driver initialization to ensure safety chime streams open within microsecond/millisecond bounds. |
