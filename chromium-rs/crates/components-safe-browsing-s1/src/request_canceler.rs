// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A request that can be canceled, and an object that cancels it when it is no
//! longer valid.
//!
//! Port of `components/safe_browsing/core/browser/password_protection/request_canceler.h`
//! and `.cc`.
//!
//! The factories `RequestCanceler::CreateRequestCanceler` are not here. They are
//! defined in the content and iOS files, and need `WebContents` and `WebState`.

use std::cell::RefCell;
use std::rc::Weak;

/// `CancelableRequest`: an interface-only request that can be canceled.
pub trait CancelableRequest {
    /// Cancels this request. `timed_out` says whether the cancellation is due
    /// to a timeout.
    fn cancel(&mut self, timed_out: bool);
}

/// `base::WeakPtr<CancelableRequest>`. The request is owned by someone else, so
/// it is held weakly.
pub type WeakCancelableRequest = Weak<RefCell<dyn CancelableRequest>>;

/// `RequestCanceler`: holds a weak reference to a request. The C++ class has a
/// protected constructor and is used as a base class, so its subclasses
/// (defined outside this crate) hold the request through [`RequestCanceler::request`].
pub struct RequestCanceler {
    request: WeakCancelableRequest,
}

impl RequestCanceler {
    /// `RequestCanceler::RequestCanceler(base::WeakPtr<CancelableRequest>)`.
    pub fn new(request: WeakCancelableRequest) -> Self {
        Self { request }
    }

    /// The `request_` member of the C++ class.
    pub fn request(&self) -> &WeakCancelableRequest {
        &self.request
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    struct Recorder {
        canceled_with: Option<bool>,
    }

    impl CancelableRequest for Recorder {
        fn cancel(&mut self, timed_out: bool) {
            self.canceled_with = Some(timed_out);
        }
    }

    #[test]
    fn canceler_holds_weak_request() {
        let concrete = Rc::new(RefCell::new(Recorder {
            canceled_with: None,
        }));
        let request: Rc<RefCell<dyn CancelableRequest>> = concrete.clone();
        let canceler = RequestCanceler::new(Rc::downgrade(&request));
        let upgraded = canceler.request().upgrade();
        assert!(upgraded.is_some());
        if let Some(upgraded) = upgraded {
            upgraded.borrow_mut().cancel(true);
        }
        assert_eq!(concrete.borrow().canceled_with, Some(true));
        drop(request);
        drop(concrete);
        assert!(canceler.request().upgrade().is_none());
    }
}
