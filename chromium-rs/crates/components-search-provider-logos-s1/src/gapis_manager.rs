// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/gapis/gapis_manager.h` and `.cc`: the singleton that keeps the
//! app token.
//!
//! The C++ singleton is created once for the process and used on one sequence.
//! Here the instance is per thread, in a `thread_local`; [`with_instance`]
//! gives access to it.
//!
//! [`with_instance`]: GapisManager::with_instance

use std::cell::RefCell;

/// `gapis::GapisManager`: manages the obtained app token.
#[derive(Debug, Default)]
pub struct GapisManager {
    app_token: String,
}

thread_local! {
    static INSTANCE: RefCell<GapisManager> = RefCell::new(GapisManager::default());
}

impl GapisManager {
    /// `GapisManager::GetInstance()`: calls `f` with this thread's instance.
    pub fn with_instance<R>(f: impl FnOnce(&mut GapisManager) -> R) -> R {
        INSTANCE.with(|instance| f(&mut instance.borrow_mut()))
    }

    /// `GapisManager::SetAppToken`.
    pub fn set_app_token(&mut self, app_token: &str) {
        self.app_token = app_token.to_string();
    }

    /// `GapisManager::GetAppToken`.
    pub fn app_token(&self) -> String {
        self.app_token.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_token_is_kept() {
        assert_eq!(GapisManager::with_instance(|m| m.app_token()), "");
        GapisManager::with_instance(|m| m.set_app_token("token"));
        assert_eq!(GapisManager::with_instance(|m| m.app_token()), "token");
        GapisManager::with_instance(|m| m.set_app_token(""));
        assert_eq!(GapisManager::with_instance(|m| m.app_token()), "");
    }
}
