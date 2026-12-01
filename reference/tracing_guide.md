# Display Safety Partner Tracing & Performance Measurement Guide

This document describes how to capture Perfetto traces and measure
safety-critical performance metrics for the Display Safety reference
implementation (High Availability Renderer, DriverUI, and Safety Monitor).

## 1. Overview of Tracing in Display Safety

The Display Safety reference implementation utilizes Android ATrace and Perfetto
for performance monitoring. Trace events are instrumented in key paths:

*   **`harry-app-core`**: Processes vehicle signal updates, UI state changes,
    and frame rendering triggers.
*   **`har-platform-android`**: Implements EGL/KMS buffer swap operations in the
    looper.
*   **`safety-monitor`**: Periodically captures framebuffers, runs pixel/TFLite
    verification, and evaluates mismatches.

--------------------------------------------------------------------------------

## 2. Capturing Perfetto Traces

Partners can capture high-fidelity traces using the Perfetto command-line helper
script.

### Prerequisites

*   A target device or emulator connected via `adb`.
*   The `record_android_trace` tool.

### Capture Steps

1.  **Download the Helper Script (Optional)** If not already present in your
    AOSP workspace, download the helper script:

    ```bash
    curl -O https://raw.githubusercontent.com/google/perfetto/main/tools/record_android_trace
    chmod +x record_android_trace
    ```

2.  **Run the Capture** Use the pre-configured trace profile `tracing.pbtx`
    located under `packages/services/display_safety/`:

    ```bash
    # From your AOSP root directory
    ./external/perfetto/tools/record_android_trace \
      -c packages/services/display_safety/tracing.pbtx \
      -o /tmp/display_safety.perfetto-trace
    ```

