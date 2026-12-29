// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Watches the host configuration file. Ports `remoting/host/config_watcher.h`.

use std::rc::Weak;

/// `ConfigWatcher::Delegate`. The C++ delegate is called from the watcher, so
/// the methods take `&self`: the watcher holds a `Weak` pointer and can only
/// get a shared reference. Implementations use interior mutability.
pub trait ConfigWatcherDelegate {
    /// Called once after the watch starts, and each time the file changes.
    fn on_config_updated(&self, serialized_config: &str);

    /// Called when the watcher has an error.
    fn on_config_watcher_error(&self);
}

/// `ConfigWatcher`. The C++ keeps a raw pointer to the delegate that it does not
/// own, which is a `Weak` here.
pub trait ConfigWatcher {
    fn watch(&mut self, delegate: Weak<dyn ConfigWatcherDelegate>);
}
