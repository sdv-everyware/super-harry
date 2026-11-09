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

//! Async extensions to service bundles.

use async_trait::async_trait;
use log::debug;
use log::warn;
use sdv::comms::id::ServiceFqin;
use sdv::comms::ContextRef;
use sdv::lifecycle::service_bundle::ServiceBundle;
use sdv::mw::Communicate;
use sdv::mw::SdvComms;
use sdv::status::SdvStatus;
use std::marker::PhantomData;
use std::marker::Sync;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// A generic service bundle implementation that launches the
/// AsyncServiceBundleLauncher.
pub struct AsyncServiceBundle<T: AsyncServiceBundleLauncher + Sync + Send> {
    // Entry point for comm stack APIs.
    comms: Arc<dyn Communicate>,
    self_fqin: ServiceFqin,
    // Used to shutdown a runtime after on_stop request
    cancellation_token: Option<CancellationToken>,
    _async_service_bundle_marker: PhantomData<T>,
}

/// A service bundle that runs in an async context.
#[async_trait]
pub trait AsyncServiceBundleLauncher {
    /// Called before launch.
    fn new(comms: Arc<dyn Communicate>) -> Self;

    /// Launches the bundle, which should only return once it is not expected to any more work.
    /// The cancellation token can be used to stop execution of the bundle.
    // Note: consuming self. This can be handy at implementing sync+sync for this trait,
    // because this instance will not be used by anything else.
    async fn launch(self, cancellation_token: CancellationToken) -> Result<(), SdvStatus>;
}

impl<T: AsyncServiceBundleLauncher + Sync + Send + 'static> ServiceBundle
    for AsyncServiceBundle<T>
{
    fn new(context: ContextRef) -> Self {
        let self_fqin = context.get_self_fqin();
        debug!("Creating {self_fqin}.");
        let comms = Arc::new(SdvComms { context });
        AsyncServiceBundle {
            comms,
            self_fqin,
            cancellation_token: None,
            _async_service_bundle_marker: Default::default(),
        }
    }

    /// Called when the service bundle is started by the system.
    fn on_start(&mut self) {
        debug!("Starting {}.", &self.self_fqin);
        // Spawn new execution thread to avoid blocking the `on_start` method.
        // New thread creates tokio runtime and launches the async service bundle implementation.
        self.spawn_execution_thread().expect("Cannot start service bundle");
    }
    /// Called when the service bundle is stopped by the system in preparation
    /// for shutdown or suspend to RAM/Disc.
    fn on_stop(&mut self) {
        debug!("Stopping {}.", &self.self_fqin);
        // Trigger cancellation token to exit Tokio runtime execution and drop it
        if let Some(cancellation_token) = self.cancellation_token.as_mut() {
            cancellation_token.cancel();
            self.cancellation_token = None;
        } else {
            warn!("Cancellation token must have been created on_start");
        }
    }
}

