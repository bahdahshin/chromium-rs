// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/file_url_loader.h`.
//!
//! The file URL loader runs on the network side of Mojo, which is in no slice.
//! Its functions are the trait `FileUrlLoaderService`. The observer is the
//! `mojo::FilteredDataSource::Filter` of the C++ header, with its two methods.

use std::path::PathBuf;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use services_network_s6::resource_request::ResourceRequest;

/// `mojo::FilteredDataSource::Filter`. A filter sees every read, and can change
/// the bytes and the count that were read. It is called from any sequence.
pub trait FilteredDataSourceFilter {
    /// `OnRead`. `bytes_read` is the count that the source read into `buffer`;
    /// a zero count is the end of the file. The filter may change both.
    fn on_read(&mut self, buffer: &mut [u8], bytes_read: &mut usize);

    /// `OnDone`. Called even when opening or reading the file failed.
    fn on_done(&mut self);
}

/// `content::FileURLLoaderObserver`. Both methods have the C++ default body,
/// which does nothing.
pub trait FileUrlLoaderObserver: FilteredDataSourceFilter {
    fn on_start(&mut self) {}

    fn on_seek_complete(&mut self, _result: i64) {}
}

/// The functions of `content/public/browser/file_url_loader.h`.
///
/// The CORS origin access list is the type of the service that implements this
/// trait: the header only takes it as a shared pointer.
pub trait FileUrlLoaderService {
    /// `mojo::SharedCorsOriginAccessList` of the C++ header.
    type CorsOriginAccessList: ?Sized;

    /// `CreateFileURLLoaderBypassingSecurityChecks`. The C++ defaults of
    /// `extra_response_headers` (null) and `profile_path` (empty) are `None` and
    /// an empty path at the call site.
    #[allow(clippy::too_many_arguments)]
    fn create_file_url_loader_bypassing_security_checks(
        &mut self,
        request: &ResourceRequest,
        loader: PendingReceiver<dyn URLLoader>,
        client: PendingRemote<dyn URLLoaderClient>,
        observer: Option<Box<dyn FileUrlLoaderObserver>>,
        allow_directory_listing: bool,
        extra_response_headers: Option<Rc<HttpResponseHeaders>>,
        profile_path: PathBuf,
    );

    /// `CreateFileURLLoaderFactory`.
    fn create_file_url_loader_factory(
        &mut self,
        profile_path: PathBuf,
        shared_cors_origin_access_list: Rc<Self::CorsOriginAccessList>,
    ) -> PendingRemote<dyn URLLoaderFactory>;
}
