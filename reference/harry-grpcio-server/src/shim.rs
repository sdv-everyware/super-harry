/*
 * Copyright (C) 2026 The Android Open Source Project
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

//! Dynamic loader shim for the gRPC server backend.
//!
//! Provides a lightweight `HarGrpcioServer` implementation of `DataService` that dynamically
//! loads `libharry_grpcio_server_plugin.so` at runtime to eliminate early-init static linkage.

use harry_control_api::server::DataService;
use harry_control_api::server::ServiceToken;
use harry_control_api::DataCallback;
use std::net::SocketAddr;
use std::sync::Arc;

/// Dynamic loader shim for `HarGrpcioServer`.
pub struct HarGrpcioServer {
    listening_ports: Vec<SocketAddr>,
}

impl HarGrpcioServer {
    /// Creates a new `HarGrpcioServer` dynamic loader shim.
    pub fn new(listening_ports: Vec<SocketAddr>) -> Result<Self, String> {
        Ok(Self { listening_ports })
    }
}

impl<DataCallbackType: DataCallback + Send + Sync + 'static> DataService<DataCallbackType>
    for HarGrpcioServer
{
    /// Starts the gRPC server by dynamically loading the server plugin shared library.
    fn start(self, callback: DataCallbackType) -> Result<Box<dyn ServiceToken>, String> {
        let candidate_paths = [
            "libharry_grpcio_server_plugin.so",
            "/apex/com.google.sdv.display_safety.har/lib64/libharry_grpcio_server_plugin.so",
            "/product/lib64/libharry_grpcio_server_plugin.so",
        ];

        let callback_arc: Arc<dyn DataCallback + Send + Sync> = Arc::new(callback);

        type StartPluginFn = fn(
            Vec<SocketAddr>,
            Arc<dyn DataCallback + Send + Sync>,
        ) -> Result<Box<dyn ServiceToken>, String>;

        for path in candidate_paths {
            log::info!("Attempting to load gRPC server plugin from: {}", path);

            // SAFETY: `path` points to a platform library located on a read-only, dm-verity
            // verified system/product partition built as part of the platform image.
            let lib = match unsafe { libloading::Library::new(path) } {
                Ok(lib) => lib,
                Err(e) => {
                    log::error!("Failed to dlopen {}: {:?}", path, e);
                    continue;
                }
            };

            // SAFETY: `start_grpc_plugin_entry` is defined in `libharry_grpcio_server_plugin`
            // within the same platform build using the identical Rust toolchain and target flags,
            // implementing the exact function signature and types from `harry_control_api`.
            let start_fn = match unsafe { lib.get::<StartPluginFn>(b"start_grpc_plugin_entry\0") } {
                Ok(sym) => *sym,
                Err(e) => {
                    log::error!("Failed to find symbol in {}: {:?}", path, e);
                    continue;
                }
            };

            match start_fn(self.listening_ports, callback_arc.clone()) {
                Ok(token) => {
                    log::info!("gRPC server plugin successfully started from {}", path);
                    std::mem::forget(lib);
                    return Ok(token);
                }
                Err(e) => {
                    log::error!("gRPC server plugin at {} failed to start: {}", path, e);
                    return Err(e);
                }
            }
        }

        Err("Failed to load libharry_grpcio_server_plugin.so from candidate paths".to_string())
    }
}
