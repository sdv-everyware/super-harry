#![allow(missing_docs)]
use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let out_dir = env::var("OUT_DIR").unwrap();
    let out_file = PathBuf::from(out_dir).join("vehicledata_topics.rs");

    let status = Command::new("python3")
        .args(["gen_topics.py", "--cargo", "vehicledata_system.vsidl", out_file.to_str().unwrap()])
        .status()
        .expect("Failed to run gen_topics.py");

    assert!(status.success(), "gen_topics.py failed");

    println!("cargo:rerun-if-changed=vehicledata_system.vsidl");
    println!("cargo:rerun-if-changed=gen_topics.py");
}
