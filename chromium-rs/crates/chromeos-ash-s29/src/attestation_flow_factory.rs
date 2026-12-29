// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/attestation/attestation_flow_factory.{h,cc}`:
//! a factory that creates the default attestation flow, which is tried first,
//! and the fallback flow.

use crate::attestation_flow::{AttestationFlow, AttestationFlowLegacy, FlowEnv, ServerProxy};
use crate::attestation_flow_integrated::AttestationFlowIntegrated;

/// `AttestationFlowFactory`. The default flow is an
/// [`AttestationFlowIntegrated`], created on the first [`get_default`] call. The
/// fallback is an [`AttestationFlowLegacy`], created on the first
/// [`get_fallback`] call, and it takes the server proxy.
///
/// [`get_default`]: AttestationFlowFactory::get_default
/// [`get_fallback`]: AttestationFlowFactory::get_fallback
pub struct AttestationFlowFactory {
    env: FlowEnv,
    server_switch_value: String,
    server_proxy: Option<Box<dyn ServerProxy>>,
    default_attestation_flow: Option<AttestationFlowIntegrated>,
    fallback_attestation_flow: Option<AttestationFlowLegacy>,
}

impl AttestationFlowFactory {
    /// `AttestationFlowFactory()`. `server_switch_value` is the value of the
    /// `attestation-server` switch, which the default flow reads when it is
    /// created.
    pub fn new(env: FlowEnv, server_switch_value: &str) -> Self {
        Self {
            env,
            server_switch_value: server_switch_value.to_owned(),
            server_proxy: None,
            default_attestation_flow: None,
            fallback_attestation_flow: None,
        }
    }

    /// `Initialize`: the step before [`get_default`](Self::get_default) and
    /// [`get_fallback`](Self::get_fallback). The C++ `DCHECK`s that the proxy
    /// is set and that it was not set before; here the second rule is
    /// `debug_assert`, and the proxy is kept only until the fallback takes it.
    pub fn initialize(&mut self, server_proxy: Box<dyn ServerProxy>) {
        debug_assert!(self.server_proxy.is_none());
        self.server_proxy = Some(server_proxy);
    }

    /// `GetDefault`: the default attestation flow.
    pub fn get_default(&mut self) -> &dyn AttestationFlow {
        let flow = self.default_attestation_flow.get_or_insert_with(|| {
            AttestationFlowIntegrated::new(self.env.clone(), &self.server_switch_value)
        });
        flow
    }

    /// `GetFallback`: the attestation flow used as a fallback solution. It takes
    /// the server proxy that [`initialize`](Self::initialize) received, so this
    /// returns `None` when no proxy was given and no fallback was created yet.
    /// The C++ `DCHECK`s the proxy in that case.
    pub fn get_fallback(&mut self) -> Option<&dyn AttestationFlow> {
        if self.fallback_attestation_flow.is_none() {
            let proxy = self.server_proxy.take()?;
            self.fallback_attestation_flow =
                Some(AttestationFlowLegacy::new(self.env.clone(), proxy));
        }
        self.fallback_attestation_flow
            .as_ref()
            .map(|flow| flow as &dyn AttestationFlow)
    }
}
