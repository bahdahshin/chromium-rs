// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/offscreen/offscreen_document_lifetime_enforcer.h`
//! and `.cc`.
//!
//! The C++ class is an abstract base with one pure virtual method, `IsActive`.
//! The state and the two protected operations are in
//! [`OffscreenDocumentLifetimeEnforcerBase`], which a concrete enforcer holds.
//! The offscreen document is a type parameter `H`, as the C++ host class is
//! not in any crate.

/// The state of an offscreen document lifetime enforcer.
pub struct OffscreenDocumentLifetimeEnforcerBase<'a, H> {
    /// The associated offscreen document. Must outlive this object.
    offscreen_document: &'a H,
    /// The callback to trigger immediate termination of the offscreen document.
    termination_callback: Option<Box<dyn FnOnce()>>,
    /// The callback to notify that the document is no longer active. It may be
    /// called several times, if a document goes from active to inactive and
    /// back to active before being terminated.
    notify_inactive_callback: Box<dyn FnMut()>,
}

/// The interface of a lifetime enforcer: `OffscreenDocumentLifetimeEnforcer`
/// with its pure virtual `IsActive` method.
pub trait OffscreenDocumentLifetimeEnforcer {
    /// Returns true if the offscreen document is currently active for the
    /// designated purpose.
    fn is_active(&self) -> bool;
}

impl<'a, H> OffscreenDocumentLifetimeEnforcerBase<'a, H> {
    /// `OffscreenDocumentLifetimeEnforcer(OffscreenDocumentHost*, ...)`.
    pub fn new(
        offscreen_document: &'a H,
        termination_callback: Box<dyn FnOnce()>,
        notify_inactive_callback: Box<dyn FnMut()>,
    ) -> Self {
        Self {
            offscreen_document,
            termination_callback: Some(termination_callback),
            notify_inactive_callback,
        }
    }

    /// `offscreen_document()`: the associated offscreen document.
    pub fn offscreen_document(&self) -> &'a H {
        self.offscreen_document
    }

    /// `TerminateDocument()`: immediately terminates the offscreen document.
    /// The termination callback runs once.
    ///
    /// # Panics
    ///
    /// Panics if the document was already terminated, as the C++ `DCHECK` and
    /// the run of the null callback do.
    pub fn terminate_document(&mut self) {
        match self.termination_callback.take() {
            Some(callback) => callback(),
            None => unreachable!("TerminateDocument called twice"),
        }
    }

    /// `NotifyInactive()`: notifies the managing system that the document is no
    /// longer considered active for the reason of this enforcer.
    pub fn notify_inactive(&mut self) {
        (self.notify_inactive_callback)();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    struct Host;

    struct Enforcer<'a> {
        base: OffscreenDocumentLifetimeEnforcerBase<'a, Host>,
        active: bool,
    }

    impl OffscreenDocumentLifetimeEnforcer for Enforcer<'_> {
        fn is_active(&self) -> bool {
            self.active
        }
    }

    #[test]
    fn terminate_runs_the_termination_callback_once() {
        let host = Host;
        let terminated = Rc::new(Cell::new(0));
        let t = Rc::clone(&terminated);
        let mut base = OffscreenDocumentLifetimeEnforcerBase::new(
            &host,
            Box::new(move || t.set(t.get() + 1)),
            Box::new(|| {}),
        );
        base.terminate_document();
        assert_eq!(terminated.get(), 1);
    }

    #[test]
    #[should_panic]
    fn terminate_twice_is_not_reached() {
        let host = Host;
        let mut base =
            OffscreenDocumentLifetimeEnforcerBase::new(&host, Box::new(|| {}), Box::new(|| {}));
        base.terminate_document();
        base.terminate_document();
    }

    #[test]
    fn notify_inactive_may_run_many_times() {
        let host = Host;
        let notified = Rc::new(Cell::new(0));
        let n = Rc::clone(&notified);
        let mut base = OffscreenDocumentLifetimeEnforcerBase::new(
            &host,
            Box::new(|| {}),
            Box::new(move || n.set(n.get() + 1)),
        );
        base.notify_inactive();
        base.notify_inactive();
        assert_eq!(notified.get(), 2);
    }

    #[test]
    fn offscreen_document_is_the_host_and_is_active_is_the_trait_method() {
        let host = Host;
        let enforcer = Enforcer {
            base: OffscreenDocumentLifetimeEnforcerBase::new(
                &host,
                Box::new(|| {}),
                Box::new(|| {}),
            ),
            active: true,
        };
        assert!(std::ptr::eq(enforcer.base.offscreen_document(), &host));
        assert!(enforcer.is_active());
    }
}
