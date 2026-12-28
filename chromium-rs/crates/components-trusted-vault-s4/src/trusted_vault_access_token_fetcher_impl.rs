// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/trusted_vault_access_token_fetcher_impl.{h,cc}`.
//!
//! The fetcher is handed to the callers on other sequences in C++. Here the
//! request runs on the [`TaskQueue`] of the UI thread: `fetch_access_token`
//! posts it to that queue. The callback is posted back to the same UI queue,
//! not to the calling sequence (see [`TrustedVaultAccessTokenFetcherImpl`]).

use chromium_base::task::TaskQueue;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_trusted_vault_s1::trusted_vault_access_token_fetcher::{
    TokenCallback, TrustedVaultAccessTokenFetcher,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;

use crate::trusted_vault_access_token_fetcher_frontend::WeakFrontend;

/// `TrustedVaultAccessTokenFetcherImpl`.
pub struct TrustedVaultAccessTokenFetcherImpl {
    frontend: WeakFrontend,
    ui_thread_task_queue: TaskQueue,
}

impl TrustedVaultAccessTokenFetcherImpl {
    /// The constructor. `ui_thread_task_queue` is the queue that
    /// `SequencedTaskRunner::GetCurrentDefault()` gives in C++.
    pub fn new(frontend: WeakFrontend, ui_thread_task_queue: TaskQueue) -> Self {
        Self {
            frontend,
            ui_thread_task_queue,
        }
    }
}

impl TrustedVaultAccessTokenFetcher for TrustedVaultAccessTokenFetcherImpl {
    type AccessTokenInfo = AccessTokenInfo;

    /// Posts `FetchAccessTokenOnUIThread` to the UI thread. The callback is
    /// posted back to the UI queue, not to the queue that called this method.
    /// The C++ posts it back to the calling sequence, which this port cannot
    /// find, because `TaskQueue` has no current-default queue. If the frontend
    /// is gone, the request is left hanging.
    fn fetch_access_token(
        &mut self,
        account_id: &CoreAccountId,
        callback: TokenCallback<AccessTokenInfo>,
    ) {
        let frontend = self.frontend.clone();
        let account_id = account_id.clone();
        let queue = self.ui_thread_task_queue.clone();
        let posted_callback: TokenCallback<AccessTokenInfo> = Box::new(move |result| {
            let _task = queue.post(move || callback(result));
        });
        let _task = self.ui_thread_task_queue.post(move || {
            frontend.fetch_access_token(&account_id, posted_callback);
        });
    }

    fn clone_fetcher(
        &self,
    ) -> Box<dyn TrustedVaultAccessTokenFetcher<AccessTokenInfo = AccessTokenInfo>> {
        Box::new(Self {
            frontend: self.frontend.clone(),
            ui_thread_task_queue: self.ui_thread_task_queue.clone(),
        })
    }
}
