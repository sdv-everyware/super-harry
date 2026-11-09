# HAR Audio

HAR Audio is the crate to use for Audio playback in HAR.

## Key Modules

- `audio_manager`: Provides the main `AudioManager` struct for controlling audio
  playback.
- `assets`: Defines traits and structures for audio assets (e.g., WAV files,
  sine waves).
- `stream`: Contains logic for building, controlling, and managing audio
  streams.
- `playback`: Handles the playback queue and audio data processing.
- `metadata`: Provides mechanisms for associating metadata with audio streams.
- `pcm_data`: Utilities for handling PCM audio data, including fading.

## Glossary

This section describes commonly used terms for this crate.

### Asset

An AudioAsset in this document relates to some sort of playable audio. Assets
are commonly known and existing throughout the application runtime.

### Device

An AudioDevice, refers to a separate bus for playback of audio. It is the most
granular unit relating to hardware accessed by the system. In the standard SDVM
implementation an AudioDevice refers to a single ALSA PCM.

### Stream

A stream refers to an instance of playback, of an Asset, on a Device. Streams
are short lived and will only persist from the moment of being scheduled, until
reaching completion by being finished, canceled or encountering an error.

## Application Runtime

In general, the lifetime of the Audio Framework aligns closely to the
application runtime.

1. Application Startup\
   When the application starts, an instance of the `AudioManager` is created,
   which is used throughout the application lifetime.
1. Initialization\
   The Application initializes the Audio Devices for playback using
   `audio_manager.start_device(...)`, and loads available assets using
   `audio_manager.add_or_replace_asset(...)`.
1. Application runtime\
   Streams are create and played using the `new_stream_builder(...)` and
   `play(...)` functions, the framework uses additional properties set on the
   stream builder to shape the assets, determine priority etc.
1. Application turndown\
   References to the `AudioManager` are dropped, which closes open devices and
   terminates the framework.

## Playing a chime

The steps required to play a chime are described here. Note that this is
pseudo-code and would not compile. For executable / exact examples, look at the
`examples/` directory in this crate.

```rust
  // Instantiate API and the Audio Manager.
  let api = TinyalsaAudioApi::from_device_config_file(audio_device_config);
  let audio_manager = AudioManager::new( api,  AudioManagerConfig { ... } );

  // Create an asset and add it to the Audio Manager.
  let asset = create_asset( ... );
  audio_manager.add_or_replace_asset(Arc::new(asset));

  /// Start the default device, making it ready for playback.
  let default_device_id = AudioDeviceId::new("default_device");
  audio_manager.start_device(&default_device_id);

  // Build a new stream defining what asset should be played on what device.
  let stream = audio_manager.new_stream_builder(&default_device_id, asset.id()).build();

  // Schedule the created stream to be played.
  let stream_controller = audio_manager.play(stream);

  // The returned stream controller can be used to control the stream (e.g. pause/resume, or just await completion).
  let final_event = stream_controller.await_completion( ...Waiting timeout... );

  // The final event indicates if the stream played successfully or not.
  println!("{}", final_event);
```

## Life of a stream

This section describes the high level steps a stream goes through when played.

1. A stream is built by the application code
1. The stream is added to a playback queue using the `AudioManager.play(...)`
1. The playback thread continuously digests bytes from the top stream in the
   queue, and plays it to an audio device.
1. The playback thread digests data in chunks from the stream.
1. When the stream reaches the end of its data, it returns the final bytes to
   play.
1. The playback thread marks the stream as finished, emitting `Finished` event
   to any listener.
1. The stream is dropped from the queue.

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
