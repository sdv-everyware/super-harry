# HAR Audio Subsystem (`harry-app-core::audio`)

The `audio` module provides audio playback, asset management, hardware
abstraction, and thread-isolated command dispatching for the Harry
application. It interfaces with the underlying HAL/PAL (TinyALSA on
Android/QNX) via the `har-platform-api` and `har-audio` crates.

---

## 1. Architecture Overview

```
                      ┌─────────────────────────────────┐
                      │    Consumers & System State     │
                      │  (UI Presenter, Telltales, ADAS)│
                      └────────────────┬────────────────┘
                                       │
                         AudioDispatcher (Clone Handle)
                          .play_chime() / .get_volume()
                                       │
                                       ▼ [std::sync::mpsc]
                       ┌───────────────────────────────┐
                       │   CustomSideEffects::Audio    │
                       │      (AudioCommand Enum)      │
                       └───────────────┬───────────────┘
                                       │
                                       ▼
┌────────────────────────────────────────────────────────────────────────┐
│ SideEffectsProcessor Event Loop (Side Effects Worker Thread)           │
│                                                                        │
│   • Owns dynamic `AudioManager` (injected at instantiation)            │
│   • Processes all `AudioCommand` variants in 0 ms non-blocking loop    │
│   • Resolves asset references & queues stream playback pipelines       │
│   • Interacts with `har_platform_api::audio::v2::AudioApi`             │
│   • Returns query results asynchronously via one-shot channel replies  │
└────────────────────────────────────────────────────────────────────────┘
```

---

## 2. Module Breakdown

* **`dispatcher.rs`**: **Message-Passing Dispatcher**: Lightweight
  `AudioDispatcher` wrapper over `Sender<CustomSideEffects>`, providing
  non-blocking asynchronous audio command dispatching.
* **`initialization.rs`**: **Lifecycle & Startup Optimization**: Configures
  `AudioManager`, discovers audio devices, and runs asynchronous audio
  volume checks and device readiness polling via `run_audio_initialization`.
* **`assets.rs`**: **Asset Management**: Maps `AppAudioAsset` enum variants
  (`WelcomeToHarry`, `Alert`, `TurnSignalOn`, `TurnSignalOff`, `SeatbeltAlert`)
  to WAV and synthesized sine wave assets.
* **`welcome_chime.rs`**: **Startup Welcome Chime**: Plays the initial welcome
  sound across all active audio buses with 150ms fade-in/fade-out curves.
* **`health_reporting.rs`**: **Observability Watchdog**: Periodically samples
  `AudioManagerHealthReport` to detect thread starvation, underruns, or
  latency anomalies.

---

## 3. Key Workflows

### A. Message-Passing Dispatching (`AudioDispatcher`)
Components interact with audio by holding an `AudioDispatcher` handle
backed by the side effects channel:

```rust
let dispatcher = AudioDispatcher::new(side_effects_tx);

// Non-blocking fire-and-forget chime playback
dispatcher.play_chime(AudioBus::Safety, AppAudioAsset::TurnSignalOn, None)?;

// Non-blocking welcome chime playback
dispatcher.play_welcome_chime()?;

// Non-blocking volume modification
dispatcher.set_volume_millibel(&device_id, VolumeMillibel::new(0))?;

// Non-blocking query returning an async receiver
let vol_rx = dispatcher.get_volume_millibel(&device_id)?;
let current_vol = vol_rx.recv()??;
```

### B. Audio Initialization and Startup Chime Workflow
1. **AudioManager Instantiation**: First, an `AudioManager` instance is fully
   instantiated on the UI setup block.
2. **Asynchronous Polling**: A dedicated native OS thread retries `pcm_format`
   readiness up to **20 times at 50ms intervals** (1000ms total maximum
   budget) within `run_audio_initialization` to allow kernel audio nodes to
   initialize without blocking UI boot.
3. **Volume Fallback**: Validates volume levels against `DEFAULT_MIN_VOLUME`
   (`8000 mB`), applying adjustments safely and logging non-fatal warnings
   on failure.
4. **AudioManager Hand-off & Startup Chime**: The shared container
   `pending_audio_manager` (`Arc<RwLock<Option<Arc<AudioManager>>>>`) is passed
   into `SideEffectsProcessor::new(...)`. When the background setup thread
   completes `run_audio_initialization`, it populates `pending_audio_manager`
   and triggers `startup_chime` playback via the `AudioDispatcher` (e.g.
   `AppAudioAsset::WelcomeToHarry` on `AudioBus::Default`).

---

## 4. Testing & Cross-Crate Mocking

Unit tests leverage `mockall` via the `platform-test-support` feature:

* **Upstream Mocks**: Traits in `har-platform-api`, `har-monitoring`, and
  `har-audio` are decorated with
  `#[cfg_attr(any(test, feature = "platform-test-support"), automock)]`.
* **Downstream Consumption**: `harry-app-core` enables
  `features = ["platform-test-support"]` in its `[dev-dependencies]`,
  allowing tests in `initialization.rs`, `side_effects.rs`, and
  `dispatcher.rs` to configure `MockAudioApi`, `MockHarPerformanceMonitor`,
  and `MockBaseAudioDevice` with precise call expectations without requiring
  physical soundcards.

```bash
# Run unit tests
cargo test --package harry-app-core

# Run Android host tests
atest libharry_app_core_tests --host
```
