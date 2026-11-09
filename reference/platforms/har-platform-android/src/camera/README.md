# HAR Camera API implementation for Android

## Getting Started

The `HAR` Camera API is implemented for Android platform with the video for
linux API.

## API implementation

### ICameraDevice

`CameraDevice` structure implements `har_platfom_api::ICameraDevice`. This
structure contains a handle to operate a v4l capture device and a pool of
buffers that will be used to store the imagery data that would be shared with
`HAR` applications.

```rust
#[derive(Clone)]
pub struct CameraDevice {
    // A handle to manage v4l capture device.
    device_handle: Arc<Mutex<Device>>,
    // A data structure that describes this camera device.
    descriptor: CameraDescriptor,
    // A callback to receive frame buffers.
    callback: Option<Arc<Mutex<dyn ICameraStreamListener>>>,
    buffers: Arc<Mutex<LinkedList<BufferRecord>>>,
    running_stream: Arc<RwLock<bool>>,
}
```

This reference API implementation uses memory-mapping I/O to stream data from a
target v4l capture device and captures a new frame at a predefined interval,
33ms. At the moment, this reference implementation only supports `BGRA` input
format and manually converts it into `RGBA` before forwarding frame buffers to
the applications.

```rust
impl ICameraDevice for CameraDevice {
    fn start(
        &mut self,
        _configuration: &CameraStreamConfiguration,
        listener: Arc<Mutex<dyn ICameraStreamListener + Send>>,
    ) -> Result<CameraStreamConfiguration, Error> {
        let device_handle = match self.device_handle.lock()?;
        let mut stream_handle = match MmapStream::with_buffers(&device_handle, VideoCapture, 3)?;
    ...
    let frame_interval = 33;
    thread_spawn(move || {
        ...
        loop {
            ...
            let (buf, _) = match stream_handle.next() {
                Ok(res) => res,
                Err(_) => { continue; }
            };

            // Convert BGRA into RGBA format.
            let rgba_img = convert_color_space(buf);

            // forward current frame buffer.
            match listener.lock() {
                Ok(callback) => {
                    match self.buffers.lock() {
                       Ok(mut buffers) => {
                           // Find an available buffer and fill it if exists.
                           let mut rec = get_available_buffer(buffers);
                           if rec.is_none() {
                               continue;
                           }

                           rec = rec.unwrap()?;
                           match rec.write() {
                               Ok(mut v) => {
                                   *v = Vec::from(rgba_img);
                                   rec.in_use = true;
                               }
                               Err(e) => {
                                   // Handle an error.
                               }
                           }  // match rec.write()

                           buffer_to_send = Some(rec.clone());
                       }
                       Err(e) => {
                           // Handle an error.
                       }
                    } // match self.buffers.lock()

                    match buffer_to_send {
                        Some(desc) => callback.on_event(CameraStreamEvent::NewFrameBuffer(...)),
                        None => Ok(()),
                    };
                }
                Err(e) => {
                    // Handle an error.
                }
            }  // match listener.lock()
```

Applications must return a frame buffer explicitly when they are done with it,
by calling `ICameraDevice::done_width_frame()` method. If they do not, `HAR`
Camera API implementation will stop sending frame buffers and may send
`CameraStreamEvent::StreamHanging`.

```rust
// Return a consumed buffer to the camera device.
fn done_with_frame(&mut self, desc: FrameBufferEventDesc) {
    match self.buffers.lock() {
            Ok(mut buffers) => {
                let mut iter = buffers.iter_mut();
                while let Some(rec) = iter.next() {
                    if rec.id != desc.buffer_id {
                        continue;
                    }

                    rec.in_use = false;
                    return;
                }
            }
            Err(e) => error!("Failed to lock a buffer list, {:?}.", e),
    };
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
