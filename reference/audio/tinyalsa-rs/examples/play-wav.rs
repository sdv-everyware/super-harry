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

//! Example of playing a wav file with the tinyalsa-rs crate.

use std::env;
use std::ffi::CStr;
use std::os::raw::c_int;
use std::os::raw::c_void;
use std::process;

use hound::Sample;
use hound::WavReader;

use tinyalsa_rs::pcm_config;
use tinyalsa_rs::pcm_format_PCM_FORMAT_S16_LE;
use tinyalsa_rs::PCM_OUT;

const PCM_CARD_NUMBER: u32 = 0;
const PCM_DEVICE_NUMBER: u32 = 0;

// Parameters here have to match an existing PCM, otherwise pcm_open fails.
const SOUND_DEVICE_CONFIG: tinyalsa_rs::pcm_config = pcm_config {
    // The number of channels in a frame.
    channels: 2,
    // The number of frames per second.
    rate: 48000,
    // The number of frames in a period.
    period_size: 3072,
    // The number of periods in a PCM.
    period_count: 2,
    // The sample format of a PCM.
    format: pcm_format_PCM_FORMAT_S16_LE,

    // Using defaults for below properties.
    start_threshold: 0,
    stop_threshold: 0,
    silence_threshold: 0,
    silence_size: 0,
    avail_min: 0,
};

fn main() {
    println!("Running Tinyalsa Wav playback.");

    match parse_args() {
        Ok(filename) => play_wav_file(&filename),
        Err(err) => {
            println!("Invalid arguments: {}", err);
            println!("How to use:");
            println!("play-wav <wav-file-path>");
            println!("play-wav examples/assets/wilhelm_scream.48000.wav");
            process::exit(1);
        }
    }
}

fn parse_args() -> Result<String, String> {
    let mut args = env::args().peekable();
    if args.peek().expect("File path is missing").contains("play-wav") {
        // Ignores the first arg if it's the sample name (e.g. the case when running with `cargo run --example ...`)
        args.next();
    }
    let filename = args.next().expect("Unable to read file name argument");
    if let Some(next_arg) = args.peek() {
        return Err(format!("Got unexpected argument {}", next_arg));
    }
    Ok(filename)
}

fn play_wav_file(filename: &String) {
    println!("Playing file {}", filename);

    let reader = WavReader::open(filename).expect("Error opening file");
    let spec = reader.spec();
    println!("{:#?}", spec);
    let samples = reader
        .into_samples::<i16>()
        .map(|sample| sample.expect("Failed to read from wav file").as_i16())
        .collect::<Vec<i16>>();

    let pcm = open_pcm();

    // SAFETY: The `pcm` pointer returned by open_pcm is guaranteed to be safe.
    unsafe { println!("PCM Opened {:?}.", *pcm) };

    let frames_per_buffer = SOUND_DEVICE_CONFIG.period_size * SOUND_DEVICE_CONFIG.period_count;

    // SAFETY: The `pcm` pointer is guaranteed to be valid at this point.
    let bytes_per_buffer = unsafe { tinyalsa_rs::pcm_frames_to_bytes(pcm, frames_per_buffer) };

    let data_chunks = divide_data_to_buffers(&samples, bytes_per_buffer as usize);
    println!(
        "Buffer divided into {} buffers of {} bytes per.",
        data_chunks.len(),
        bytes_per_buffer
    );

    for chunk in data_chunks {
        // SAFETY: This ffi call writes frames to the provided `pcm` device. The device pointer
        // is valid. The data chunks were created by safe code, and we simply extract the
        // low-level pointer to those chunks before passing them to the C library.
        let frames_written: c_int = unsafe {
            tinyalsa_rs::pcm_writei(pcm, chunk.as_ptr() as *const c_void, frames_per_buffer)
        };

        // The pcm_writei function returns negative number if write was not successful.
        if frames_written < 0 {
            // SAFETY: The `pcm` pointer will still be valid here (even after an unsuccessful
            // write.
            unsafe {
                print_pcm_error(pcm);
            }
            break;
        } else {
            println!("Frames written successfully: {}", frames_written);
        }
    }

    // SAFETY: The `pcm` pointer is valid to this point.  This will close the device and
    // afterward, the pointer will no longer be valid.
    unsafe { tinyalsa_rs::pcm_close(pcm) };
}

/// Opens the default PCM device.
///
/// Returns a pointer to an initialized PCM device instance.
fn open_pcm() -> *mut tinyalsa_rs::pcm {
    // SAFETY: This is a simple ffi call to a C function provided by tinyalsa.  The parameters
    // are reasonable defaults to attempt to open a default system device. The returned pointer
    // is promised to be valid, although it may be in an error state, which is dealt with below.
    let pcm: *mut tinyalsa_rs::pcm = unsafe {
        tinyalsa_rs::pcm_open(PCM_CARD_NUMBER, PCM_DEVICE_NUMBER, PCM_OUT, &SOUND_DEVICE_CONFIG)
    };

    // SAFETY: The `pcm` pointer was just obtained above and is in a valid state. The call
    // below checks for errors.
    unsafe {
        if tinyalsa_rs::pcm_is_ready(pcm) == 0 {
            print_pcm_error(pcm);
            process::exit(1);
        }
    }

    // At this point, we know that the pcm pointer and the device it refers to are in a
    // healthy state.
    pcm
}

/// Splits the given samples into chunks of the given size.
fn divide_data_to_buffers(samples: &[i16], bytes_per_chunk: usize) -> std::slice::Chunks<'_, u8> {
    // SAFETY: Converts the provided samples to bytes with the correct alignment. Endianness is
    // not a concern as .wav file samples are always little-endian.
    let data_bytes = unsafe { samples.align_to::<u8>().1 };
    assert!(
        bytes_per_chunk.is_multiple_of(2),
        "Requested playback buffer size misaligned with WAV file sample size, \
        samples can not be split across buffers"
    );
    data_bytes.chunks(bytes_per_chunk)
}

/// Prints the error message associated with the current state of the given PCM device pointer.
///
/// # Safety
///
/// The PCM device pointer must point to a valid PCM device instance.
unsafe fn print_pcm_error(pcm: *mut tinyalsa_rs::pcm) {
    // SAFETY: The user ensures that the given `pcm` pointer is valid.
    let message: &CStr = unsafe { CStr::from_ptr(tinyalsa_rs::pcm_get_error(pcm)) };
    println!("PCM error: {}", message.to_str().unwrap());
}
