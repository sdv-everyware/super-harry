# HAR Camera API

## Getting Started

The `HAR` Camera API provides the means to manage camera devices and operate
them to obtain the imagery data.

### API

#### ICameraManager

This trait declares methods to manage camera devices available to `HAR`
applications.

```rust
/// A trait that declares methods to manage camera devices.
pub trait ICameraManager {
    /// Default constructor. Return a ICameraManager instance or an error.
    fn new() -> Result<Box<Self>, Error>;

    /// Get a list of camera descriptors. An empty list will be returned if
    /// any error happens in enumerating camera devices.
    fn get_camera_list(&mut self) -> Vec<CameraDescriptor>;

    /// Open a camera device associated with a given id and return a handle that implements
    /// ICameraDevice trait.
    fn open(&mut self, id: &CameraId) -> Result<Arc<Mutex<dyn ICameraDevice>>, Error>;

    /// Close a current camera device.
    fn close(&mut self, id: &CameraId) -> Result<(), Error>;
}
```

##### CameraDescriptor

This structure defines a set of characteristics that describes a single camera
device.

```rust
/// A structure that describes a single camera device.
#[derive(Clone)]
pub struct CameraDescriptor {
    /// String identifier of a camera device this structure represents.
    pub id: String,
    /// Stream configurations this camera device provides.
    pub configurations: std::collections::HashSet<CameraStreamConfiguration>,
}
```

##### CameraStreamConfiguration

This structure defines a set of attributes that represents a single data stream
from a camera device. Each camera device must provide at least one
`CameraStreamConfiguration` object.

```rust
/// A structure that represents characteristics of a video stream.
#[derive(Clone)]
pub struct CameraStreamConfiguration {
    /// Width of output of this stream in pixels.
    pub width: usize,

    /// Height of output of this stream in pixels.
    pub height: usize,

    /// An average frame rate in frame-per-second.
    pub frame_rate: FrameRate,

    /// A format of this stream's output. A client may infer a byte-per-pixel from this field.
    pub format: CameraColorFormat,
}
```

In current version, `HAR` Camera API supports following color formats:

- RGBA32
- NV12
- NV21
- UYVY
- RAW,
- And, Y8

#### ICameraDevice

This trait declares methods to operate a camera device.

```rust
/// A trait that declares methods to operate a target camera device.
pub trait ICameraDevice {
    /// Start a data stream that attributes are matching to given configuration best.
    /// If a desired configuration is not given, a data stream will be initiated in
    /// its default configuration and return.
    fn start(
        &mut self,
        configuration: &CameraStreamConfiguration,
        listener: Arc<Mutex<dyn ICameraStreamListener + Send>>,
    ) -> Result<CameraStreamConfiguration, Error>;

    /// Stop a data stream from this camera device.
    fn stop(&mut self);

    /// Get a description of this camera device.
    fn get_descriptor(&mut self) -> Result<CameraDescriptor, Error>;

    /// Return a consumed buffer to the camera device.
    fn done_with_frame(&mut self, buffer: FrameBufferEventDesc);
}
```

`HAR` applications are expected to implement `ICameraStreamListener` trait and
pass it to `HAR` Camera API implementation, to receive data and other events
from a target device.

##### ICameraStreamListener

This trait declares methods to listen to frame buffers and other stream events
from a target camera device.

```rust
/// A trait that declares a method to listen to data stream from a target camera device.
pub trait ICameraStreamListener {
   /// A listener method to receive various stream events including a new frame buffer.
   fn on_event(&self, event: CameraStreamEvent) -> Result<(), Error>;
}
```

`CameraStreamEvent` declares following 4 event types:

- `NewFrameBuffer`: This event type informs the arrival of a new frame buffer.
- `StreamStarted`: This notifies that a data stream is successfully started.
- `StreamStopped`: This tells that a current data stream has successfully ended.
- `StreamHang`: This event type reports that no frame buffer has been arrived
  for a while and therefore a data stream may be hanging unexpectedly.

`FrameBufferEventDes`c describes a single frame buffer with a unique identifier
and other attributes such as width and height. `HAR` Camera API is designed to
share frame buffers as a `FrameBufferShared` object that allows applications
only to read data.

All other stream events are described by `CameraStreamEventDesc` that contain
optional data, which OEMs may use to share additional event information.

### Start and stop a data stream

This section describes how `HAR` applications can start receiving data from a
target camera device. The first step to start a data stream is finding a target
camera device to use. If the application does not statically know which camera
device is the best for their purposes.

```rust
// Create a CameraManager object and retrieve a list of cameras available.
let mut manager: Box<CameraManager> = CameraManager::new()?;
let available_cameras: Vec<CameraDescriptor> = manager.get_camera_list();

// Evaluate cameras to choose the best camera to use.
let mut camera_to_use;
for entry in available_cameras {
    // Evaluate current camera.
    if is_better_than_current {
        camera_to_use = entry;
    }
}

// Open a camera.
let device: Arc<Mutex<dyn ICameraDevice>> = manager.open(&camera_to_use.id);
...
```

`ICameraDevice::start()` method requires two parameters; one is a desired
configuration of a data stream and another is an implementation of
ICameraStreamListener trait. `HAR` Camera API implementation will send a
`CameraStreamEvent::StreamStarted` event when it successfully starts capturing
and forwarding frames.

```rust
let listener: Arc<Mutex<CameraStreamListenerImpl>> =
    Arc::new(Mutex::new(CameraStreamListenerImpl::new(...)?));
...
match device.lock() {
    Ok(mut device) => {
        device.start(&camera_to_use.configurations[0], &listener.clone())?;
    },
    Err(e) => {
        // Handle a failure to secure a device handle.
    },
}
```

If it succeeds to start a data stream, `HAR` Camera API implementation soon
starts forwarding frame buffers via a passed `ICameraStreamListener` object’s
`on_event()` method.

```rust
impl ICameraStreamListener for CameraStreamListenerImpl {
    fn on_event(&self, event: CameraStreamEvent) -> Result<(), Error> {
        // Simply forward event to the client.
        match event {
            CameraStreamEvent::NewFrameBuffer(desc) => {
                // Process a newly delivered frame.
                ...

                // Tell HAR Camera API implementation that we're done with this frame
        // buffer.
        match self.device.lock() {
                    Ok(mut device) => {
                        device.done_with_frame(desc);
                    }
                    Err(_) => {}
                 };
            }

            CameraStreamEvent::StreamHang(_) => {}
            CameraStreamEvent::StreamStarted(_) => {}
            CameraStreamEvent::StreamStopped(_) => {}
        };

        Ok(())
    }
}
```

The application also can request stopping the current data stream by calling
`ICameraDevice::stop()` method. `HAR` Camera API implementation will send a
`CameraStreamEvent::StreamStopped` event when it stops capturing and sending
frames successfully.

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
