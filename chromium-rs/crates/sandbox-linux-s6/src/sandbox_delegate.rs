// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/policy/sandbox_delegate.h`.
//!
//! The C++ interface has methods for Windows only. They are not in this port,
//! because the Linux side is the one that is ported. The Linux side has
//! [`SandboxDelegate::get_sandbox_type`] only.

use chromium_mojom::sandbox::policy::mojom::sandbox::Sandbox;

/// `policy::SandboxDelegate`: the choice of the sandbox for a process. The
/// implementation is in the browser, and the caller supplies it.
pub trait SandboxDelegate {
    /// `GetSandboxType()`: the sandbox to enforce on the process, or
    /// `Sandbox::kNoSandbox` to run without a sandbox policy.
    fn get_sandbox_type(&mut self) -> Sandbox;
}
