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

use crate::reducer::Actions;
use har_monitoring::har_performance_monitor::HarPerformanceMonitor;
use har_platform_api::commlib::api::{DocumentSwitch, GenericResponse};
use har_platform_api::commlib::responder::{
    ChannelResponder, ResponseHandler, ResponseMonitorThread,
};
use har_platform_api::error::Error;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;

/// Handles the response from loading an initial document (e.g., a splash
/// screen).
///
/// This handler is intended to be used with `ResponseMonitorThread` to manage a
/// two-step document load process (like splash -> main).
///
/// Upon successful completion (`Ok(GenericResponse::Ok)`) of the *initial*
/// load, it sends an `Actions::SwapDocument` request via the provided
/// `actions_tx` to load a *subsequent* document specified by `new_document_id`.
///
/// Error Handling:
/// - If the *initial* load results in an error (`Err(())`) or a non-Ok response
///   (e.g., `Ok(GenericResponse::Error{...})`), it delegates the handling to
///   the provided `error_handler`.
/// - If sending the `Actions::SwapDocument` request for the *subsequent*
///   document fails, it calls `error_handler.handle_response(Err(()))`.
/// - If receiving the response for the *subsequent* document load fails
///   (channel error), it calls `error_handler.handle_response(Err(()))`.
/// - **Note:** If the *subsequent* document load completes but returns a non-Ok
///   response (e.g., `Ok(GenericResponse::Error{...})`), this handler currently
///   only logs the completion and does *not* call the `error_handler`.
pub struct LoadAnotherDocResponseHandler<T: ResponseHandler<GenericResponse>, CustomActionsType> {
    splash_document_id: String,
    new_document_id: String,
    error_handler: T,
    actions_tx: Sender<Actions<CustomActionsType>>,
    performance_monitor: Option<Arc<dyn HarPerformanceMonitor>>,
}

impl<T: ResponseHandler<GenericResponse>, CustomActionsType: Send>
    LoadAnotherDocResponseHandler<T, CustomActionsType>
{
    /// Creates a new `LoadAnotherDocResponseHandler`.
    ///
    /// # Arguments
    ///
    /// * `splash_document_id` - The ID of the initial splash document, used for
    ///   performance monitoring.
    /// * `new_document_id` - The ID of the document to load *after* the initial
    ///   one succeeds.
    /// * `error_handler` - A `ResponseHandler` to delegate to in case of errors
    ///   during the initial load or critical failures during the subsequent
    ///   load initiation.
    /// * `actions_tx` - The sender channel to send the `Actions::SwapDocument`
    ///   action for the next document.
    /// * `performance_monitor` - Optional performance monitor to wait for the
    ///   splash screen's first frame.
    pub fn new(
        splash_document_id: String,
        new_document_id: String,
        error_handler: T,
        actions_tx: Sender<Actions<CustomActionsType>>,
        performance_monitor: Option<Arc<dyn HarPerformanceMonitor>>,
    ) -> Self {
        LoadAnotherDocResponseHandler {
            splash_document_id,
            new_document_id,
            error_handler,
            actions_tx,
            performance_monitor,
        }
    }
}

