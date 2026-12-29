// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/browser_task_traits.h`.
//!
//! `base::TaskPriority` is not in `chromium-base`, so the three values that
//! `BrowserTaskTraits` takes are defined here.

/// `base::TaskPriority`. Only the values that `BrowserTaskTraits` takes are
/// here: `BEST_EFFORT` (the lowest), `USER_VISIBLE` and `USER_BLOCKING`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TaskPriority {
    BestEffort,
    UserVisible,
    UserBlocking,
}

/// `content::BrowserTaskType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BrowserTaskType {
    /// A catch all for tasks that don't fit the types below.
    Default,
    /// A subset of tasks related to user input.
    UserInput,
    /// Tasks processing navigation network request's response from the network
    /// service.
    NavigationNetworkResponse,
    /// Tasks processing primary main frame navigation network request's response
    /// from the network service.
    MainFrameNavigationNetworkResponse,
    /// Tasks processing ServiceWorker's storage control's response.
    ServiceWorkerStorageControlResponse,
    /// Task continuing navigation asynchronously after determining that no
    /// before unload handlers are registered in the unloading render.
    BeforeUnloadBrowserResponse,
    /// Tasks run by UI thread proxies of a main frame document's subresource
    /// URLLoaderFactory.
    SubresourceLoaderProxy,
    /// A subset of tasks that are critical for startup performance.
    Startup,
}

/// `content::BrowserTaskTraits`. The default is `BrowserTaskType::Default` at
/// `TaskPriority::UserBlocking`, as in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrowserTaskTraits {
    task_type: BrowserTaskType,
    priority: TaskPriority,
}

impl BrowserTaskTraits {
    /// `BrowserTaskTraits(...)`: the task type and the priority. C++ takes
    /// them as any order of trait arguments, with defaults for the missing
    /// ones; here both are given.
    pub const fn new(task_type: BrowserTaskType, priority: TaskPriority) -> Self {
        BrowserTaskTraits {
            task_type,
            priority,
        }
    }

    /// `task_type()`.
    pub const fn task_type(&self) -> BrowserTaskType {
        self.task_type
    }

    /// `priority()`.
    pub const fn priority(&self) -> TaskPriority {
        self.priority
    }
}

impl Default for BrowserTaskTraits {
    fn default() -> Self {
        Self::new(BrowserTaskType::Default, TaskPriority::UserBlocking)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_traits() {
        let traits = BrowserTaskTraits::default();
        assert_eq!(traits.task_type(), BrowserTaskType::Default);
        assert_eq!(traits.priority(), TaskPriority::UserBlocking);
    }
}