3.  **Visualize the Trace** Open the generated
    `/tmp/display_safety.perfetto-trace` file by dragging it into the
    [Perfetto Web UI](https://ui.perfetto.dev/).

--------------------------------------------------------------------------------

## 3. Safety Performance Metrics

The table below outlines the 5 key safety performance metrics. Detailed
measurement instructions for each follow.

Metric                                         | Start Trigger                                                | End Trigger                                                       | Target Latency
:--------------------------------------------- | :----------------------------------------------------------- | :---------------------------------------------------------------- | :-------------
**1. Telltale Icon Rendering Latency**         | `ProcessVehicleDataUpdate` slice                             | KMS Display Fence signaled (`drm_vblank` or `kms_fence_signaled`) | < 100 ms
**2. CRC Config/Enable Latency**               | Configuration Load / Init                                    | First CRC calculation check / DRM CRC Enable write                | < 50 ms
**3. Safety Fault Error Notification Latency** | Vehicle data gRPC packet arrival (`publish_telltale_status`) | Mismatch warning (`tracing::warn!`) slice                         | < 100 ms
**4. Safety Transition Latency**               | First mismatch warning slice                                 | Fallback mitigation active (driver / overlay write)               | < 250 ms
**5. RVC Boot Latency**                        | RVC VM setup start                                           | First camera frame presented on screen                            | < 2.0 seconds

--------------------------------------------------------------------------------

## 4. Measurement Steps

### Metric 1: Telltale Icon Rendering Latency

This measures the path from receiving a vehicle bus signal to presenting the
updated telltale icon on screen.

1.  **Locate the Start Slice:**
    *   In the Perfetto track representing the High Availability Renderer
        (`harry_app`), search for the slice **`ProcessVehicleDataUpdate`**.
    *   Note the start timestamp: $T_{\text{start}}$.
2.  **Locate the End Slice:**
    *   Look for the user-space EGL/KMS buffer swap slice **`looper:
        swap_buffers`** or the hardware page flip signal: **`drm_vblank`** or
        **`kms_fence_signaled`** in the kernel ftrace events.
    *   Note the completion timestamp: $T_{\text{end}}$.
3.  **Calculate Latency:** $$\text{Rendering Latency} = T_{\text{end}} -
    T_{\text{start}}$$

--------------------------------------------------------------------------------

### Metric 2: CRC Config/Enable Latency

This measures the time taken to configure golden CRC values and activate CRC
checks in the display controller.

1.  **Locate the Start Slice:**
    *   Search for the initialization sequence start (e.g.,
        `telltale_monitoring_thread` thread spawn or configuration loader
        start).
    *   Note the timestamp: $T_{\text{init\_start}}$.
2.  **Locate the End Slice:**
    *   Search for the completion of golden value registry or the first active
        screen check slice (e.g., successful DRM properties commit).
    *   Note the timestamp: $T_{\text{crc\_enabled}}$.
3.  **Calculate Latency:** $$\text{CRC Enable Latency} =
    T_{\text{crc\_enabled}} - T_{\text{init\_start}}$$

--------------------------------------------------------------------------------

### Metric 3: Safety Fault Error Notification Latency

This measures the time from the physical/network arrival of an invalid or
conflicting vehicle status package via gRPC to the first software warning
trigger.

1.  **Locate the Start Slice:**
    *   Find the arrival of the gRPC request message on the vehicle data server.
        Look for the slice **`publish_telltale_status`** (or general
        `PublishVehicleData`) on the server's gRPC handler thread.
    *   Note the start timestamp: $T_{\text{grpc\_arrival}}$.
2.  **Locate the End Slice:**
    *   Look for the first warning logged by the safety monitor:
        **`tracing::warn!`** slice with the message `"Telltale Mismatch first
        detected for ..."` on the safety monitor track.
    *   Note the timestamp: $T_{\text{warning}}$.
3.  **Calculate Latency:** $$\text{Notification Latency} = T_{\text{warning}} -
    T_{\text{grpc\_arrival}}$$

--------------------------------------------------------------------------------

### Metric 4: Safety Transition Latency

This measures the safety fallback reaction time: from the first mismatch warning
until hardware mitigation is fully activated.

1.  **Locate the Start Slice:**
    *   Look for the first warning logged by the safety monitor:
        **`tracing::warn!`** slice with the message `"Telltale Mismatch first
        detected for ..."` ($T_{\text{warning}}$).
2.  **Locate the End Slice:**
    *   Identify when the fallback mitigation is triggered (e.g., writing to
        hardware registers, triggering a display reset, or drawing an emergency
        static overlay). This is logged as an error **`Telltale Mismatch for
        ...`** after the hold timer expires ($T_{\text{mitigation\_active}}$).
3.  **Calculate Latency:** $$\text{Transition Latency} =
    T_{\text{mitigation\_active}} - T_{\text{warning}}$$

> [!NOTE] **Understanding the Hold Timer:** The Safety Monitor utilizes a hold
> timer (`MONITOR_HOLD_TIME_MS` = 200 ms) to prevent transient false positives
> (e.g., during animated or fading transitions of icons). Fallback mitigation is
> only triggered once a mismatch persists continuously for longer than this hold
> timer. Thus, the target budget of `< 250 ms` includes the 200 ms hold period
> plus up to 50 ms of system processing and display refresh latency.

--------------------------------------------------------------------------------

### Metric 5: RVC Boot Latency

This measures the time taken from the cold boot initialization of the VM to
rendering the first frame of the Rear View Camera.

1.  **Timeline Analysis:**
    *   Compile a unified trace including hypervisor, kernel, and user-space
        tracks.
2.  **Trace the Milestones:**
    *   **$T_1$ (VM Setup):** VM startup event in the host hypervisor
        logs/ftrace (e.g., `kvm_userspace_exit` or specific hypervisor VM
        creation hooks).
    *   **$T_2$ (Driver Load):** Camera driver probing or V4L2 device creation
        events (`device_driver_associate`).
    *   **$T_3$ (R-gear Event):** Shift to Reverse gear signal injection or
        detection (e.g., gRPC message for gear shift).
    *   **$T_4$ (Camera Frames):** First frame capture event via `v4l2_dqbuf`
        kernel ftrace events.
    *   **$T_5$ (First Render):** KMS page-flip (`drm_vblank` or
        `kms_fence_signaled`) showing the RVC layer.
3.  **Calculate Total Boot Latency:** $$\text{RVC Boot Latency} = T_5 - T_1$$
4.  **Calculate Interaction Latency (Reverse Gear to Display):** $$\text{R-gear
    Latency} = T_5 - T_3$$
