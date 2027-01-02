// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/translate/core/browser/ranker_url_fetcher.h` and `.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use url_s2::gurl::GURL;

/// The largest number of requests that one fetcher makes. Requests after this
/// are refused. The value is the `kMaxRetry` of the C++.
const K_MAX_RETRY: i32 = 16;

/// The callback of a request: `(success, body)`. The body is empty if the
/// request did not succeed.
pub type RankerUrlFetcherCallback = Box<dyn FnOnce(bool, Vec<u8>)>;

/// The network side of a request. The production implementation wraps
/// `network::SimpleURLLoader::DownloadToStringOfUnboundedSizeUntilCrashAndDie`
/// with the credentials omitted, as the C++ does.
///
/// `callback` gets `None` if the request failed, and the body otherwise. The
/// body is kept as bytes, since a model is binary data.
pub trait RankerUrlLoaderFactory {
    /// Downloads `url`, and calls `callback` when the download is finished.
    fn download_to_string(&self, url: &GURL, callback: Box<dyn FnOnce(Option<Vec<u8>>)>);
}

/// The state of the last request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// No fetch request was issued.
    Idle,
    /// A fetch request was issued, but not finished yet.
    Requesting,
    /// The last fetch request was finished successfully.
    Completed,
    /// The last fetch request was finished with a failure.
    Failed,
}

/// The state that a download callback needs. It is shared with the callback as a
/// `Weak` reference, so that a callback that outlives the fetcher does nothing.
struct FetcherState {
    url: Option<GURL>,
    state: State,
    callback: Option<RankerUrlFetcherCallback>,
}

/// `translate::RankerURLFetcher`.
pub struct RankerUrlFetcher {
    shared: Rc<RefCell<FetcherState>>,
    retry_count: i32,
}

impl Default for RankerUrlFetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl RankerUrlFetcher {
    /// A fetcher with no request made.
    pub fn new() -> Self {
        Self {
            shared: Rc::new(RefCell::new(FetcherState {
                url: None,
                state: State::Idle,
                callback: None,
            })),
            retry_count: 0,
        }
    }

    /// Requests `url`. `callback` is called when the request is finished, unless
    /// the request could not be made. Returns false if the request was not made:
    /// after `K_MAX_RETRY` requests, or if `url_loader_factory` is `None`.
    pub fn request(
        &mut self,
        url: &GURL,
        callback: RankerUrlFetcherCallback,
        url_loader_factory: Option<&dyn RankerUrlLoaderFactory>,
    ) -> bool {
        assert!(
            self.shared.borrow().state != State::Requesting,
            "a request is already in flight"
        );
        if self.retry_count >= K_MAX_RETRY {
            return false;
        }
        self.retry_count += 1;
        {
            let mut shared = self.shared.borrow_mut();
            shared.state = State::Requesting;
            shared.url = Some(url.clone());
            shared.callback = Some(callback);
        }
        let Some(factory) = url_loader_factory else {
            return false;
        };
        let weak: Weak<RefCell<FetcherState>> = Rc::downgrade(&self.shared);
        factory.download_to_string(
            url,
            Box::new(move |body| {
                if let Some(shared) = weak.upgrade() {
                    on_loader_complete(&shared, body);
                }
            }),
        );
        true
    }
}

/// `RankerURLFetcher::OnSimpleLoaderComplete`.
fn on_loader_complete(shared: &RefCell<FetcherState>, body: Option<Vec<u8>>) {
    let (success, data) = match body {
        Some(data) => (true, data),
        None => (false, Vec::new()),
    };
    let callback = {
        let mut shared = shared.borrow_mut();
        shared.state = if success {
            State::Completed
        } else {
            State::Failed
        };
        shared.callback.take()
    };
    if let Some(callback) = callback {
        callback(success, data);
    }
}
