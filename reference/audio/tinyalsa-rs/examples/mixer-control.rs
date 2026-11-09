/*
 * Copyright (C) 2025 The Android Open Source Project
 *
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

//! Demonstrates control of the audio mixer via the tinyalsa-rs crate.

use std::env;
use std::num::ParseIntError;
use std::process;

const PCM_CARD_NUMBER: u32 = 0;

fn main() {
    println!("Running Tinyalsa Mixer control.");

    // Allowing 2 or 3 args, as cargo `run --example ...` passes the executable name as first arg.
    match parse_args() {
        Ok((control_id, control_value)) => set_control(control_id, control_value),
        Err(err) => {
            println!("Invalid arguments: {}", err);
            println!("How to use:");
            println!("mixer-control <control-id> <control-value>");
            println!("mixer-control 96 50");
            process::exit(1);
        }
    }
}

fn parse_args() -> Result<(u32, i32), String> {
    let mut args = env::args().peekable();
    if args.peek().expect("Missing expected arguments").contains("mixer-control") {
        // Ignores the first arg if it's the sample name (e.g. the case when running with
        // `cargo run --example ...`)
        args.next();
    }
    let control_id: u32 = args
        .next()
        .ok_or("Missing control_id argument")?
        .parse()
        .map_err(|err: ParseIntError| err.to_string())?;
    let control_value: i32 = args
        .next()
        .ok_or("Missing control value argument")?
        .parse()
        .map_err(|err: ParseIntError| err.to_string())?;
    if let Some(next_arg) = args.peek() {
        return Err(format!("Got unexpected argument {}", next_arg));
    }
    Ok((control_id, control_value))
}

/// Sets the control of given control ID.
/// To find out what controls are available, run "tinymix controls", from the tinyalsa-rs build
/// output.
fn set_control(control_id: u32, control_value: i32) {
    // SAFETY: The ffi call either returns a valid pointer to an initialized mixer device, or
    // null upon failure. We check for the null case below.
    let mixer = unsafe { tinyalsa_rs::mixer_open(PCM_CARD_NUMBER) };
    if mixer.is_null() {
        println!("Unable to open mixer for sound card {}", PCM_CARD_NUMBER);
        process::exit(1);
    }

    // SAFETY: The ffi call either returns a valid pointer to a mixer control, or null upon
    // failure. We check for the null case below.
    let ctl = unsafe { tinyalsa_rs::mixer_get_ctl(mixer, control_id) };
    if ctl.is_null() {
        println!("Unable to get mixer control with id {}", control_id);
        process::exit(1);
    }

    // SAFETY: These ffi calls are safe, because we've verified that the `ctl` pointer is valid.
    let (min_control, max_control) = unsafe {
        (tinyalsa_rs::mixer_ctl_get_range_min(ctl), tinyalsa_rs::mixer_ctl_get_range_max(ctl))
    };
    if control_value < min_control || control_value > max_control {
        println!(
            "Invalid control for control {}, control supports range [{}, {}]",
            control_id, min_control, max_control
        );
        process::exit(1);
    }
    println!(
        "Supported control values for id {} {{min: {}, max: {}}}",
        control_id, min_control, max_control
    );

    // SAFETY: This ffi call is safe, because we've verified that the `ctl` pointer is valid.
    let ctl_num_values = unsafe { tinyalsa_rs::mixer_ctl_get_num_values(ctl) };

    // Updates all the available values in the control.
    // Otherwise, for volume controls and stereo output, i = 0 here is left channel
    // and i = 1 is right channel.
    for i in 0..ctl_num_values {
        println!("Setting mixer control value {} to {}", i, control_value);
        // SAFETY: This is safe because `ctl` is valid and we've queried the number of values
        // available to set on this control.
        unsafe {
            tinyalsa_rs::mixer_ctl_set_value(ctl, i, control_value);
        }
    }
}
