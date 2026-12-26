// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/agent_integration_configurator.{h,cc}`.
//!
//! The static functions `IsSupported` and `Create` are missing. On Linux they
//! are defined in `agent_integration_configurator_linux.cc`, which no crate has.

/// `AgentIntegrationConfigurator::IsSupportedCallback`.
pub type IsSupportedCallback = Box<dyn FnOnce(bool)>;

/// `AgentIntegrationConfigurator::IsAgentIntegrationEnabledCallback`.
pub type IsAgentIntegrationEnabledCallback = Box<dyn FnOnce(bool)>;

/// `AgentIntegrationConfigurator::SetAgentIntegrationEnabledCallback`.
pub type SetAgentIntegrationEnabledCallback = Box<dyn FnOnce(bool)>;

/// `AgentIntegrationConfigurator::kBinaryName`.
pub const BINARY_NAME: &str = "chrome-remote-desktop-agent-integration";

/// A helper to query and configure coding agent integration on the host.
///
/// The C++ class has no data members, and its constructor is protected, so
/// implementations are created by their own constructors.
pub trait AgentIntegrationConfigurator {
    /// Runs `callback` with a boolean indicating whether agent integration is
    /// currently enabled.
    ///
    /// `callback` may run after `self` is dropped.
    fn is_agent_integration_enabled(&mut self, callback: IsAgentIntegrationEnabledCallback);

    /// Enables or disables agent integration. Runs `callback` with a boolean
    /// indicating whether the operation succeeded.
    ///
    /// `callback` may run after `self` is dropped.
    fn set_agent_integration_enabled(
        &mut self,
        enabled: bool,
        callback: SetAgentIntegrationEnabledCallback,
    );
}
