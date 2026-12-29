// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/on_task/on_task_extensions_manager.h`.
//!
//! This file is an interface only. The implementation is not in this crate.

/// `ash::boca::OnTaskExtensionsManager`.
pub trait OnTaskExtensionsManager {
    /// `DisableExtensions`: disables extensions for OnTask. Mainly used to
    /// disable user-installed extensions for the locked setting.
    fn disable_extensions(&mut self);

    /// `ReEnableExtensions`: re-enables the extensions that
    /// `disable_extensions` disabled.
    fn re_enable_extensions(&mut self);
}
