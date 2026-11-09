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

use std::sync::mpsc;
use std::sync::mpsc::{Receiver, Sender};
use std::thread;
use std::thread::JoinHandle;

/// API to respond to a request using a channel.
pub trait Responder<ResponseType: Send> {
    /// Sends the response.
    /// - `response`: The response to send.
    /// - `returns`: An empty successful result or the original response object in case of an error.
    fn send(&mut self, response: ResponseType) -> Result<(), ResponseType>;
}

/// An mpsc::channel-based Responder implementation.
#[derive(Clone, Debug)]
pub struct ChannelResponder<ResponseType: Send> {
    tx: Sender<ResponseType>,
}

impl<ResponseType: Send> Responder<ResponseType> for ChannelResponder<ResponseType> {
    fn send(&mut self, response: ResponseType) -> Result<(), ResponseType> {
        self.tx.send(response).map_err(|err| err.0)
    }
}

impl<ResponseType: Send> ChannelResponder<ResponseType> {
    /// Creates a new instance from an MPSC Sender.
    pub fn create_from(tx: Sender<ResponseType>) -> Self {
        Self { tx }
    }

    /// Creates an mpsc::channel-based Responder.
    /// - `returns`: The responder and a receiver to wait for data.
    pub fn create_with_receiver() -> (Self, Receiver<ResponseType>) {
        let (tx, rx) = mpsc::channel();
        let responder = ChannelResponder::create_from(tx);
        (responder, rx)
    }
}

/// Callback trait to handle responses.
pub trait ResponseHandler<ResponseType: Send> {
    /// Handles the response.
    fn handle_response(&self, response: Result<ResponseType, ()>);
}

/// Starts a new thread to wait for a single message on a channel.
/// Delivers results to the given ResponseHandler.
pub struct ResponseMonitorThread<
    ResponseType: Send,
    ResponseHandlerType: ResponseHandler<ResponseType>,
> {
    rx: Receiver<ResponseType>,
    on_err: ResponseHandlerType,
}
impl<
        ResponseType: Send + 'static,
        ResponseHandlerType: 'static + ResponseHandler<ResponseType> + Send,
    > ResponseMonitorThread<ResponseType, ResponseHandlerType>
{
    /// Creates a new instance. Receives a single response for a request then stops.
    pub fn new(rx: Receiver<ResponseType>, on_err: ResponseHandlerType) -> Self {
        Self { rx, on_err }
    }

    /// Spawns the thread and returns the JoinHandle.
    pub fn spawn(self) -> JoinHandle<()> {
        let Self { rx, on_err } = self;
        thread::spawn(move || {
            on_err.handle_response(rx.recv().map_err(|_| ()));
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::TryRecvError;

    #[test]
    fn send_and_receive_response() {
        let (mut responder, rx) = ChannelResponder::create_with_receiver();
        responder.send("Foo").expect("Cannot send message");
        rx.try_recv().expect("Failed to receive response");
    }

    #[test]
    fn receive_no_response() {
        let (_responder, rx): (_, Receiver<String>) = ChannelResponder::create_with_receiver();
        // Not sending any response
        match rx.try_recv() {
            Ok(_) => panic!("Was able to receive a message without sending one."),
            Err(TryRecvError::Disconnected) => {
                panic!("Response channel closed unexpectedly.");
            }
            Err(TryRecvError::Empty) => {
                // Ok.
            }
        }
    }

    #[test]
    fn receive_on_closed_channel() {
        let (responder, rx): (_, Receiver<String>) = ChannelResponder::create_with_receiver();
        // Dropping responder, so send will fail.
        drop(responder);
        // Not sending any response
        match rx.try_recv() {
            Ok(_) => panic!("Was able to receive a message without sending one."),
            Err(TryRecvError::Empty) => {
                panic!("Response channel must be disconnected.");
            }
            Err(TryRecvError::Disconnected) => {
                // Ok.
            }
        }
    }
}