impl<T: ResponseHandler<GenericResponse>, CustomActionsType: Send + 'static>
    ResponseHandler<GenericResponse> for LoadAnotherDocResponseHandler<T, CustomActionsType>
{
    /// Handles the response from the initial document load monitored by
    /// `ResponseMonitorThread`.
    ///
    /// See the struct-level documentation for `LoadAnotherDocResponseHandler`
    /// for detailed behavior regarding success and error handling paths.
    fn handle_response(&self, response: Result<GenericResponse, ()>) {
        match response {
            Ok(GenericResponse::Ok) => {
                // Initial load succeeded. Block until the first frame of the splash screen has
                // been rendered to ensure it is visible.
                if let Some(monitor) = &self.performance_monitor {
                    log::info!(
                        "Splash document '{}' loaded. Waiting for first frame...",
                        self.splash_document_id
                    );
                    if let Err(e) = monitor.wait_for_first_frame(&self.splash_document_id) {
                        log::warn!("Error waiting for splash first frame: {:?}", e);
                    }
                } else {
                    log::info!(
                        "Splash document loaded. No performance monitor available to wait for \
                         first frame."
                    );
                }

                // try loading the next document.
                let (responder, document_load_response) = ChannelResponder::create_with_receiver();
                // Attempt to send the action to swap to the next document
                if let Err(err) = self.actions_tx.send(Actions::SwapDocument(
                    DocumentSwitch { document_id: self.new_document_id.clone() },
                    responder,
                )) {
                    log::warn!(
                        "Error sending document switch request for '{}' after loading the previous \
                         document. Error: {:?}",
                        self.new_document_id,
                        err
                    );
                    // Delegate to error handler if sending the action fails
                    self.error_handler.handle_response(Err(()));
                    return; // Stop processing here
                }
                log::info!(
                    "Successfully requested loading next document: '{}'",
                    self.new_document_id
                );

                // Wait for the response of the second document load
                match document_load_response.recv() {
                    Ok(second_response) => {
                        // Subsequent load completed. Currently, we just log this.
                        // The error_handler is NOT called here, even if second_response is an
                        // error. Modify here if the error_handler should be
                        // invoked based on second_response.
                        log::info!(
                            "Loading document '{}' completed with response: {:?}",
                            self.new_document_id,
                            second_response
                        );
                    }
                    Err(err) => {
                        // Error receiving the response for the second load (channel disconnected).
                        log::warn!(
                            "Error receiving response for the second document load ('{}'): {:?}",
                            self.new_document_id,
                            err
                        );
                        // Delegate to error handler if receiving the response fails
                        self.error_handler.handle_response(Err(()));
                    }
                }
            }
            // Delegate non-Ok success responses from the *initial* load to the error handler
            Ok(other) => {
                log::warn!(
                    "Initial document load resulted in non-Ok response: {:?}. Delegating to \
                     error handler.",
                    other
                );
                self.error_handler.handle_response(Ok(other));
            }
            // Delegate errors from the *initial* load to the error handler
            Err(err) => {
                log::warn!("Initial document load failed. Delegating to error handler.");
                self.error_handler.handle_response(Err(err));
            }
        }
    }
}

/// Manages the process of loading an optional "splash" document followed by the
/// main application document, or just loading the main application document
/// directly if no splash is provided.
///
/// This struct simplifies the setup for applications that want to show a splash
/// screen before the main UI document loads.
///
/// # Workflow
///
/// 1. Call `load_document_with_splash_screen` to send the initial
///    `Actions::SwapDocument` request (for either the splash or the main
///    document).
/// 2. Call `complete_document_swap` to spawn a background thread that monitors
///    the result of the initial load. If a splash screen was used and it loaded
///    successfully, this thread will then trigger the loading of the main
///    document.
pub struct InitialDocumentManager<
    CustomActionType,
    ErrorHandlerType: ResponseHandler<GenericResponse>,
> {
    /// Optional ID of the initial splash screen document.
    splash_document_id: Option<String>,
    /// The ID of the main document to load *after* the splash screen, if a
    /// splash was provided. If `None`, it means the first document loaded
    /// was the main one.
    document_id: Option<String>,
    /// Handler for errors encountered during document loading. Passed to the
    /// monitor thread.
    error_handler: ErrorHandlerType,
    /// Sender channel for reducer actions. Passed to the monitor thread.
    actions_tx: Sender<Actions<CustomActionType>>,
    /// Receiver for the response of the *first* document load request. Used by
    /// the monitor thread.
    load_response_receiver: Receiver<GenericResponse>,
    /// Optional performance monitor used by the document load handler.
    performance_monitor: Option<Arc<dyn HarPerformanceMonitor>>,
}