impl<T: AsyncServiceBundleLauncher + Sync + Send + 'static> AsyncServiceBundle<T> {
    /// Spawns the thread hosting the async runtime.
    fn spawn_execution_thread(&mut self) -> Result<(), String> {
        if self.cancellation_token.is_some() {
            warn!("Cancellation token already exists.");
        }
        let async_service_bundle = T::new(self.comms.clone());
        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());
        let Ok(runtime) =
            tokio::runtime::Builder::new_current_thread().enable_time().enable_io().build()
        else {
            return Err("Failed to start the tokio runtime!".to_string());
        };
        let service_sqin = self.self_fqin.clone();
        let _ = std::thread::spawn(move || {
            // Due to async nature of MW/Comms APIs we have
            // to execute a service bundle inside a runtime (Tokio).
            runtime.block_on(async move {
                debug!("Starting {} execution loop", &service_sqin);
                // Launch the async bundle launcher.
                let res = tokio::select! {
                    res = async_service_bundle.launch(cancellation_token.clone()) => res,
                    () = cancellation_token.cancelled() => {
                        Err(sdv::status::SdvStatus::new(sdv::status::SdvStatusCode::Cancelled))
                    }
                };
                debug!("Stopped {} execution loop with result: {res:?}.", &service_sqin);
            });
            // Runtime is dropped, stopped.
        });
        Ok(())
    }

    #[cfg(test)]
    pub fn new_test(comms: Arc<dyn Communicate>, self_fqin: ServiceFqin) -> Self {
        AsyncServiceBundle {
            comms,
            self_fqin,
            cancellation_token: None,
            _async_service_bundle_marker: Default::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    #[allow(dead_code)]
    struct MockCommunicate;
    #[async_trait]
    impl sdv::mw::Communicate for MockCommunicate {
        async fn create_publish(
            &self,
            _attributes: &sdv::mw::PublisherAttributes,
        ) -> sdv::status::SdvResult<Box<dyn sdv::mw::Publish>> {
            todo!()
        }
        async fn find_publication(
            &self,
            _query: &sdv::mw::UnitQuery,
        ) -> sdv::status::SdvResult<Arc<dyn sdv::mw::Publication>> {
            todo!()
        }
        async fn subscribe_by_type(
            &self,
            _type_name: &sdv::mw::TypeName,
            _options: &sdv::mw::SubscribeOptions,
        ) -> sdv::status::SdvResult<Box<dyn sdv::mw::Subscribe>> {
            todo!()
        }
        async fn observe_by_type(
            &self,
            _type_name: &sdv::mw::TypeName,
            _options: &sdv::mw::SubscribeOptions,
        ) -> sdv::status::SdvResult<sdv::mw::ByteBuffersStream> {
            todo!()
        }
        async fn create_subscribe_handle(
            &self,
            _type_name: &sdv::mw::TypeName,
            _topic_name: &str,
            _options: &sdv::mw::SubscribeOptions,
        ) -> sdv::status::SdvResult<Box<dyn sdv::mw::Subscribe>> {
            todo!()
        }
        async fn create_message_stream(
            &self,
            _type_name: &sdv::mw::TypeName,
            _topic_name: &str,
            _options: &sdv::mw::SubscribeOptions,
        ) -> sdv::status::SdvResult<sdv::mw::ByteBuffersStream> {
            todo!()
        }
        async fn create_history_handle(
            &self,
            _type_name: &sdv::mw::TypeName,
            _topic_name: &str,
            _options: &sdv::mw::SubscribeOptions,
        ) -> sdv::status::SdvResult<Box<dyn sdv::mw::ReadHistory>> {
            todo!()
        }
        async fn create_instant_reader_handle(
            &self,
            _type_name: &sdv::mw::TypeName,
            _topic_name: &str,
        ) -> sdv::status::SdvResult<Box<dyn sdv::mw::InstantRead>> {
            todo!()
        }
        async fn create_server_transport(
            &self,
            _attributes: &sdv::mw::ServerAttributes,
            _method_map: std::collections::HashMap<String, sdv::comms::rpc::UnaryRpcMethod>,
        ) -> sdv::status::SdvResult<Box<dyn sdv::mw::ServerTransport>> {
            todo!()
        }
        async fn create_server_transport_all_methods(
            &self,
            _attributes: &sdv::mw::ServerAttributes,
            _method_map: std::collections::HashMap<String, sdv::comms::rpc::RpcMethod>,
        ) -> sdv::status::SdvResult<Box<dyn sdv::mw::ServerTransport>> {
            todo!()
        }
        async fn create_client_transport(
            &self,
            _attributes: &sdv::mw::ClientAttributes,
        ) -> sdv::status::SdvResult<Box<dyn sdv::mw::ClientTransport>> {
            todo!()
        }
        async fn create_client_transport_for_channel(
            &self,
            _type_name: &sdv::mw::TypeName,
            _channel: &str,
            _options: &sdv::mw::ClientOptions,
        ) -> sdv::status::SdvResult<Box<dyn sdv::mw::ClientTransport>> {
            todo!()
        }
        async fn create_registration_event_stream(
            &self,
            _query: &sdv::mw::UnitQuery,
        ) -> sdv::status::SdvResult<
            std::pin::Pin<
                Box<dyn futures::stream::Stream<Item = sdv::mw::Availability> + Send + 'static>,
            >,
        > {
            todo!()
        }
    }

    #[allow(dead_code)]
    struct MockLauncher {
        _comms: Arc<dyn sdv::mw::Communicate>,
    }

    #[allow(dead_code)]
    static LAUNCHED: AtomicBool = AtomicBool::new(false);

    #[async_trait]
    impl AsyncServiceBundleLauncher for MockLauncher {
        fn new(comms: Arc<dyn sdv::mw::Communicate>) -> Self {
            Self { _comms: comms }
        }
        async fn launch(self, cancellation_token: CancellationToken) -> Result<(), SdvStatus> {
            LAUNCHED.store(true, Ordering::SeqCst);
            cancellation_token.cancelled().await;
            Ok(())
        }
    }
}
