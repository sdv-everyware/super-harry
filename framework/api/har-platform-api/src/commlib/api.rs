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

use crate::commlib::api::SocketClientError::{ChannelClosed, ClientConnectionAborted};
use crate::commlib::responder::ChannelResponder;
use har_types::animation::AnimationName;
use std::sync::mpsc::{RecvError, RecvTimeoutError, SendError};

// TODO b/435757469 this is a temporary solution for compatibility with GoB/Cargo
// We should move away from this at some point
#[cfg(not(soong))]
include!(concat!(env!("OUT_DIR"), "/proto/mod.rs"));

/// The timeout duration in milliseconds for the main heartbeat.
pub const HEARTBEAT_TIMEOUT_MILLIS: u64 = 2000;

/// The timeout duration in milliseconds for the camera heartbeat.
pub const HEARTBEAT_CAMERA_TIMEOUT_MILLIS: u64 = 100;

/// The maximum allowed size in bytes for a protobuf message.
///
/// This was increased to allow large documents to be received.
/// TODO(b/396229429): Remove this when MW Streaming is supported.
pub const MAX_PROTO_SIZE_BYTES: usize = 100_000_000;

/// Represents communication data received from a client, including connection status.
#[derive(Clone, Debug)]
pub struct CommunicationData<T: Clone + Send> {
    /// Indicates if the client is currently considered connected.
    pub connected: bool,
    /// The actual data received from the client, if any.
    pub data: Option<T>,
}

impl<T: Clone + Send> CommunicationData<T> {
    /// Creates a message with a connected:true state.
    pub fn with_data(data: T) -> Self {
        Self { connected: true, data: Some(data) }
    }
}

/// Represents the different types of data that can be received from an Android client.
#[derive(Clone, Debug)]
pub enum AndroidData {
    /// Heartbeat data indicating the client is alive.
    Heartbeat(HeartbeatData),
    /// A request to switch to a different document.
    /// Includes a responder channel to send back a response.
    DocumentSwitch(DocumentSwitch, ChannelResponder<GenericResponse>),
    /// A request to update the current document with new content.
    /// Includes a responder channel to send back a response.
    DocumentUpdate(DocumentUpdate, ChannelResponder<GenericResponse>),
    /// A request to update the design tokens (theme and variable mode).
    DesignTokenUpdate(DesignTokenUpdate),
    /// A request to update the current locale.
    LocaleUpdate(LocaleUpdate),
    /// A request to change a variant of a specific node.
    VariantSwitch(VariantSwitch),
    /// A request to change the configuration (size, dpi) of a container (display/root node).
    ContainerConfigurationChange(ContainerConfigurationChange),
}

/// A generic response type used for acknowledging client requests.
#[derive(Clone, Debug, PartialEq)]
pub enum GenericResponse {
    /// Request was processed successfully.
    Ok,
    /// Request could not be processed.
    ErrorProcessingRequest,
}

/// Data for a heartbeat message.
#[derive(Clone, Debug, PartialEq)]
pub struct HeartbeatData {
    /// The system uptime of the client in milliseconds.
    pub uptime: u128,
    /// The source of the heartbeat (e.g., Android, Instrument Cluster).
    pub source: i32,
}

/// Data for a document switch request.
#[derive(Clone, Debug, PartialEq)]
pub struct DocumentSwitch {
    /// The ID of the document to switch to.
    pub document_id: String,
}

/// Data for a document update request.
#[derive(Clone, Debug, PartialEq)]
pub struct DocumentUpdate {
    /// The ID of the document being updated.
    pub document_id: String,
    /// The serialized bytes of the updated document.
    pub bytes: Vec<u8>,
}

/// Data for a design token update request.
#[derive(Clone, Debug, PartialEq)]
pub struct DesignTokenUpdate {
    /// The name of the theme (or collection) to use.
    pub theme: String,
    /// The variable mode (e.g., Light, Dark).
    pub variable_mode: String,
    /// Color tokens map.
    pub color_tokens: std::collections::HashMap<String, dc_bundle::color::Color>,
}

/// Data for a locale update request.
#[derive(Clone, Debug, PartialEq)]
pub struct LocaleUpdate {
    /// The RFC 4647 styled language tag for the desired locale.
    pub language_tag: String,
}

/// Data for a variant switch request.
#[derive(Clone, Debug, PartialEq)]
pub struct VariantSwitch {
    /// The ID of the node whose variant should be changed.
    pub node_id: String,
    /// The specification of the variant to apply.
    pub variant_spec: String,
    /// The name of the animation to play, if any.
    pub animation_name: Option<AnimationName>,
}

/// Data for a container configuration change.
#[derive(Clone, Debug, PartialEq)]
pub struct ContainerConfigurationChange {
    /// The id of the display that the container is on.
    pub display_id: u32,
    /// The width of the container.
    pub width: u32,
    /// The height of the container.
    pub height: u32,
    /// Dots per inch.
    pub dpi: u32,
}

/// Errors that can occur when communicating with the socket client.
#[derive(Clone, Debug, PartialEq)]
pub enum SocketClientError {
    /// Client aborted before sending all data.
    ClientConnectionAborted(String),
    /// Client violated the protocol
    ProtocolError(String),
    /// The send or receive channel closed, there is no point for further communication.
    ChannelClosed,
}

impl From<protobuf::Error> for SocketClientError {
    fn from(error: protobuf::Error) -> Self {
        SocketClientError::ProtocolError(format!("Protobuf error: {:?}", error))
    }
}

impl From<std::io::Error> for SocketClientError {
    fn from(err: std::io::Error) -> Self {
        ClientConnectionAborted(format!("IO Error: {}", err))
    }
}

impl<T> From<SendError<T>> for SocketClientError {
    fn from(_e: SendError<T>) -> Self {
        ChannelClosed
    }
}

impl From<RecvError> for SocketClientError {
    fn from(err: RecvError) -> Self {
        ClientConnectionAborted(format!("RecvError: {}", err))
    }
}

impl From<RecvTimeoutError> for SocketClientError {
    fn from(value: RecvTimeoutError) -> Self {
        match value {
            RecvTimeoutError::Timeout => ClientConnectionAborted(format!("RecvTimeout: {}", value)),
            RecvTimeoutError::Disconnected => ChannelClosed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_communication_data_with_data() {
        let data = "test";
        let comm_data = CommunicationData::with_data(data);
        assert!(comm_data.connected);
        assert_eq!(comm_data.data, Some("test"));
    }

    #[test]
    fn test_socket_client_error_from_io_error() {
        let io_err = std::io::Error::other("oh no");
        let client_err = SocketClientError::from(io_err);
        match client_err {
            SocketClientError::ClientConnectionAborted(msg) => {
                assert!(msg.contains("oh no"));
            }
            _ => panic!("Expected ClientConnectionAborted"),
        }
    }

    #[test]
    fn test_socket_client_error_from_recv_error() {
        let recv_err = RecvError;
        let client_err = SocketClientError::from(recv_err);
        match client_err {
            SocketClientError::ClientConnectionAborted(msg) => {
                assert!(msg.contains("RecvError"));
            }
            _ => panic!("Expected ClientConnectionAborted"),
        }
    }

    #[test]
    fn test_socket_client_error_from_send_error() {
        let send_err = SendError("fail");
        let client_err = SocketClientError::from(send_err);
        assert_eq!(client_err, SocketClientError::ChannelClosed);
    }
}
