// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webapps/isolated_web_apps/download/bundle_downloader.{h,cc}`.
//!
//! The downloader starts a `network::SimpleURLLoader` through a
//! [`SimpleUrlLoaderFactory`]. That factory is the part of the network service
//! that this class calls, and it is supplied by the caller. The retry flags
//! and the `ResourceRequest` are the types of `services_network_s6` and
//! `services_network_s7`.
//!
//! Differences from the C++:
//! - `SimpleURLLoader::NetError()` is read by the downloader when the download
//!   completes, in C++. Here the loader passes the net error to the callback
//!   instead, which gives the same value.
//! - The download callbacks are `Box<dyn FnOnce>`. The loader owns them, so a
//!   download whose downloader was dropped never calls back, as in C++.
//! - The body of `DownloadInitialBytes` is a `Vec<u8>`: a response body is
//!   bytes, and it is not text.
//! - `base::ScopedTempFile` is not in any crate. [`ScopedTempFile`] is the part
//!   of it that this file uses: a file in the temp dir, created with mode 0600
//!   and deleted when it is dropped.
//! - `ScopedTempWebBundleFile::Create` runs on a background thread, as the C++
//!   runs it on the thread pool. Its callback runs on the queue, as
//!   `PostTaskAndReplyWithResult` does.
//! - `ScopedTempWebBundleFile`'s destructor deletes the file on a background
//!   thread, as the C++ posts the deletion to a blocking task.

use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::task::TaskQueue;
use chromium_mojom::services::network::public::mojom::client_security_state::{
    ClientSecurityState, LocalNetworkAccessRequestPolicy,
};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::ip_address_space::IPAddressSpace;
use http_util::byte_range::HttpByteRange;
use net_base_s2::net_error_list::{Error, OK};
use net_http_s1::http_request_headers::RANGE;
use net_log_s1::network_traffic_annotation::{
    complete_network_traffic_annotation, NetworkTrafficAnnotationTag,
    PartialNetworkTrafficAnnotationTag, StringLiteralToHash,
};
use services_network_s6::resource_request::{ResourceRequest, TrustedParams};
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_s2::gurl::GURL;

/// The number of retries of a download (`SetRetryOptions`).
const MAX_RETRIES: i32 = 3;

/// `kMaxInitialBytes`: 8 KiB, which holds the integrity block of any Signed Web
/// Bundle in practice. A bigger one is downloaded whole.
const MAX_INITIAL_BYTES: usize = 8 * 1024;

/// The traffic annotation proto of the request (`R"(...)"` in the C++).
const TRAFFIC_ANNOTATION_PROTO: &str = r#"
    semantics {
      data:
        "This request does not send any user data. Its destination is the URL "
        "of a Signed Web Bundle of an Isolated Web App that is installed for "
        "the user."
      destination: OTHER
      internal {
        contacts {
          owners: "//chrome/browser/web_applications/isolated_web_apps/OWNERS"
        }
      }
      user_data {
        type: NONE
      }
      last_reviewed: "2023-06-01"
    }
    policy {
      cookies_allowed: NO
    }"#;

/// `DownloadCallback`: gets the net error of the download.
pub type DownloadCallback = Box<dyn FnOnce(Error)>;
/// `PartialDownloadCallback`: gets the leading bytes, or `None` on failure.
pub type PartialDownloadCallback = Box<dyn FnOnce(Option<Vec<u8>>)>;

/// The part of `network::SimpleURLLoader` that the downloader calls.
pub trait SimpleUrlLoader {
    /// `SetRetryOptions(max_retries, retry_mode)`.
    fn set_retry_options(&mut self, max_retries: i32, retry_mode: i32);

    /// `SetAllowPartialResults(allow_partial_results)`.
    fn set_allow_partial_results(&mut self, allow_partial_results: bool);

    /// `DownloadToFile(factory, callback, destination)`. The callback gets the
    /// path that was written, or an empty path if the download failed, and the
    /// net error.
    fn download_to_file(&mut self, destination: &Path, callback: Box<dyn FnOnce(PathBuf, Error)>);

