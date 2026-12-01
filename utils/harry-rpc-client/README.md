# Harry RPC Client

This utility provides a command-line interface for interacting with the
`harry-app` reference implementation over RPC. It can be used to send various
commands and data to the running application for testing and debugging purposes.

## Usage

The client can be run from the command line with various subcommands to control
different aspects of the `harry-app`.

### Examples

To set the gear to "Reverse":

```bash
cargo run --package harry-tonic-server --example harry_rpc_client -- --address http://127.0.0.1:50051 gear R
```

To move the buggy icon by coordinates:

```bash
harry_rpc_client move-buggy --x 100.0 --y 200.0
```

To move the buggy icon to a specific telltale location by name:

```bash
harry_rpc_client move-buggy --name telltale/lowbeam
```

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