impl<
        CustomActionType: Send + 'static,
        ErrorHandlerType: ResponseHandler<GenericResponse> + Send + 'static,
    > InitialDocumentManager<CustomActionType, ErrorHandlerType>
{
    /// Initiates the loading of the first document (splash or main).
    ///
    /// Sends an `Actions::SwapDocument` request for either the
    /// `splash_document_id` (if `Some`) or the `document_id` (if
    /// `splash_document_id` is `None`).
    ///
    /// # Arguments
    ///
    /// * `splash_document_id` - Optional ID of the initial splash screen
    ///   document.
    /// * `document_id` - The ID of the main document to load. This will be
    ///   loaded either immediately (if `splash_document_id` is `None`) or after
    ///   the splash screen succeeds.
    /// * `error_handler` - The handler to use for errors during document
    ///   loading. This will be used by the monitor thread created in
    ///   `complete_document_swap`.
    /// * `actions_tx` - The sender channel for reducer actions.
    /// * `performance_monitor` - Optional performance monitor to wait for the
    ///   splash screen's first frame.
    ///
    /// # Returns
    ///
    /// A `Result` containing the `InitialDocumentManager` instance configured
    /// for the load process on success, or an `Error` if sending the
    /// initial `SwapDocument` action fails.
    pub fn load_document_with_splash_screen(
        splash_document_id: Option<String>,
        document_id: String,
        error_handler: ErrorHandlerType,
        actions_tx: Sender<Actions<CustomActionType>>,
        performance_monitor: Option<Arc<dyn HarPerformanceMonitor>>,
    ) -> Result<Self, Error> {
        let (responder, load_response_receiver) = ChannelResponder::create_with_receiver();

        // Determine which document to load first and which one comes next (if any).
        let (starting_doc, next_doc) = if let Some(splash_id) = &splash_document_id {
            log::info!(
                "Initiating document load with splash: '{}', followed by main: '{}'",
                splash_id,
                document_id
            );
            (splash_id.clone(), Some(document_id)) // Load splash first, main
                                                   // document next.
        } else {
            log::info!("Initiating document load directly with main: '{}'", document_id);
            (document_id, None) // Load main document directly, no next document
                                // in this sequence.
        };

        // Send the action to load the starting document.
        actions_tx
            .send(Actions::SwapDocument(
                DocumentSwitch { document_id: starting_doc.clone() },
                responder,
            ))
            .map_err(|err| {
                Error::Msg(format!(
                    "Cannot send initial load document request for '{}': {:?}",
                    starting_doc, err
                ))
            })?;

        Ok(Self {
            splash_document_id,
            document_id: next_doc,
            error_handler,
            actions_tx,
            load_response_receiver,
            performance_monitor,
        })
    }

    /// Spawns a thread to monitor the first document load and potentially
    /// trigger the second.
    ///
    /// This method consumes the `InitialDocumentManager`. It creates and spawns
    /// a `ResponseMonitorThread` which waits for the result of the first
    /// document load (initiated by `load_document_with_splash_screen`).
    ///
    /// - If a splash screen was used, it will be loaded first. Once it
    ///   succeeds, the main document will be loaded.
    ///
    /// - If no splash screen was used, it will load the main document directly.
    ///
    /// # Returns
    ///
    /// A `JoinHandle` for the spawned monitoring thread. The caller is
    /// responsible for managing this handle if needed (e.g., joining at
    /// shutdown).
    pub fn complete_document_swap(self) -> JoinHandle<()> {
        // Check if there's a second document (the main one) to load after the first
        // (splash).
        if let Some(main_document_id) = self.document_id {
            log::debug!(
                "Spawning monitor thread to handle splash response and trigger main \
                 document ('{}')",
                main_document_id
            );
            // Spawn a monitor that will load the next document upon success of the first.
            ResponseMonitorThread::new(
                self.load_response_receiver,
                LoadAnotherDocResponseHandler::new(
                    self.splash_document_id.unwrap_or_default(),
                    main_document_id,
                    self.error_handler,
                    self.actions_tx.clone(),
                    self.performance_monitor,
                ),
            )
            .spawn()
        } else {
            log::debug!("Spawning monitor thread to handle direct main document load response");
            // No splash screen was used; the first document loaded was the main one.
            // Spawn a monitor that just handles the result of that load using the error
            // handler.
            ResponseMonitorThread::new(self.load_response_receiver, self.error_handler).spawn()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use har_platform_api::commlib::api::GenericResponse;
    use har_platform_api::commlib::responder::{Responder, ResponseHandler};
    use std::sync::mpsc::{channel, Receiver};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    // A simple mock action type for testing
    #[derive(Debug, Clone, PartialEq)]
    enum MockCustomAction {
        #[allow(unused)]
        TestAction,
    }

    // Mock ResponseHandler to track calls
    #[derive(Clone)]
    struct MockErrorHandler {
        calls: Arc<Mutex<Vec<Result<GenericResponse, ()>>>>,
    }

    impl MockErrorHandler {
        fn new() -> Self {
            MockErrorHandler { calls: Arc::new(Mutex::new(Vec::new())) }
        }

        fn get_calls(&self) -> Vec<Result<GenericResponse, ()>> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl ResponseHandler<GenericResponse> for MockErrorHandler {
        fn handle_response(&self, response: Result<GenericResponse, ()>) {
            let mut calls = self.calls.lock().unwrap();
            calls.push(response);
        }
    }

    // Helper to receive an action or timeout
    fn expect_doc_swap_action(
        rx: &Receiver<Actions<MockCustomAction>>,
        expected_doc_id: &str,
    ) -> Option<ChannelResponder<GenericResponse>> {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(Actions::SwapDocument(switch, responder)) => {
                assert_eq!(switch.document_id, expected_doc_id);
                Some(responder)
            }
            Ok(other) => panic!("Expected SwapDocument action, got {:?}", other),
            Err(e) => panic!("Failed to receive action for '{}': {:?}", expected_doc_id, e),
        }
    }

    // --- Tests for LoadAnotherDocResponseHandler ---

    #[test]
    fn load_another_doc_handler_initial_ok_subsequent_ok() {
        let (actions_tx, actions_rx) = channel::<Actions<MockCustomAction>>();
        let mock_error_handler = MockErrorHandler::new();
        let handler = LoadAnotherDocResponseHandler::new(
            "splash_doc".to_string(),
            "next_doc".to_string(),
            mock_error_handler.clone(),
            actions_tx.clone(),
            None,
        );
        // Simulate initial load success
        let _ = thread::spawn(move || {
            handler.handle_response(Ok(GenericResponse::Ok));
        });

        // Check that the SwapDocument action was sent for the next doc
        let mut responder = expect_doc_swap_action(&actions_rx, "next_doc")
            .expect("Should have received SwapDocument action");

        // Simulate the subsequent load succeeding
        responder.send(GenericResponse::Ok).unwrap();
        // Allow time for the recv in the handler to complete
        thread::sleep(Duration::from_millis(50));

        // Assert error handler was NOT called
        assert!(
            mock_error_handler.get_calls().is_empty(),
            "Error handler should not be called on full success"
        );
    }

    #[test]
    fn load_another_doc_handler_initial_ok_subsequent_send_fail() {
        let (actions_tx, actions_rx) = channel::<Actions<MockCustomAction>>();
        let mock_error_handler = MockErrorHandler::new();
        let handler = LoadAnotherDocResponseHandler::new(
            "splash_doc".to_string(),
            "next_doc".to_string(),
            mock_error_handler.clone(),
            actions_tx,
            None,
        );

        // Drop the receiver *before* calling handle_response to cause send failure
        drop(actions_rx);
        // Simulate initial load success
        handler.handle_response(Ok(GenericResponse::Ok));
        // Allow potential background processing
        thread::sleep(Duration::from_millis(50));

        // Assert error handler WAS called with Err because send failed
        assert_eq!(
            mock_error_handler.get_calls(),
            vec![Err(())],
            "Error handler should be called on subsequent send error"
        );
    }

    #[test]
    fn load_another_doc_handler_initial_error() {
        let (actions_tx, _actions_rx) = channel::<Actions<MockCustomAction>>();
        let mock_error_handler = MockErrorHandler::new();
        let handler = LoadAnotherDocResponseHandler::new(
            "splash_doc".to_string(),
            "next_doc".to_string(),
            mock_error_handler.clone(),
            actions_tx,
            None,
        );

        // Simulate initial load failure
        handler.handle_response(Err(()));
        // Assert error handler WAS called with the error
        assert_eq!(mock_error_handler.get_calls(), vec![Err(())]);
    }

    #[test]
    fn load_another_doc_handler_initial_not_ok() {
        let (actions_tx, _actions_rx) = channel::<Actions<MockCustomAction>>();
        let mock_error_handler = MockErrorHandler::new();
        let handler = LoadAnotherDocResponseHandler::new(
            "splash_doc".to_string(),
            "next_doc".to_string(),
            mock_error_handler.clone(),
            actions_tx,
            None,
        );

        // Simulate initial load with non-Ok response
        handler.handle_response(Ok(GenericResponse::ErrorProcessingRequest));
        // Assert error handler WAS called with the non-Ok response
        assert_eq!(
            mock_error_handler.get_calls(),
            vec![Ok(GenericResponse::ErrorProcessingRequest)]
        );
    }

    #[test]
    fn initial_doc_manager_load_without_splash_ok() {
        let (actions_tx, actions_rx) = channel::<Actions<MockCustomAction>>();
        let mock_error_handler = MockErrorHandler::new();
        let main_id = "main_doc".to_string();

        let manager_result = InitialDocumentManager::load_document_with_splash_screen(
            None,
            main_id.clone(),
            mock_error_handler,
            actions_tx,
            None,
        );

        let manager = manager_result.expect("Cannot load document with splash");
        // Check that the SwapDocument action was sent for the *main* doc
        let _responder = expect_doc_swap_action(&actions_rx, &main_id)
            .expect("Should have received SwapDocument action for main doc");

        // Check internal state
        assert_eq!(manager.document_id, None);
        assert!(manager.error_handler.get_calls().is_empty()); // Error handler
                                                               // shouldn't be
                                                               // used yet
    }

    #[test]
    fn initial_doc_manager_load_with_splash_ok() {
        let (actions_tx, actions_rx) = channel::<Actions<MockCustomAction>>();
        let mock_error_handler = MockErrorHandler::new();
        let splash_id = "splash_doc".to_string();
        let main_id = "main_doc".to_string();

        let manager_result = InitialDocumentManager::load_document_with_splash_screen(
            Some(splash_id.clone()),
            main_id.clone(),
            mock_error_handler,
            actions_tx,
            None,
        );

        let manager = manager_result.expect("Cannot load document with splash");
        // Check that the SwapDocument action was sent for the *splash* doc
        let mut responder = expect_doc_swap_action(&actions_rx, &splash_id)
            .expect("Should have received SwapDocument action for splash doc");
        responder.send(GenericResponse::Ok).expect("Cannot send response for splash doc");

        // Request the manager to complete the swap. This waits for the splash doc to
        // load (receive ok from above). This should trigger the main doc load
        let manager_thread = manager.complete_document_swap();
        // Check that the SwapDocument action was sent for the *main* doc
        let mut responder = expect_doc_swap_action(&actions_rx, &main_id)
            .expect("Should have received SwapDocument action for main doc");
        responder.send(GenericResponse::Ok).expect("Cannot send response for main doc");

        manager_thread.join().expect("Manager thread panicked")
    }
}
