// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/commerce/core/web_wrapper.{h,cc}`.

use std::rc::{Rc, Weak};

use chromium_base::value::Value;
use services_metrics_s1::ukm_source_id::SourceId;
use url_s2::gurl::GURL;

/// `commerce::WebWrapper`: a wrapper of `WebContents` on desktop and Android, or
/// of `WebState` on iOS.
pub trait WebWrapper {
    /// Returns the URL that is currently displayed for the page.
    fn get_last_committed_url(&self) -> &GURL;

    /// Returns the title of the current page. `std::u16string` is `&[u16]`.
    fn get_title(&mut self) -> &[u16];

    /// Whether the first load after a navigation has completed. This is useful for
    /// deciding whether it is safe to run JavaScript, and whether a navigation was
    /// inside a single-page web app.
    fn is_first_load_for_navigation_finished(&mut self) -> bool;

    /// Whether the content is off the record, or in incognito mode.
    fn is_off_the_record(&mut self) -> bool;

    /// Runs `script` and passes the result to `callback`. The script runs in an
    /// isolated world if possible.
    fn run_javascript(&mut self, script: &[u16], callback: Box<dyn FnOnce(Value)>);

    /// Returns the source ID of the current page.
    fn get_page_ukm_source_id(&mut self) -> SourceId;
}

impl dyn WebWrapper {
    /// `WebWrapper::GetWeakPtr()`: a weak pointer for use in callbacks.
    ///
    /// The wrapper must be in an `Rc`, since a weak pointer needs a shared object.
    /// The C++ `WeakPtrFactory` is invalidated when the object is destroyed, and
    /// the same holds for the `Weak` returned here.
    pub fn get_weak_ptr(this: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(this)
    }
}
