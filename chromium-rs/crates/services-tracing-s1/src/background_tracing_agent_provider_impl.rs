// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `tracing::BackgroundTracingAgentProviderImpl`: creates a background tracing
//! agent for each client that asks for one.
//!
//! The C++ code keeps the agents in a `UniqueReceiverSet`, which owns them. Here
//! the receiver set holds an `Rc` to each agent, so the agent lives as long as its
//! receiver is bound.

use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet};
use chromium_mojom::services::tracing::public::mojom::background_tracing_agent::{
    BackgroundTracingAgent, BackgroundTracingAgentClient, BackgroundTracingAgentProvider,
};

use crate::background_tracing_agent_impl::{BackgroundTracingAgentImpl, BackgroundTracingHost};

/// `tracing::BackgroundTracingAgentProviderImpl`.
pub struct BackgroundTracingAgentProviderImpl {
    host: Rc<dyn BackgroundTracingHost>,
    self_receiver_set: ReceiverSet<dyn BackgroundTracingAgentProvider>,
    agent_receiver_set: ReceiverSet<dyn BackgroundTracingAgent>,
}

impl BackgroundTracingAgentProviderImpl {
    /// `BackgroundTracingAgentProviderImpl::BackgroundTracingAgentProviderImpl`.
    pub fn new(host: Rc<dyn BackgroundTracingHost>) -> Self {
        Self {
            host,
            self_receiver_set: ReceiverSet::default(),
            agent_receiver_set: ReceiverSet::default(),
        }
    }

    /// `BackgroundTracingAgentProviderImpl::AddBinding`: serves the provider on
    /// the receiver. Takes the `Rc` of the provider, as the C++ code takes `this`.
    pub fn add_binding(
        self: &Rc<Self>,
        provider: PendingReceiver<dyn BackgroundTracingAgentProvider>,
    ) {
        let this: Rc<dyn BackgroundTracingAgentProvider> = self.clone();
        self.self_receiver_set.add(this, provider);
    }
}

impl BackgroundTracingAgentProvider for BackgroundTracingAgentProviderImpl {
    /// `BackgroundTracingAgentProviderImpl::Create`: sets the tracing process ID,
    /// and creates an agent for the client.
    fn create(
        &self,
        tracing_process_id: u64,
        client: PendingRemote<dyn BackgroundTracingAgentClient>,
        agent: PendingReceiver<dyn BackgroundTracingAgent>,
    ) {
        self.host.set_tracing_process_id(tracing_process_id);
        let impl_agent: Rc<BackgroundTracingAgentImpl> =
            BackgroundTracingAgentImpl::new(self.host.clone(), client);
        let agent_target: Rc<dyn BackgroundTracingAgent> = impl_agent;
        self.agent_receiver_set.add(agent_target, agent);
    }
}
