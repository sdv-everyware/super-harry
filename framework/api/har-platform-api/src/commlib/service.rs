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

use crate::commlib::api::SocketClientError;
use crate::commlib::api::{CommunicationData, HEARTBEAT_TIMEOUT_MILLIS};
use crate::vehicle_data::VehicleDataType;
use log::{debug, info, trace};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SendError, Sender};
use std::thread;
use std::thread::JoinHandle;
use std::time::Duration;

/// Errors that can occur in the worker thread.
#[derive(Debug, PartialEq)]
pub enum WorkerError {
    /// The worker thread was aborted.
    Aborted,
    /// An error message from the worker thread.
    Msg(String),
}

impl From<SocketClientError> for WorkerError {
    fn from(_: SocketClientError) -> Self {
        WorkerError::Aborted
    }
}

impl From<std::io::Error> for WorkerError {
    fn from(e: std::io::Error) -> Self {
        WorkerError::Msg(format!("{}", e))
    }
}

/// A Worker to do some stuff and post the results to the channel.
pub trait Worker<T: Send + Clone>: Send {
    /// Does the work and sends the result to the channel.
    // TODO: Return result
    fn work(&self, tx: &Sender<T>) -> Result<(), WorkerError>;
}

/// A simple service that spawns a thread and runs the worker.
pub struct Service<T> {
    result_tx: Sender<T>,
}

// TODO: Use thread pool
/// A simple service that starts a new thread and has an output channel that can receive the results.
impl<T: Send + Clone + 'static> Service<T> {
    /// Spawns a new thread and runs the worker.
    pub fn spawn<W: Worker<T> + 'static>(worker: W, tx: Sender<T>) -> JoinHandle<()> {
        let mut service = Service { result_tx: tx };
        let boxed_worker = Box::new(worker);
        service.run(boxed_worker)
    }

    /// Consumes tx
    fn run(&mut self, worker: Box<dyn Worker<T>>) -> JoinHandle<()> {
        let sender = self.result_tx.clone();

        debug!("Worker spawning thread.");
        thread::spawn(move || match worker.work(&sender) {
            Ok(_) => {
                debug!("Worker thread completed with result: OK(_)");
            }
            Err(e) => {
                debug!("Worker thread completed with error: {:?}", e);
            }
        })
    }
}

/// A worker that monitors the connection state of the commlib.
pub struct ConnectionStateWorker<T: Clone> {
    receiver: Receiver<T>,
    timeout: u64,
}

impl<T: Clone> ConnectionStateWorker<T> {
    /// Creates a new ConnectionStateWorker.
    pub fn new(receiver: Receiver<T>, timeout: Option<u64>) -> Self {
        let timeout = match timeout {
            Some(v) => v,
            None => HEARTBEAT_TIMEOUT_MILLIS,
        };
        ConnectionStateWorker { receiver, timeout }
    }
}

impl<T: Clone + Send> From<SendError<CommunicationData<T>>> for WorkerError {
    fn from(_: SendError<CommunicationData<T>>) -> Self {
        WorkerError::Aborted
    }
}

impl<T: Clone + Send> Worker<CommunicationData<T>> for ConnectionStateWorker<T> {
    fn work(&self, tx: &Sender<CommunicationData<T>>) -> Result<(), WorkerError> {
        // Send initial disconnected state.
        tx.send(CommunicationData { connected: false, data: None })?;

        loop {
            tx.send(
                match self.receiver.recv_timeout(Duration::from_millis(self.timeout)) {
                    Ok(packet) => {
                        trace!("Worker updating connecton state: true.");
                        CommunicationData { connected: true, data: Some(packet) }
                    }
                    Err(RecvTimeoutError::Timeout) => {

                        #[cfg(not(feature = "emulate-driverui-connection"))]
                        {
                            trace!("Worker RecvTimeoutError::Timeout. Sending connected state: false.");
                            CommunicationData { connected: false, data: None }
                        }
                        #[cfg(feature = "emulate-driverui-connection")]
                        {
                            log::warn!("Worker RecvTimeoutError::Timeout. Emulating DriverUI connection state true.");
                            CommunicationData { connected: true, data: None }
                        }

                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        // Receiver channel closed.
                        trace!("Worker RecvTimeoutError::Disconnected. Aborting.");
                        return Err(WorkerError::Aborted);
                    }
                },
            )?;
        }
    }
}

/// A commlib data source
pub trait DataSource<T> {
    // TODO: Rename SocketClientError to ClientError.
    /// Receives data and sends it to the channel.
    fn receive_data(&self, tx: &Sender<T>) -> Result<(), SocketClientError>;
}

