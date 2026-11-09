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

//! Generates an approval token to be embedded in the safety monitor source.

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::error::Error;

#[derive(Debug, Clone, Serialize)]
struct ReportApproval {
    approver_name: String,
    approver_email: String,
    file_hash: String,
}

/* Generates a JSON file to be consumed by the Safety Monitor code generator.
   The output file contains an Sha256 hash generated from the approved human readable report,
   As well as the name and email of the approving safety engneer.
*/
fn generate_approval(
    file_path: String,
    name: String,
    email: String,
    path: String,
) -> Result<(), Box<dyn Error>> {
    let mut hasher = Sha256::new();

    if let Ok(buf) = std::fs::read(&file_path) {
        hasher.update(buf);
    } else {
        Err(format!("Error: Could not read from report file path {}", file_path))?;
    }

    let result: String = format!("{:X}", hasher.finalize());

    let approval_output =
        ReportApproval { approver_name: name, approver_email: email, file_hash: result };

    let out_path = format!("{}/approval_file.json", path);

    match std::fs::write(out_path, serde_json::to_string(&approval_output).unwrap()) {
        Ok(_) => Ok(()),
        Err(e) => {
            println!("Error while writing approval file {:?}", e);
            Err(Box::new(e))
        }
    }
}

use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = "HRR Approval")]
#[command(version = "1.0")]
struct Cli {
    /// HRR File Path
    #[arg(short, long)]
    file_path: String,

    /// Approver Name
    #[arg(short = 'n', long)]
    approver_name: String,

    /// Approver Email
    #[arg(short = 'e', long)]
    approver_email: String,

    /// Output Path
    #[arg(short, long)]
    output_path: String,
}

fn main() {
    let cli = Cli::parse();

    let file_path = cli.file_path;
    let approver_name = cli.approver_name;
    let approver_email = cli.approver_email;
    let output_path = cli.output_path;

    match generate_approval(file_path, approver_name, approver_email, output_path) {
        Ok(_) => {
            println!("HRR was Approved.");
        }
        Err(e) => {
            println!("Error on Approving HRR: {:?}", e);
        }
    }
}
