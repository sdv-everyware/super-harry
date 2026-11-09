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

mod implementation;

use implementation::transfer_localizations;
use std::path::PathBuf;

use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = "xml_to_protobuf")]
#[command(version = "1.0")]
struct Cli {
    /// Sets the input XML file
    #[arg(short, long, value_name = "FILE")]
    input: String,

    /// Sets the output protobuf file
    #[arg(short, long, value_name = "FILE", default_value = "./gen_strings.protobuf")]
    output: String,
}

fn main() {
    // Read XML file
    let cli = Cli::parse();

    let input_file = cli.input;
    let output_file = cli.output;

    transfer_localizations(&PathBuf::from(input_file), &PathBuf::from(output_file)).unwrap()
}
