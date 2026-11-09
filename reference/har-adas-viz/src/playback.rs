/// Maintains the temporal state of the visualization playback.
///
/// This structure tracks the relationship between real-world system time
/// and the internal simulation time, accounting for pauses and manual
/// time overrides (scrubbing).
#[derive(Debug, Clone)]
pub struct PlaybackState {
    /// Whether the simulation clock is currently frozen.
    pub paused: bool,
    /// The current accumulated simulation time in seconds.
    pub current_time: f32,
    /// The system timestamp (in seconds) recorded during the previous update cycle.
    pub last_real_time: f32,
}

impl Default for PlaybackState {
    fn default() -> Self {
        PlaybackState { paused: false, current_time: 0.0, last_real_time: 0.0 }
    }
}

impl PlaybackState {
    /// Advances the simulation clock based on the provided real-world timestamp.
    ///
    /// Returns a tuple of `(simulated_time, delta_time)`. If the simulation
    /// is paused, `simulated_time` remains constant and `delta_time` reflects
    /// the real-world passage of time for animation interpolation purposes.
    pub fn update(&mut self, real_time: f32) -> (f32, f32) {
        if self.last_real_time == 0.0 {
            self.last_real_time = real_time;
        }
        let dt = real_time - self.last_real_time;
        self.last_real_time = real_time;

        if !self.paused {
            self.current_time += dt;
        }
        (self.current_time, dt)
    }

    /// Sets the pause state of the simulation.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Manually overrides the current simulation time.
    ///
    /// This is typically used for "scrubbing" the visualization to a specific
    /// point in the sequence.
    pub fn set_time(&mut self, time: f32) {
        self.current_time = time;
    }
}
