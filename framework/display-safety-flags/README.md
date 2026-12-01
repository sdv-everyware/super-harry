# Display Safety Flags Emulation

This crate emulates the Android `display_safety_flags` library for Cargo/host builds.

## How it works

The build script (`build.rs`) automatically parses `aconfig/display_safety.aconfig` at compile time and generates corresponding Rust getter functions (e.g. `example_flag_enabled() -> bool`) inside the build output directory (`OUT_DIR`).

By default, all emulated flags return `true`.

## Local Overrides

You can locally override flag values for testing purposes without changing the generated code or risking commit conflicts.

1. Create a `local_flags.json` file inside this directory and specify any flags you want to toggle (e.g., setting `"example_flag_enabled": false`):
   ```json
   {
     "example_flag_enabled": false
   }
   ```
2. Re-run `cargo build`. The build script will automatically detect `local_flags.json` and bake the overridden values into the generated functions.

*Note: `local_flags.json` is ignored by git.*
