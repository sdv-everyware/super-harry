# HAR Audio API

For an overview of audio across Harry, see [audio.md](/docs/audio.md).

## Audio V2

Audio V2 provides the primary interface for managing and playing audio assets
within the Harry framework.

### Key Concepts

- **`AudioManager`**: The central struct responsible for managing audio
  resources, playback channels, and configuration. It acts as the main entry
  point for all audio operations.
- **Audio Assets**: Sounds that can be played. These are typically identified by
  a unique ID (often an enum like `AppAudioAsset` converted to `AudioAssetId`)
  for type safety. Audio V2 supports:
  - **WAV Assets**: Loaded from `.wav` files.
  - **Synthesized Assets**: Generated programmatically (e.g., sine waves for
    simple tones).
- **Playback**: The `AudioManager` provides methods to initiate playback of
  registered assets (e.g., `play_sound`, `play_chime`). Playback can often be
  configured with parameters like volume.
- **Configuration (`ChimeConfig`)**: Defines properties for audio playback, such
  as volume levels, output settings, and potentially behaviors for overlapping
  sounds (though some options might be deprecated).

### Initialization

The `AudioManager` needs to be initialized, typically with configuration loaded
from a file (like `ChimeConfig`). This setup process registers the available
audio outputs and prepares the manager for loading assets and handling playback
requests.

### Loading Assets

Assets must be loaded into the `AudioManager` before they can be played. Helper
functions often exist to load common asset types:

- **Synthesized Assets**: Usually initialized with specific parameters
  (frequency, amplitude).
- **WAV Assets**: Loaded by providing file paths and associated asset IDs. The
  manager handles reading the file data.

### Playing Sounds

Once assets are loaded, they can be played using their ID via the
`AudioManager`.

### Error Handling

Most operations on the `AudioManager` return a `Result` (e.g.,
`Result<(), AudioError>`), allowing the caller to handle issues like
configuration errors, file loading problems, or playback failures.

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
