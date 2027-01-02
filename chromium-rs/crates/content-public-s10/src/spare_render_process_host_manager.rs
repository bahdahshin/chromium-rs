// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/spare_render_process_host_manager.h`.

use std::rc::Rc;

use chromium_base::time::TimeTicks;
use content_public_s1::child_process_id::ChildProcessId;

/// `content::LastSpareRendererCreationInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LastSpareRendererCreationInfo {
    /// `creation_time`.
    pub creation_time: TimeTicks,
    /// `available_memory_mb`.
    pub available_memory_mb: i32,
}

/// `content::SpareRenderProcessHostManager`. `Get()` is supplied by the embedder.
pub trait SpareRenderProcessHostManager {
    /// `content::RenderProcessHost`.
    type RenderProcessHost: ?Sized;
    /// `content::BrowserContext`.
    type BrowserContext: ?Sized;

    /// `SpareRenderProcessHostManager::Observer`: a `base::CheckedObserver`.
    /// Both methods default to doing nothing, as in C++.
    fn add_observer(
        &self,
        observer: Rc<dyn SpareRenderProcessHostObserver<Self::RenderProcessHost>>,
    );
    /// `RemoveObserver(observer)`.
    fn remove_observer(
        &self,
        observer: &Rc<dyn SpareRenderProcessHostObserver<Self::RenderProcessHost>>,
    );
    /// `GetSpares()`.
    fn get_spares(&self) -> Vec<Rc<Self::RenderProcessHost>>;
    /// `GetSpareIds()`.
    fn get_spare_ids(&self) -> Vec<ChildProcessId>;
    /// `WarmupSpare(browser_context)`.
    fn warmup_spare(
        &self,
        browser_context: &Self::BrowserContext,
    ) -> Option<Rc<Self::RenderProcessHost>>;
    /// `CleanupSparesForTesting()`.
    fn cleanup_spares_for_testing(&self);
    /// `GetLastSpareRendererCreationInfo()`.
    fn get_last_spare_renderer_creation_info(&self) -> Option<LastSpareRendererCreationInfo>;
    /// `SpareRenderProcessHostManager::Get()`: the process-wide instance. The
    /// browser creates it, so the embedder returns it. The C++ function never
    /// returns null.
    fn get() -> Rc<Self>
    where
        Self: Sized;
}

/// `SpareRenderProcessHostManager::Observer`. Each method defaults to doing
/// nothing, as in C++.
pub trait SpareRenderProcessHostObserver<H: ?Sized> {
    /// `OnSpareRenderProcessHostReady(host)`.
    fn on_spare_render_process_host_ready(&self, _host: &H) {}
    /// `OnSpareRenderProcessHostRemoved(host)`.
    fn on_spare_render_process_host_removed(&self, _host: &H) {}
}