impl<T: Send + DataSource<VehicleDataType>> Worker<VehicleDataType> for T {
    fn work(&self, tx: &Sender<VehicleDataType>) -> Result<(), WorkerError> {
        self.receive_data(tx)?;
        info!("Vehicle data source finished.");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::thread;
    use std::time::Duration;

    use crate::commlib::api::{AndroidData, CommunicationData, HEARTBEAT_TIMEOUT_MILLIS};
    use crate::commlib::service::{
        ConnectionStateWorker, DataSource, Service, SocketClientError, Worker, WorkerError,
    };
    use crate::vehicle_data::vehicle_data_new;
    use crate::vehicle_data::VehicleDataType;

    struct MockWorker {
        data_to_send: Vec<i32>,
        should_error: bool,
    }

    impl Worker<i32> for MockWorker {
        fn work(&self, tx: &Sender<i32>) -> Result<(), WorkerError> {
            if self.should_error {
                return Err(WorkerError::Msg("Test error".to_string()));
            }
            for data in &self.data_to_send {
                tx.send(*data).unwrap();
            }
            Ok(())
        }
    }

    #[test]
    fn test_service_spawn() {
        let (tx, rx) = channel();
        let worker = MockWorker { data_to_send: vec![1, 2, 3], should_error: false };
        let handle = Service::spawn(worker, tx);

        let mut received_data = Vec::new();
        for _ in 0..3 {
            received_data.push(rx.recv().unwrap());
        }

        assert_eq!(received_data, vec![1, 2, 3]);
        handle.join().unwrap();
    }

    #[test]
    fn test_service_worker_error() {
        let (tx, rx) = channel();
        let worker = MockWorker { data_to_send: vec![], should_error: true };
        let handle = Service::spawn(worker, tx);

        // The thread should complete without sending data and log an error.
        // We can't directly check the log, but we can ensure no data is sent.
        assert!(rx.try_recv().is_err());
        handle.join().unwrap();
    }

    struct MockDataSource {
        should_error: bool,
    }

    impl DataSource<VehicleDataType> for MockDataSource {
        fn receive_data(&self, tx: &Sender<VehicleDataType>) -> Result<(), SocketClientError> {
            if self.should_error {
                return Err(SocketClientError::ProtocolError(
                    "Error was expected by the test.".to_string(),
                ));
            }
            tx.send(vehicle_data_new("test", 42i32)).unwrap();
            Ok(())
        }
    }

    #[test]
    fn test_data_source_worker_success() {
        let (tx, rx) = channel();
        let data_source = MockDataSource { should_error: false };
        let handle = Service::spawn(data_source, tx);

        let received = rx.recv().unwrap();
        assert_eq!(received.get_name(), "test");
        if let VehicleDataType::I32(data) = received {
            assert_eq!(data.data, 42);
        } else {
            panic!("Incorrect data type received");
        }
        handle.join().unwrap();
    }

    #[test]
    fn test_data_source_worker_error() {
        let (tx, rx) = channel();
        let data_source = MockDataSource { should_error: true };
        let handle = Service::spawn(data_source, tx);

        assert!(rx.try_recv().is_err());
        handle.join().unwrap();
    }

    #[test]
    fn connection_state_worker_detects_timeout() {
        let (raw_tx, raw_rx) = channel();
        let worker = ConnectionStateWorker::new(raw_rx, None);

        let (connection_state_tx, connection_state_rx) = channel();
        Service::spawn(worker, connection_state_tx);
        let initial = connection_state_rx.recv().unwrap();
        assert!(!initial.connected);

        raw_tx.send(1).unwrap();
        let data = connection_state_rx.recv().unwrap();
        assert!(data.connected);
        assert!(data.data.is_some());
        assert_eq!(data.data.unwrap(), 1);

        raw_tx.send(2).unwrap();
        let data = connection_state_rx.recv().unwrap();
        assert!(data.connected);
        assert!(data.data.is_some());
        assert_eq!(data.data.unwrap(), 2);

        thread::sleep(Duration::from_millis(HEARTBEAT_TIMEOUT_MILLIS + 100));
        let data = connection_state_rx.recv().unwrap();
        assert!(!data.connected);
        assert!(data.data.is_none());
    }

    #[test]
    fn connection_state_worker_handles_send_error() {
        let (_raw_tx, raw_rx): (Sender<AndroidData>, Receiver<AndroidData>) = channel();
        let worker = ConnectionStateWorker::new(raw_rx, None);
        let (connection_state_tx, connection_state_rx) = channel();
        // Dropping *all* receivers will also close the Sender.
        drop(connection_state_rx);
        // Worker will try to send an initial state, resulting in a SendError on a closed channel.
        let work_result = worker.work(&connection_state_tx);
        // We expect the SendError converted to WorkerError.
        assert_eq!(work_result.err().unwrap(), WorkerError::Aborted);
    }

    #[test]
    fn connection_state_worker_handles_disconnected_receiver() {
        let (raw_tx, raw_rx) = channel::<CommunicationData<i32>>();
        let worker = ConnectionStateWorker::new(raw_rx, Some(10));
        let (tx, _) = channel();

        // Drop the sender to the raw channel, which will cause the worker's recv to fail.
        drop(raw_tx);

        let result = worker.work(&tx);
        assert_eq!(result, Err(WorkerError::Aborted));
    }
}
