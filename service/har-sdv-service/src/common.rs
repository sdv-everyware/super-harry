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

use futures::executor::block_on;
use grpcio::Server;

// Defines where the GRPC server listens at.
pub const DRIVERUI_RPC_SERVER_PORT: i32 = 7000;
pub const DRIVERUI_RPC_SERVER_HOST: &str = "0.0.0.0";

pub const CAMERA_RPC_SERVER_HOST: &str = "0.0.0.0";
pub const CAMERA_RPC_SERVER_PORT: i32 = 8000;

// Defines where the GRPC proxy connects to.
pub const CAMERA_RPC_CLIENT_ADDRESS: &str = "127.0.0.1:8001";
pub const HAR_DRIVERUI_RPC_CLIENT_ADDRESS: &str = "127.0.0.1:7001";

// Harry's Vehicle Data server.
pub const HAR_VEHICLE_DATA_GRPC: &str = "127.0.0.1:50051";

pub const QNX_VEHICLE_DATA_PORT: &str = "50052";
pub const PRODUCT_HAR_SAFETY_MONITOR_IP: &str = "persist.harplatform.safetymonitor";

/// Initial reconnect backoff duration for gRPC channels in milliseconds.
pub const INITIAL_RECONNECT_BACKOFF_MS: u64 = 10;

/// Maximum reconnect backoff duration for gRPC channels in milliseconds.
pub const MAX_RECONNECT_BACKOFF_MS: u64 = 50;

/// Delay before retrying vehicle data transfer reconnection in milliseconds.
pub const RECONNECT_RETRY_INTERVAL_MS: u64 = 100;

/// Retry delay for SDV middleware subscriber monitoring in milliseconds.
pub const SUBSCRIBER_RETRY_DELAY_MS: u64 = 200;

/// A token for a running server. Dropping this will stop the server.
pub struct GrpcProxyServerToken(pub Server);

impl GrpcProxyServerToken {
    /// Shutdown the server
    pub fn shutdown(&mut self) {
        let _ = block_on(self.0.shutdown());
    }
}

impl Drop for GrpcProxyServerToken {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_constants() {
        assert_eq!(DRIVERUI_RPC_SERVER_PORT, 7000);
        assert_eq!(DRIVERUI_RPC_SERVER_HOST, "0.0.0.0");
        assert_eq!(CAMERA_RPC_SERVER_PORT, 8000);
        assert_eq!(CAMERA_RPC_SERVER_HOST, "0.0.0.0");
    }
}