    /// `DownloadToString(factory, callback, max_size)`. The callback gets the
    /// body, which is cut to `max_size` bytes if partial results are allowed,
    /// or `None` if the download failed.
    fn download_to_string(&mut self, max_size: usize, callback: Box<dyn FnOnce(Option<Vec<u8>>)>);
}

/// The part of `network::SharedURLLoaderFactory` that the downloader calls: it
/// creates a `SimpleURLLoader` for a request.
pub trait SimpleUrlLoaderFactory {
    /// `SimpleURLLoader::Create(request, annotation)`, with the factory that the
    /// downloads use.
    fn create_loader(
        &self,
        request: ResourceRequest,
        annotation: NetworkTrafficAnnotationTag,
    ) -> Box<dyn SimpleUrlLoader>;
}

/// `base::ScopedTempFile`: a file in the temp dir, created empty with mode
/// 0600, and deleted when it is dropped. No crate has the class.
#[derive(Debug)]
pub struct ScopedTempFile {
    path: PathBuf,
}

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

impl ScopedTempFile {
    /// `Create()`: returns `None` if the file could not be created.
    pub fn create() -> Option<Self> {
        loop {
            let name = format!(
                "iwa-bundle-{}-{}.tmp",
                std::process::id(),
                TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed)
            );
            let path = std::env::temp_dir().join(name);
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&path) {
                Ok(_) => return Some(Self { path }),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(_) => return None,
            }
        }
    }

    /// `path()`.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScopedTempFile {
    fn drop(&mut self) {
        // A file that cannot be removed has nothing more to do here.
        let _ = std::fs::remove_file(&self.path);
    }
}

/// `ScopedTempWebBundleFile`. Its file is deleted when it is dropped.
#[derive(Debug, Default)]
pub struct ScopedTempWebBundleFile {
    file: Option<ScopedTempFile>,
}

impl ScopedTempWebBundleFile {
    /// `Create`: creates the file on a background thread, and gives the result
    /// to `callback` on `queue`. The result is empty if something went wrong.
    pub fn create(
        queue: &TaskQueue,
        callback: impl FnOnce(ScopedTempWebBundleFile) + Send + 'static,
    ) {
        let poster = queue.remote_poster();
        std::thread::spawn(move || {
            let file = Self::new(ScopedTempFile::create());
            // The queue may be gone. Then the callback is dropped, as it is when
            // the C++ reply has no sequence to run on.
            poster.post(move || callback(file));
        });
    }

    /// `ScopedTempWebBundleFile(std::unique_ptr<ScopedTempFile> file = nullptr)`.
    pub fn new(file: Option<ScopedTempFile>) -> Self {
        Self { file }
    }

    /// `operator bool`: whether there is a file.
    pub fn is_set(&self) -> bool {
        self.file.is_some()
    }

    /// `file()`.
    pub fn file(&self) -> Option<&ScopedTempFile> {
        self.file.as_ref()
    }

    /// `path()`.
    ///
    /// # Panics
    ///
    /// Panics if there is no file, as the C++ `CHECK` does.
    pub fn path(&self) -> &Path {
        match &self.file {
            Some(file) => file.path(),
            None => panic!("`path()` must not be called on a nullptr `file_`."),
        }
    }
}

impl Drop for ScopedTempWebBundleFile {
    fn drop(&mut self) {
        // The file is deleted on a background thread, as the C++ posts it to a
        // task that may block.
        if let Some(file) = self.file.take() {
            std::thread::spawn(move || drop(file));
        }
    }
}

/// Helper class to download the Signed Web Bundle of an Isolated Web App.
pub struct IsolatedWebAppDownloader {
    url_loader_factory: Rc<dyn SimpleUrlLoaderFactory>,
    simple_url_loader: Option<Box<dyn SimpleUrlLoader>>,
}

/// `IsolatedWebAppDownloader::Create`.
pub fn create_downloader(
    url_loader_factory: Rc<dyn SimpleUrlLoaderFactory>,
) -> Box<IsolatedWebAppDownloader> {
    Box::new(IsolatedWebAppDownloader::new(url_loader_factory))
}

