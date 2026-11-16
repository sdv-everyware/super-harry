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

//! The client's side of Wayland zones: a context that presents into a `wl_surface` of a HAR
//! master instead of a display.
//!
//! A kind of context next to `direct_rendering` (KMS): the renderer draws into a framebuffer
//! of the context, and `swap_buffers` hands the frame to the master over Wayland instead of
//! flipping it on a CRTC.

mod har_wayland_surface_context;
pub use har_wayland_surface_context::*;
pub mod zone_input;
