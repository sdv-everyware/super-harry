# TinyALSA Audio Abstraction

This crate provides a higher-level Rust abstraction for audio playback and
device management using the TinyALSA library. It builds upon the raw FFI
bindings from the `tinyalsa-rs` crate to offer a more idiomatic and safer API
for HAR (High Availability Renderer) audio operations on Linux-based systems
that use ALSA via TinyALSA.

## Overview

`tinyalsa-audio` aims to simplify audio integration for HAR applications by
providing:

- An implementation of `har-platform-api::audio::v2::AudioApiFactory` and
  `har-platform-api::audio::v2::AudioDevice` traits for TinyALSA.
- Configuration parsing for audio devices (e.g., from a JSON file).
- Management of PCM playback devices and mixers.
- Handling of audio formats, channel counts, and sample rates.

## Key Components

- **`TinyalsaAudioApi`**: Implements `AudioApiFactory`. It is responsible for
  discovering and creating `TinyalsaAudioDevice` instances based on a provided
  configuration.

- **`TinyalsaAudioDevice`**: Implements `AudioDevice`. Represents a single ALSA
  PCM playback device managed by TinyALSA.

  - Handles opening, closing, configuring, and writing audio data to the PCM
    device.
  - Manages mixer controls associated with the device for volume, muting, etc.

- **`TinyalsaPlaybackMetadata` & `TinyalsaFlushCompletionToken`**: Concrete
  types for metadata and flush tokens as required by the `AudioDevice` trait.

- **`mixer` Module**: Contains logic for interacting with ALSA mixer controls
  via TinyALSA. This includes setting volume, muting, and potentially other
  audio path configurations.

  - `TinyalsaMixer`: Manages a set of mixer controls for an audio device.
  - `Volume`, `Spatialization`: Structs or enums related to volume control and
    audio spatialization.

- **`tinyalsa_config_parser` Module**: Responsible for parsing audio device
  configurations, likely from a JSON file. This configuration would specify
  available ALSA cards, devices, mixer controls, and their properties.

- **`tinyalsa_config_validation` Module**: Provides functions
  (`validate_config`) to validate the parsed audio configuration, ensuring it
  meets the required schema and that specified devices/controls exist.

- **`tinyalsa_channel_extrapolating_api` Module**: Potentially provides an
  `AudioApiFactory` variant that can handle scenarios where the number of audio
  channels in the input data doesn't match the hardware, performing upmixing or
  downmixing.

## Usage

This crate is used by platform implementations that rely on TinyALSA for audio,
such as `har-platform-linux` and potentially some configurations of
`har-platform-android`.

The typical workflow is:

1. **Load Configuration**: An audio configuration file (e.g.,
   `audio_config.json`) is parsed using `tinyalsa_config_parser` and validated
   with `validate_config`.
1. **Create `TinyalsaAudioApi`**: An instance of `TinyalsaAudioApi` is created,
   usually from the parsed configuration.
1. **Obtain `TinyalsaAudioDevice`**: The `AudioManager` (from `har-audio`) uses
   the `TinyalsaAudioApi` to request and open specific audio devices by name or
   ID.
1. **Playback**: The `AudioManager` then uses the obtained `TinyalsaAudioDevice`
   instances to play audio streams.
   - `TinyalsaAudioDevice::open_playback(...)` configures and opens the PCM
     stream.
   - `TinyalsaAudioDevice::write_playback_data(...)` writes audio samples.
   - Mixer controls are adjusted via methods on `TinyalsaAudioDevice` or its
     internal `TinyalsaMixer`.

This crate abstracts the low-level details of `tinyalsa-rs`, providing a more
structured and error-handled approach to ALSA audio for HAR applications.

### Example Configuration (Conceptual JSON)

```json
{
  "devices": [
    {
      "name": "primary_output",
      "card": 0,
      "device": 0,
      "mixer_controls": {
        "master_volume": "Master Playback Volume",
        "master_mute": "Master Playback Switch"
      },
      "default_config": {
        "sample_rate": 48000,
        "channels": 2,
        "format": "PCM_FORMAT_S16_LE",
        "period_size": 1024,
        "period_count": 4
      }
    }
  ]
}
```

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