/// `IsolatedWebAppDownloader::CreateAndStartDownloading`.
pub fn create_and_start_downloading(
    url: GURL,
    destination: PathBuf,
    partial_traffic_annotation: PartialNetworkTrafficAnnotationTag,
    url_loader_factory: Rc<dyn SimpleUrlLoaderFactory>,
    client_security_state_address_space: Option<IPAddressSpace>,
    download_callback: DownloadCallback,
) -> Box<IsolatedWebAppDownloader> {
    let mut downloader = create_downloader(url_loader_factory);
    downloader.download_signed_web_bundle(
        url,
        destination,
        partial_traffic_annotation,
        client_security_state_address_space,
        download_callback,
    );
    downloader
}

/// `GetNetworkTrafficAnnotationTag`.
fn get_network_traffic_annotation_tag(
    partial_traffic_annotation: PartialNetworkTrafficAnnotationTag,
) -> NetworkTrafficAnnotationTag {
    complete_network_traffic_annotation(
        StringLiteralToHash::new("iwa_bundle_downloader"),
        &partial_traffic_annotation,
        TRAFFIC_ANNOTATION_PROTO,
    )
}

/// Sets the `ClientSecurityState` of the request, for Local Network Access
/// checks.
fn set_client_security_state(request: &mut ResourceRequest, address_space: IPAddressSpace) {
    let client_security_state = ClientSecurityState {
        ip_address_space: address_space,
        is_web_secure_context: true,
        local_network_access_request_policy: LocalNetworkAccessRequestPolicy::kBlock,
        ..ClientSecurityState::default()
    };
    let trusted_params = TrustedParams {
        client_security_state: Some(client_security_state),
        ..TrustedParams::default()
    };
    request.trusted_params = Some(trusted_params);
}

impl IsolatedWebAppDownloader {
    /// `IsolatedWebAppDownloader(url_loader_factory)`.
    pub fn new(url_loader_factory: Rc<dyn SimpleUrlLoaderFactory>) -> Self {
        Self {
            url_loader_factory,
            simple_url_loader: None,
        }
    }

    /// `DownloadSignedWebBundle`: downloads the bundle to `destination`.
    ///
    /// `client_security_state_address_space`: if set, the request gets a
    /// `ClientSecurityState` with this address space. `None` (for example in
    /// dev mode) gives no `ClientSecurityState`.
    pub fn download_signed_web_bundle(
        &mut self,
        url: GURL,
        destination: PathBuf,
        partial_traffic_annotation: PartialNetworkTrafficAnnotationTag,
        client_security_state_address_space: Option<IPAddressSpace>,
        download_callback: DownloadCallback,
    ) {
        let traffic_annotation = get_network_traffic_annotation_tag(partial_traffic_annotation);
        let mut request = ResourceRequest {
            url,
            ..ResourceRequest::default()
        };
        // Cookies are not allowed.
        request.credentials_mode = CredentialsMode::kOmit;
        if let Some(address_space) = client_security_state_address_space {
            set_client_security_state(&mut request, address_space);
        }

        let mut loader = self
            .url_loader_factory
            .create_loader(request, traffic_annotation);
        loader.set_retry_options(
            MAX_RETRIES,
            SimpleURLLoader::RETRY_ON_5XX | SimpleURLLoader::RETRY_ON_NETWORK_CHANGE,
        );
        // The previous loader, if any, is dropped here, as in C++.
        let loader = self.simple_url_loader.insert(loader);

        let destination_for_callback = destination.clone();
        loader.download_to_file(
            &destination,
            Box::new(move |actual_destination: PathBuf, net_error: Error| {
                download_callback(on_signed_web_bundle_downloaded(
                    &destination_for_callback,
                    &actual_destination,
                    net_error,
                ));
            }),
        );
    }

