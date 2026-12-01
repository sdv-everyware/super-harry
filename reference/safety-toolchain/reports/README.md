# Human Readable Report Generator (HRRG)

This crate provides the command-line tool `human_readable_report_generator`
(aliased as `hrrg` in the codebase). It processes output from the design
compiler (figma/DesignCompose assets and screenshots) and compiles a structured
safety compliance report.

The report serves as a human-readable, visual validation ledger showing each
active safety telltale positioned against the cockpit background so safety
engineers can verify absolute visibility, correct placement, and lack of
obstruction.

--------------------------------------------------------------------------------

## 🚀 Dual-Mode Operation & Output Formats

The tool supports two distinct compilation and output modes depending on the
environment target:

### 1. Platform Build Mode (Soong Compiler - Android Standard)

*   **Compilation**: Build via Android Platform Soong:

    ```bash
    m human_readable_report_generator
    ```

*   **Output**: Generates a clean, portable Markdown report named
    **`compiler_inspection_output.md`**.

*   **Design Rationale**: Zero external third-party crate footprint. By
    detecting the standard `soong` configuration flag, it bypasses heavy
    markdown parsing crates (like `comrak`) and system logging overrides (like
    `simple_logger` and `log_panics`) to remain lightweight and compile
    seamlessly inside AOSP.

### 2. Standalone Developer Mode (Cargo Compiler)

*   **Compilation**: Build locally via Cargo:

    ```bash
    cargo build --release --bin human-readable-report-generator
    ```

*   **Output**: Generates a styled, static HTML report named
    **`compiler_inspection_output.html`** complete with table borders and style
    guide headers.

--------------------------------------------------------------------------------

## 🔍 Screenshot Resolution Priority

To guarantee that safety engineers get the full background context rather than
isolated icons, the copier applies a strict priority fallback logic:

1.  **Full Screen-Context Capture (Priority)**: Looks first for
    `<element_name>-screenshot.png` (the full contextual frame).
2.  **Cutout Fallback**: Falls back to the isolated icon `<element_name>.png`
    only if the full screen capture is omitted (e.g., inside LFS checked-in
    prebuilts to save repository storage space).

--------------------------------------------------------------------------------

## 🏃 Usage & Execution

### Android Platform Execution

Run the Soong-compiled host binary directly:

```bash
./out/host/linux-x86/bin/human_readable_report_generator -d /path/to/artifacts -o /tmp/hrr_output
```

### Local Cargo Execution

```bash
cargo run --bin human-readable-report-generator -- -d /path/to/artifacts -o /tmp/hrr_output
```

#### CLI Arguments:

*   **`-d, --data-folder <PATH>`**: Root folder containing the subdirectories
    with `data.json` and screenshot assets.
*   **`-o, --output-path <PATH>`**: Directory where the visual report and copied
    image assets will be compiled.

--------------------------------------------------------------------------------

## ⚖️ License

Copyright (C) 2026 The Android Open Source Project. Licensed under the Apache
License, Version 2.0.
