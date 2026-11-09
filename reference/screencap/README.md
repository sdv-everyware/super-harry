# `har_screencap` - screenshotting utility

`har_screencap` is a debugging utility that captures screenshots by
grabbing them directly from DRM framebuffers.

This approach is similar to what ffmpeg's "kmsgrab" [1] does.

## Usage

```bash
# capture contents of all displays connected to /dev/dri/card0 and store them in
# /data/local/tmp/
har_screencap

# show available options
har_screencap --help
```

## Limitations

* `har_screencap` *must* run with sufficient permissions to access
  /dev/dri/card0. To ensure this, run it as root.
* It is possible for a rendering application to use a pixel format that
  `har_screencap` can't yet convert to a bitmap file. Please file a
  go/sdv-media-bug if needed.
* The output filename is hard-coded to `screenshot_$DEVICE_$ID_$TIMESTAMP.bmp`, where
  `$DEVICE` is the filename of the DRM device (for example, `card0`), and `$ID`
  is a zero-based framebuffer index.
* In case an application renders in some multiplanar format, only plane 0 is
  captured.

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