    /// `DownloadInitialBytes`: downloads the leading `min(bundle_size, 8 KiB)`
    /// bytes of the bundle.
    ///
    /// `client_security_state_address_space`: as in
    /// [`Self::download_signed_web_bundle`].
    pub fn download_initial_bytes(
        &mut self,
        url: GURL,
        partial_traffic_annotation: PartialNetworkTrafficAnnotationTag,
        client_security_state_address_space: Option<IPAddressSpace>,
        download_callback: PartialDownloadCallback,
    ) {
        let traffic_annotation = get_network_traffic_annotation_tag(partial_traffic_annotation);
        let mut request = ResourceRequest {
            url,
            ..ResourceRequest::default()
        };
        // Cookies are not allowed.
        request.credentials_mode = CredentialsMode::kOmit;
        // `bytes=0-8191`. The range is always valid, so the header is always set.
        let range = HttpByteRange::bounded(0, (MAX_INITIAL_BYTES - 1) as i64);
        if let Some(value) = range.header_value() {
            request.headers.set_header(RANGE, value.as_bytes());
        }
        if let Some(address_space) = client_security_state_address_space {
            set_client_security_state(&mut request, address_space);
        }

        let mut loader = self
            .url_loader_factory
            .create_loader(request, traffic_annotation);
        loader.set_retry_options(
            MAX_RETRIES,
            SimpleURLLoader::RETRY_ON_5XX | SimpleURLLoader::RETRY_ON_NETWORK_CHANGE,
        );
        loader.set_allow_partial_results(true);
        let loader = self.simple_url_loader.insert(loader);
        loader.download_to_string(MAX_INITIAL_BYTES, download_callback);
    }
}

