# Tinyalsa RS Examples

## Setup

Follow the instructions in [docs/audio.md](/docs/audio.md) to make sure audio is
set up.

Ensure you have the `crates/tinyalsa-rs/tinyalsa` git submodule checked out (if
not, run `git submodule update --init --recursive`)

## Running the examples

### Locally (gLinux)

1. Ensure you have rust & cargo installed
1. Open the display-safety crate root
1. run
   `cargo run --example play-wav crates/tinyalsa-rs/examples/assets/wilhelm_scream.48000.wav`
   \`

#### Cloudtop

Since cloudtop does not have any physical audio device, we need to create a
virtual sound card

1. Add a default loopback audio device using `sudo modprobe snd-aloop`
1. Make sure your user is a member of the `audio` group
   (`usermod -a -G audio $USER`)
1. Verify that you have permissions to the loopback devices, running `aplay -l`,
   seeing output like

```shell
    aplay -l
    **** List of PLAYBACK Hardware Devices ****
    card 0: Loopback [Loopback], device 0: Loopback PCM [Loopback PCM]
    ... subdevices ...
    card 0: Loopback [Loopback], device 1: Loopback PCM [Loopback PCM]
    ... subdevices ...
```

4. In one terminal, record sound using
   `arecord -D hw:0,1 -f S16_LE -c 2 -r 48000 recorded.wav`
1. In another terminal, run the application. Sound output will be recorded by
   the loopback device and output in `recorded.wav`

### SDV Media (Osprey)

1. Build and flash SDV Media on a device
1. Build the crate for aarch64-android using the following command.
   `PATH=$PATH:$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin cargo build --example play-wav --target=aarch64-linux-android`
1. Push the built output to the device running SDV Media using the following
   commands

```sh
  adb root
  adb push crates/tinyalsa-rs/examples/assets /data/local/tmp/assets
  # Ensure the output target directory matches your build output
  adb push target/aarch64-linux-android/debug/examples/play-wav /data/local/tmp
  adb shell "/data/local/tmp/play-wav /data/local/tmp/assets/wilhelm_scream.48000.wav"
```

### SDV Media (Cuttlefish)

1. Build and flash SDV Media on a device
1. Build the crate for aarch64-android using the following command.
   `PATH=$PATH:$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin cargo build --example play-wav --target=x86_64-linux-android`
1. Push the built output to the device running SDV Media using the following
   commands

```sh
  adb root
  adb push crates/tinyalsa-rs/examples/assets /data/local/tmp/assets
  # Ensure the output target directory matches your build output
  adb push target/x86_64-linux-android/debug/examples/play-wav /data/local/tmp
  adb shell "/data/local/tmp/play-wav /data/local/tmp/assets/wilhelm_scream.48000.wav"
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
