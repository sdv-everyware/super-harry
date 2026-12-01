//! A library crate providing ADAS visualization placeholder renderer.

/// Playback module for managing simulation time and animation states.
pub mod playback;
/// Renderer module for rendering the ADAS visualization content in an OpenGL context.
#[cfg(feature = "native")]
pub mod renderer;
