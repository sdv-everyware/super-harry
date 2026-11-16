/*
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

//! Master side of the multi-process display design.
//!
//! The bridge is a thread that owns a Wayland server (the C shim in
//! `har-wayland-server`) and registers itself with the looper as one external
//! renderer. Every client surface bound to a document node through `har_zone`
//! becomes an external scene of that renderer; every committed dmabuf becomes
//! an [`external_image::ExternalImage`] that the looper samples directly. No
//! copy: the client's buffer is imported as an EGLImage on the looper's EGL
//! display and bound to the node's texture.
//!
//! Synchronization: the client's acquire fence travels inside the image and
//! is waited for on the looper thread right before the texture is bound. The
//! release fence is created on the looper thread when the image is dropped,
//! that is when a newer frame of the same zone replaced it, and goes back to
//! the client through the shim.
//!
//! Frame pacing: a client's `wl_surface.frame` callback is answered on the
//! looper's `SwapComplete`, so clients run at the master's refresh rate; a
//! hidden zone, or one the master does not redraw, gets its callback 50 ms
//! after it asked: it never stalls, and renders no faster than that. A hidden
//! zone's frames do not make the master redraw.

mod bridge;
mod zone_image;

pub use bridge::{start, BridgeConfig, SocketSource};
pub use zone_image::ZoneImage;

/// Lets zones go on display planes of the first KMS context that comes up after the call
/// (`BridgeConfig::zone_plane`). Call it before the looper is created: the context learns of
/// the zone planes when its display is set up.
pub fn listen_for_zone_planes() {
    crate::direct_rendering::zone_plane::listen();
}