/// `OnSignedWebBundleDownloaded`: the net error of a download, given where the
/// file was written.
///
/// # Panics
///
/// Panics if the file was written somewhere else than to `destination`, or if
/// the download failed without an error, as the C++ `CHECK`s do.
fn on_signed_web_bundle_downloaded(
    destination: &Path,
    actual_destination: &Path,
    net_error: Error,
) -> Error {
    if actual_destination.as_os_str().is_empty() {
        assert_ne!(net_error, OK, "CHECK_NE(net_error, net::OK)");
        return net_error;
    }
    assert_eq!(
        actual_destination, destination,
        "CHECK_EQ(actual_destination, destination)"
    );
    OK
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::sync::{Arc, Mutex};

    use net_base_s2::net_error_list::ERR_FAILED;
    use net_base_s2::net_error_list::ERR_HTTP_RESPONSE_CODE_FAILURE;
    use net_log_s1::network_traffic_annotation::define_partial_network_traffic_annotation;
    use url_parse_s1::gurl;

    /// `PARTIAL_TRAFFIC_ANNOTATION_FOR_TESTS`.
    fn partial_traffic_annotation_for_tests() -> PartialNetworkTrafficAnnotationTag {
        define_partial_network_traffic_annotation(
            StringLiteralToHash::new("test_partial"),
            StringLiteralToHash::new("test"),
            "Partial traffic annotation for unit, browser and other tests",
        )
    }

    /// A registered response: the URL, the status and the body.
    type Response = (Vec<u8>, i32, Vec<u8>);

    /// A slot that a callback fills, and a test reads.
    type Slot<T> = Rc<RefCell<Option<T>>>;

    /// `network::TestURLLoaderFactory`: responses that are registered per URL,
    /// and the requests that have no response. A download with a response
    /// completes on the queue. A download without one stays pending.
    #[derive(Clone)]
    struct FakeLoaderFactory {
        queue: TaskQueue,
        responses: Rc<RefCell<Vec<Response>>>,
        pending: Rc<RefCell<Vec<ResourceRequest>>>,
    }

    impl FakeLoaderFactory {
        fn new(queue: TaskQueue) -> Self {
            Self {
                queue,
                responses: Rc::new(RefCell::new(Vec::new())),
                pending: Rc::new(RefCell::new(Vec::new())),
            }
        }

        /// `AddResponse(url, body, status)`.
        fn add_response(&self, url: &[u8], body: &[u8], status: i32) {
            self.responses
                .borrow_mut()
                .push((url.to_vec(), status, body.to_vec()));
        }

        fn num_pending(&self) -> usize {
            self.pending.borrow().len()
        }

        /// Runs `check` on the request of the pending download `index`.
        fn with_pending_request<R>(
            &self,
            index: usize,
            check: impl FnOnce(&ResourceRequest) -> R,
        ) -> R {
            let pending = self.pending.borrow();
            check(&pending[index])
        }

        /// The response for `url`, as `(status, body)`.
        fn response_for(&self, url: &[u8]) -> Option<(i32, Vec<u8>)> {
            self.responses
                .borrow()
                .iter()
                .find(|(response_url, _, _)| response_url.as_slice() == url)
                .map(|(_, status, body)| (*status, body.clone()))
        }
    }

    impl SimpleUrlLoaderFactory for FakeLoaderFactory {
        fn create_loader(
            &self,
            request: ResourceRequest,
            _annotation: NetworkTrafficAnnotationTag,
        ) -> Box<dyn SimpleUrlLoader> {
            Box::new(FakeLoader {
                factory: self.clone(),
                request: Some(request),
                allow_partial_results: false,
            })
        }
    }

    struct FakeLoader {
        factory: FakeLoaderFactory,
        request: Option<ResourceRequest>,
        allow_partial_results: bool,
    }

    impl FakeLoader {
        /// Starts the download: completes it with the response of the URL, or
        /// keeps the request pending when there is none.
        fn start(&mut self) -> Option<(i32, Vec<u8>)> {
            let request = self.request.take()?;
            let response = self.factory.response_for(request.url.spec());
            if response.is_none() {
                self.factory.pending.borrow_mut().push(request);
            }
            response
        }
    }

    impl SimpleUrlLoader for FakeLoader {
        fn set_retry_options(&mut self, _max_retries: i32, _retry_mode: i32) {}

        fn set_allow_partial_results(&mut self, allow_partial_results: bool) {
            self.allow_partial_results = allow_partial_results;
        }

        fn download_to_file(
            &mut self,
            destination: &Path,
            callback: Box<dyn FnOnce(PathBuf, Error)>,
        ) {
            let Some((status, body)) = self.start() else {
                return;
            };
            let destination = destination.to_path_buf();
            self.factory.queue.post(move || {
                if status >= 400 {
                    callback(PathBuf::new(), ERR_HTTP_RESPONSE_CODE_FAILURE);
                } else if std::fs::write(&destination, &body).is_ok() {
                    callback(destination, OK);
                } else {
                    callback(PathBuf::new(), ERR_FAILED);
                }
            });
        }

        fn download_to_string(
            &mut self,
            max_size: usize,
            callback: Box<dyn FnOnce(Option<Vec<u8>>)>,
        ) {
            let Some((status, body)) = self.start() else {
                return;
            };
            let allow_partial_results = self.allow_partial_results;
            self.factory.queue.post(move || {
                if status >= 400 {
                    callback(None);
                } else if body.len() <= max_size {
                    callback(Some(body));
                } else if allow_partial_results {
                    callback(Some(body[..max_size].to_vec()));
                } else {
                    callback(None);
                }
            });
        }
    }

    /// A directory that is removed when the test ends.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "iwa-bundle-downloader-{name}-{}-{}",
                std::process::id(),
                TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn bundle_path(&self) -> PathBuf {
            self.path.join("bundle.swbn")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn download_url() -> GURL {
        gurl("https://example.com/bundle.swbn")
    }

    /// Runs the queue until the download has completed.
    fn run(queue: &TaskQueue) {
        queue.run_until_idle();
    }

    fn slot<T: 'static>() -> (Slot<T>, Slot<T>) {
        let slot = Rc::new(RefCell::new(None));
        (Rc::clone(&slot), slot)
    }

    #[test]
    fn successful_download() {
        let queue = TaskQueue::default();
        let factory = FakeLoaderFactory::new(queue.clone());
        factory.add_response(download_url().spec(), b"test bundle content", 200);
        let temp_dir = TempDir::new("successful");
        let (result, result_reader) = slot::<Error>();

        let _downloader = create_and_start_downloading(
            download_url(),
            temp_dir.bundle_path(),
            partial_traffic_annotation_for_tests(),
            Rc::new(factory),
            None,
            Box::new(move |net_error| *result.borrow_mut() = Some(net_error)),
        );
        run(&queue);

        assert_eq!(result_reader.borrow_mut().take(), Some(OK));
        assert!(temp_dir.bundle_path().exists());
        let file_contents = std::fs::read(temp_dir.bundle_path()).expect("read bundle");
        assert_eq!(file_contents, b"test bundle content");
    }

    #[test]
    fn failed_download() {
        let queue = TaskQueue::default();
        let factory = FakeLoaderFactory::new(queue.clone());
        factory.add_response(download_url().spec(), b"", 404);
        let temp_dir = TempDir::new("failed");
        let (result, result_reader) = slot::<Error>();

        let _downloader = create_and_start_downloading(
            download_url(),
            temp_dir.bundle_path(),
            partial_traffic_annotation_for_tests(),
            Rc::new(factory),
            None,
            Box::new(move |net_error| *result.borrow_mut() = Some(net_error)),
        );
        run(&queue);

        assert_eq!(
            result_reader.borrow_mut().take(),
            Some(ERR_HTTP_RESPONSE_CODE_FAILURE)
        );
        assert!(!temp_dir.bundle_path().exists());
    }

    #[test]
    fn successful_partial_download_server_ignores_range() {
        let queue = TaskQueue::default();
        let factory = FakeLoaderFactory::new(queue.clone());
        factory.add_response(download_url().spec(), &vec![b'x'; 10 * 1024], 200);
        let (result, result_reader) = slot::<Option<Vec<u8>>>();

        let mut downloader = create_downloader(Rc::new(factory));
        downloader.download_initial_bytes(
            download_url(),
            partial_traffic_annotation_for_tests(),
            None,
            Box::new(move |bytes| *result.borrow_mut() = Some(bytes)),
        );
        run(&queue);

        assert_eq!(
            result_reader.borrow_mut().take(),
            Some(Some(vec![b'x'; 8 * 1024]))
        );
    }

    #[test]
    fn successful_partial_download() {
        let queue = TaskQueue::default();
        let factory = FakeLoaderFactory::new(queue.clone());
        factory.add_response(download_url().spec(), &vec![b'x'; 8 * 1024], 206);
        let (result, result_reader) = slot::<Option<Vec<u8>>>();

        let mut downloader = create_downloader(Rc::new(factory));
        downloader.download_initial_bytes(
            download_url(),
            partial_traffic_annotation_for_tests(),
            None,
            Box::new(move |bytes| *result.borrow_mut() = Some(bytes)),
        );
        run(&queue);

        assert_eq!(
            result_reader.borrow_mut().take(),
            Some(Some(vec![b'x'; 8 * 1024]))
        );
    }

    #[test]
    fn successful_partial_download_of_small_content() {
        let queue = TaskQueue::default();
        let factory = FakeLoaderFactory::new(queue.clone());
        factory.add_response(download_url().spec(), b"cthulhu", 200);
        let (result, result_reader) = slot::<Option<Vec<u8>>>();

        let mut downloader = create_downloader(Rc::new(factory));
        downloader.download_initial_bytes(
            download_url(),
            partial_traffic_annotation_for_tests(),
            None,
            Box::new(move |bytes| *result.borrow_mut() = Some(bytes)),
        );
        run(&queue);

        assert_eq!(
            result_reader.borrow_mut().take(),
            Some(Some(b"cthulhu".to_vec()))
        );
    }

    #[test]
    fn sets_no_client_security_state_when_address_space_omitted() {
        let queue = TaskQueue::default();
        let factory = FakeLoaderFactory::new(queue.clone());
        let mut downloader = create_downloader(Rc::new(factory.clone()));
        downloader.download_signed_web_bundle(
            download_url(),
            TempDir::new("no-state").bundle_path(),
            partial_traffic_annotation_for_tests(),
            None,
            Box::new(|_| {}),
        );
        run(&queue);

        assert_eq!(factory.num_pending(), 1);
        factory.with_pending_request(0, |request| {
            assert!(request
                .trusted_params
                .as_ref()
                .is_none_or(|params| params.client_security_state.is_none()));
        });
    }

    #[test]
    fn sets_client_security_state_from_explicit_address_space() {
        let queue = TaskQueue::default();
        let factory = FakeLoaderFactory::new(queue.clone());
        let mut downloader = create_downloader(Rc::new(factory.clone()));
        downloader.download_signed_web_bundle(
            download_url(),
            TempDir::new("explicit").bundle_path(),
            partial_traffic_annotation_for_tests(),
            Some(IPAddressSpace::kPublic),
            Box::new(|_| {}),
        );
        run(&queue);

        assert_eq!(factory.num_pending(), 1);
        factory.with_pending_request(0, |request| {
            let params = request.trusted_params.as_ref().expect("trusted params");
            let state = params
                .client_security_state
                .as_ref()
                .expect("client security state");
            assert_eq!(state.ip_address_space, IPAddressSpace::kPublic);
            assert!(state.is_web_secure_context);
            assert_eq!(
                state.local_network_access_request_policy,
                LocalNetworkAccessRequestPolicy::kBlock
            );
        });
    }

    #[test]
    fn sets_client_security_state_for_local_address_space() {
        let queue = TaskQueue::default();
        let factory = FakeLoaderFactory::new(queue.clone());
        let mut downloader = create_downloader(Rc::new(factory.clone()));
        downloader.download_signed_web_bundle(
            download_url(),
            TempDir::new("local").bundle_path(),
            partial_traffic_annotation_for_tests(),
            Some(IPAddressSpace::kLocal),
            Box::new(|_| {}),
        );
        run(&queue);

        assert_eq!(factory.num_pending(), 1);
        factory.with_pending_request(0, |request| {
            let params = request.trusted_params.as_ref().expect("trusted params");
            let state = params
                .client_security_state
                .as_ref()
                .expect("client security state");
            assert_eq!(state.ip_address_space, IPAddressSpace::kLocal);
        });
    }

    #[test]
    fn sets_client_security_state_for_loopback_address_space() {
        let queue = TaskQueue::default();
        let factory = FakeLoaderFactory::new(queue.clone());
        let mut downloader = create_downloader(Rc::new(factory.clone()));
        downloader.download_signed_web_bundle(
            download_url(),
            TempDir::new("loopback").bundle_path(),
            partial_traffic_annotation_for_tests(),
            Some(IPAddressSpace::kLoopback),
            Box::new(|_| {}),
        );
        run(&queue);

        assert_eq!(factory.num_pending(), 1);
        factory.with_pending_request(0, |request| {
            let params = request.trusted_params.as_ref().expect("trusted params");
            let state = params
                .client_security_state
                .as_ref()
                .expect("client security state");
            assert_eq!(state.ip_address_space, IPAddressSpace::kLoopback);
        });
    }

    #[test]
    fn scoped_temp_file_is_created_and_deleted() {
        let file = ScopedTempFile::create().expect("created");
        let path = file.path().to_path_buf();
        assert!(path.exists());
        drop(file);
        assert!(!path.exists());
    }

    #[test]
    #[should_panic(expected = "`path()` must not be called on a nullptr `file_`.")]
    fn path_of_empty_temp_file_panics() {
        let file = ScopedTempWebBundleFile::new(None);
        assert!(!file.is_set());
        let _ = file.path();
    }

    #[test]
    fn create_scoped_temp_web_bundle_file_runs_callback_on_queue() {
        let queue = TaskQueue::default();
        // The callback crosses to the queue from a background thread, so its
        // state is shared with `Arc`.
        let result = Arc::new(Mutex::new(None));
        let result_in_callback = Arc::clone(&result);
        ScopedTempWebBundleFile::create(&queue, move |file| {
            *result_in_callback.lock().expect("lock") = Some(file.is_set());
        });
        // The file is made on a background thread, and its reply is a task of
        // the queue.
        assert!(queue.run_until_remote_task(std::time::Duration::from_secs(10)));
        assert_eq!(result.lock().expect("lock").take(), Some(true));
    }
}
