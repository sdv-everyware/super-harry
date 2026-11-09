# Transfer Localizations

This utility provides tools to convert Android `strings.xml` localization files
into the Protobuf format used by the HAR (High Availability Renderer) framework.

## Overview

The HAR framework uses a compact Protobuf representation for localized resources
to minimize runtime overhead. This crate facilitates the migration of existing
Android translations (specifically from the DriverUI project) into the format
required by HAR applications.

## Binaries

The crate provides two main binaries:

### 1. `transfer-localizations`

A general-purpose command-line tool to convert a single Android XML resource
file to a HAR Protobuf file.

**Usage:** `bash transfer-localizations --input <PATH_TO_STRINGS_XML> --output
<PATH_TO_OUTPUT_PROTOBUF>`

**Arguments:** - `-i`, `--input`: Path to the input Android XML file (e.g.,
`strings.xml`). - `-o`, `--output`: Path to the output Protobuf file (e.g.,
`en.protobuf`).

### 2. `transfer-driverui-locales`

An automated tool designed to bulk-transfer all locales from the DriverUI source
tree to the HAR application's asset directory. It automatically scans Android
resource directories (e.g., `values-fr`, `values-zh-rTW`), parses the locale
qualifiers, and generates corresponding Protobuf files in the target directory.

**Usage:** Run from the root of the repository: `bash cargo run --bin
transfer-driverui-locales`

This tool: 1. Locates the DriverUI resources in
`driverui/driverui/src/main/res`. 2. Scans for `strings.xml` in `values` and
`values-*` directories. 3. Maps Android resource qualifiers to HAR locale
strings (e.g., `fr-rCA` -> `fr-CA`). 4. Outputs the converted Protobuf files to
`assets/common/localization/locales`.

## Supported Android XML Tags

The parser supports the following standard Android resource tags:

-   **`<string>`**: Simple string resources.
-   **`<string-array>`**: Arrays of strings.
-   **`<plurals>`**: Pluralized strings with support for `quantity` attributes
    (`one`, `other`, `zero`, `two`, `few`, `many`).

### Example Input XML

```xml
<resources>
    <string name="app_name">My App</string>
    <string-array name="days">
        <item>Monday</item>
        <item>Tuesday</item>
    </string-array>
    <plurals name="songs">
        <item quantity="one">%d song found.</item>
        <item quantity="other">%d songs found.</item>
    </plurals>
</resources>
```

## Architecture

-   **`implementation::parse_xml`**: Uses `quick-xml` to parse the Android XML
    format into an intermediate `Resources` struct.
-   **`implementation::transfer_localization`**: Orchestrates the reading of XML
    and writing of Protobuf bytes.
-   **`driverui_utils::android_resource_qualifiers`**: Contains regex-based
    logic to parse Android's complex resource qualifier strings into standard
    BCP-47-like locale identifiers.

## License

Copyright 2025 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License"); you may not use
this file except in compliance with the License. You may obtain a copy of the
License at

```
 http://www.apache.org/licenses/LICENSE-2.0
```

Unless required by applicable law or agreed to in writing, software distributed
under the License is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR
CONDITIONS OF ANY KIND, either express or implied. See the License for the
specific language governing permissions and limitations under the License.
