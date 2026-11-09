# KTX 2.0 Utility Crate

This crate provides utilities for decoding and encoding Khronos KTX 2.0 texture files.

## Features

*   **Decoding:**
    *   Parses KTX2 headers, including the Level Index.
    *   Parses the Data Format Descriptor (DFD), currently supporting the Basic DFD Block.
    *   Parses Key/Value Data (KVD), attempting to interpret values as UTF-8 strings where possible.
    *   Provides functions to extract image data for individual mip levels.
    *   Handles files with multiple mip levels.
*   **Encoding:**
    *   Encodes uncompressed RGBA8 (sRGB or Linear) image data into a KTX2 file.
    *   Generates the appropriate KTX2 header and Level Index.
    *   Generates a Basic Data Format Descriptor based on encoding parameters.
    *   Supports setting the premultiplied alpha flag in the DFD.
    *   Allows inclusion of custom Key/Value Data.
    *   Handles mipmap level data and correct padding between levels.

## Limitations

*   **Supercompression:** Not currently supported. The `supercompressionScheme` must be 0.
*   **DFD Generation:** Automatic DFD generation in `encode` is currently limited to `R8G8B8A8_SRGB` and `R8G8B8A8_UNORM` `vkFormat`s. Other formats require providing a `dfd_override` in `EncodeParams`.
*   **Complex DFDs:** Decoding is primarily tested with Basic DFD blocks. Other DFD block types are skipped with a warning.
*   **Vulkan Format Support:** Only a few `KtxVulkanFormat` variants are currently defined.

## Usage Examples

### Decoding a KTX2 File

```rust
use ktx_util::{load_and_decode, get_level_image_data};

fn process_ktx(file_path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let file_data = std::fs::read(file_path)?;
    let ktx_info = ktx_util::decode(&file_data)?;

    println!("Decoded KTX2 Header: {:#?}", ktx_info.header);
    println!("Decoded DFD: {:#?}", ktx_info.dfd);
    println!("Decoded KVD: {:#?}", ktx_info.kvd);

    for i in 0..ktx_info.header.level_count {
        let image_data = get_level_image_data(&ktx_info, i, &file_data)?;
        println!("Level {} size: {}", i, image_data.len());
        // ... process image_data ...
    }

    Ok(())
}
```

### Encoding an RGBA Image to KTX2

```rust
use ktx_util::{encode, EncodeParams, KtxError, DfdFlags, TransferFunction, ColorModel, ColorPrimaries};

fn create_ktx(output_path: &str) -> Result<(), KtxError> {
    let width = 64;
    let height = 64;
    let is_srgb = true;
    let premultiplied = true;

    // Example: Create a red image
    let pixel_data_size = (width * height * 4) as usize;
    let mut image_data = vec![0u8; pixel_data_size];
    for i in 0..width * height {
        image_data[i * 4] = 255; // R
        image_data[i * 4 + 3] = 255; // A
    }

    let params = EncodeParams::new_rgba8(width, height, is_srgb, premultiplied);

    let levels_data = vec![image_data.as_slice()];

    let ktx_data = encode(&params, &levels_data)?;
    std::fs::write(output_path, ktx_data)?;
    println!("Wrote KTX2 file to {}", output_path);
    Ok(())
}
```

See the `examples/` directory for more detailed usage, including loading from standard image formats like PNG/JPEG.

License
-------

Copyright 2025 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

     http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
