//! Example utility to list active DRM displays and print their expected EDID hashes.

use har_gl_context::get_available_displays;
use std::env;

fn main() {
    let args: Vec<String> = env::args().collect();
    let print_edid = args.iter().any(|arg| arg == "--edid" || arg == "--verbose");

    // Allows overriding the device path, defaults to /dev/dri/card0
    // We skip the program name and any flags
    let device_path = args
        .iter()
        .skip(1)
        .find(|arg| !arg.starts_with("--"))
        .map(String::as_str)
        .unwrap_or("/dev/dri/card0");

    println!("Opening DRM device at {} and fetching available displays...", device_path);
    match get_available_displays(device_path) {
        Ok(displays) => {
            if displays.is_empty() {
                println!("No displays found on device.");
                return;
            }

            for (i, info) in displays.iter().enumerate() {
                println!("--- Display {} ---", i + 1);
                println!("  Name:           {}", info.name);
                println!("  Interface Type: {:?}", info.interface_type);
                println!("  Interface ID:   {}", info.interface_id);
                println!("  Status:         {:?}", info.state);

                if let Some(hash) = info.edid_hash {
                    println!("  EDID Hash:      {:016x}", hash);
                } else {
                    println!("  EDID Hash:      (None or unavailable)");
                }

                if print_edid {
                    #[cfg(feature = "parse-edid")]
                    {
                        if let Some(bytes) = &info.edid_bytes {
                            println!("  EDID Details: {:#?}", edid::parse(bytes));
                        }
                    }
                    #[cfg(not(feature = "parse-edid"))]
                    {
                        println!("  EDID Details: (compiled without 'parse-edid' feature)");
                    }
                }

                // If available, log the preferred/best mode for context
                let mut best_mode_str = "None".to_string();
                if !info.modes.is_empty() {
                    let best = &info.modes[0];
                    best_mode_str =
                        format!("{}x{} @ {}Hz", best.size().0, best.size().1, best.vrefresh());
                }
                println!("  Best Mode:      {}", best_mode_str);
            }
        }
        Err(e) => {
            eprintln!("Failed to get available displays: {:?}", e);
            std::process::exit(1);
        }
    }
}
