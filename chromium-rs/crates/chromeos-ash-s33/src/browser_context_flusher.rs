// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/browser_context_helper/browser_context_flusher.{h,cc}`.
//!
//! [`BrowserContextFlusher`] flushes the files directly under the directory of
//! a browser context, in the background.
//!
//! The C++ class is a process singleton, found with `Get()`, which is null when
//! no instance exists. Here the singleton is a `thread_local!` registry of a
//! weak handle: [`BrowserContextFlusher::new_instance`] registers the instance
//! of the thread, and [`get`] returns it while the owner keeps it. Once the
//! owner drops it, the registry holds nothing, as the C++ destructor clears
//! `instance`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s20::file_flusher::FileFlusher;
use chromium_base::task::TaskQueue;
use content_public_s2::browser_context::BrowserContext;

thread_local! {
    /// The registry of this thread: `BrowserContextFlusher::instance`.
    static INSTANCE: RefCell<Weak<RefCell<BrowserContextFlusher>>> = const { RefCell::new(Weak::new()) };
}

/// `BrowserContextFlusher::Get()`: the instance of this thread, or `None` when
/// there is none.
pub fn get() -> Option<Rc<RefCell<BrowserContextFlusher>>> {
    INSTANCE.with(|registry| registry.borrow().upgrade())
}

/// `BrowserContextFlusher`: manages flushing the files under the directory of
/// a browser context.
#[derive(Default)]
pub struct BrowserContextFlusher {
    /// `flusher_`: made on the first `schedule_flush`, as in C++.
    flusher: Option<FileFlusher>,
}

impl Drop for BrowserContextFlusher {
    /// `~BrowserContextFlusher`: the registry holds a weak handle, so it is
    /// cleared by the drop of the last handle, and the fields drop after it.
    fn drop(&mut self) {}
}

impl BrowserContextFlusher {
    /// The constructor of the C++ class: makes the instance of this thread and
    /// returns its owner's handle. A second instance while one is alive is a
    /// debug check failure, as the C++ `DCHECK(!instance)`.
    pub fn new_instance() -> Rc<RefCell<BrowserContextFlusher>> {
        let instance = Rc::new(RefCell::new(BrowserContextFlusher::default()));
        INSTANCE.with(|registry| {
            debug_assert!(registry.borrow().upgrade().is_none());
            *registry.borrow_mut() = Rc::downgrade(&instance);
        });
        instance
    }

    /// `ScheduleFlush`: flushes the files under the directory of
    /// `browser_context`. The flush runs in a background task queue.
    pub fn schedule_flush<B: BrowserContext + ?Sized>(&mut self, browser_context: &B) {
        let flusher = self
            .flusher
            .get_or_insert_with(|| FileFlusher::new(TaskQueue::default()));
        // Flushes files directly under browser_context's path since these are
        // the critical ones.
        flusher.request_flush(&browser_context.get_path(), false, Box::new(|| {}));
    }
}
