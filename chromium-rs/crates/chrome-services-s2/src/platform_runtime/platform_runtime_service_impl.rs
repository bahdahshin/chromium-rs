// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/platform_runtime/platform_runtime_service_impl.{h,cc}`.
//!
//! The service loads one native library and forwards request headers to its
//! `ProcessRequestHeaders` function. Loading a library is done by a
//! [`NativeLibraryLoader`] that the caller supplies, and the library's function
//! is a [`PlatformRuntimeLibrary`]. No library is loaded by this crate.
//!
//! The C++ `SequenceBound<Runner>` is not ported: the library is loaded and
//! called on the calling thread.

use std::cell::RefCell;
use std::ffi::CStr;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, Receiver};
use chromium_mojom::chrome::common::request_header_integrity::platform_runtime::{
    PlatformRuntime, PlatformRuntimeService, PlatformRuntimeStatus,
};
use chromium_mojom::mojo::public::mojom::base::file_path::FilePath;
use chromium_mojom::services::network::public::mojom::http_request_headers::{
    HttpRequestHeaderKeyValuePair, HttpRequestHeaders as MojomHttpRequestHeaders,
};
use http_util::{is_valid_header_name, is_valid_header_value, trim_lws};
use net_http_s1::http_request_headers::HttpRequestHeaders;

/// A loaded library, and its `ProcessRequestHeaders` function.
pub trait PlatformRuntimeLibrary {
    /// Calls `ProcessRequestHeaders(ctx, get_header, set_header, url)`. The
    /// library reads headers with `get_header` and writes them with
    /// `set_header`, and returns its result.
    ///
    /// `get_header` returns false when the header is missing. It writes the
    /// value and a NUL byte into `value_buf`, and copies as much as fits.
    fn process_request_headers(
        &self,
        get_header: &mut dyn FnMut(&CStr, &mut [u8]) -> bool,
        set_header: &mut dyn FnMut(&CStr, &CStr),
        url: Option<&CStr>,
    ) -> bool;
}

/// Loads a native library, as `base::ScopedNativeLibrary` does.
pub trait NativeLibraryLoader {
    /// Returns the library if it loads and has a `ProcessRequestHeaders`
    /// function. Otherwise returns `None`, as the C++ resets `library_` when the
    /// function is missing.
    fn load(&self, library_path: &FilePath) -> Option<Box<dyn PlatformRuntimeLibrary>>;
}

/// `get_header` of the C++ `GetHeaderCallback`, for the input headers.
fn get_header_callback(input: &HttpRequestHeaders, name: &CStr, value_buf: &mut [u8]) -> bool {
    if value_buf.is_empty() {
        return false;
    }
    let Some(value) = input.get_header(name.to_bytes()) else {
        return false;
    };
    let copy_len = value.len().min(value_buf.len() - 1);
    let (Some(dst), Some(src)) = (value_buf.get_mut(..copy_len), value.get(..copy_len)) else {
        return false;
    };
    dst.copy_from_slice(src);
    if let Some(nul) = value_buf.get_mut(copy_len) {
        *nul = 0;
    }
    true
}

/// `set_header` of the C++ `SetHeaderCallback`, for the output headers. A
/// header with an invalid name or value is ignored.
fn set_header_callback(output: &mut HttpRequestHeaders, name: &CStr, value: &CStr) {
    let (name, value) = (name.to_bytes(), value.to_bytes());
    if !is_valid_header_name(name) || !is_valid_header_value(value) {
        return;
    }
    output.set_header(name, value);
}

/// The headers of a mojom message, as the `StructTraits` of
/// `http_request_headers_mojom_traits.cc` read them. `None` if a name or a value
/// is invalid. The value is trimmed of linear white space first.
fn headers_from_mojom(input: &MojomHttpRequestHeaders) -> Option<HttpRequestHeaders> {
    let mut headers = HttpRequestHeaders::new();
    for pair in &input.headers {
        let name = pair.key.as_bytes();
        if !is_valid_header_name(name) {
            return None;
        }
        let value = trim_lws(&pair.value);
        if !is_valid_header_value(value) {
            return None;
        }
        headers.set_header(name, value);
    }
    Some(headers)
}

/// The mojom form of `headers`, in the same order.
fn headers_to_mojom(headers: &HttpRequestHeaders) -> MojomHttpRequestHeaders {
    MojomHttpRequestHeaders {
        headers: headers
            .get_header_vector()
            .iter()
            .filter_map(|pair| {
                // Names are tokens (set_header checks them), so they are ASCII
                // and this conversion never drops one.
                let key = String::from_utf8(pair.key.clone()).ok()?;
                Some(HttpRequestHeaderKeyValuePair {
                    key,
                    value: pair.value.clone(),
                })
            })
            .collect(),
    }
}

/// `PlatformRuntimeServiceImpl::Runner`: owns the loaded library and serves
/// `PlatformRuntime`.
pub struct Runner {
    /// `library_`, or `None` when it is not valid.
    library: Option<Box<dyn PlatformRuntimeLibrary>>,
    /// Kept alive: dropping it closes the pipe.
    _receiver: Receiver<dyn PlatformRuntime>,
}

impl Runner {
    /// `Runner(library_path, receiver)`. The receiver is bound to a target that
    /// holds only a `Weak` to this runner, so the pipe does not keep it alive.
    fn new(
        loader: &dyn NativeLibraryLoader,
        library_path: &FilePath,
        receiver: PendingReceiver<dyn PlatformRuntime>,
    ) -> Rc<Self> {
        let library = loader.load(library_path);
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let target: Rc<dyn PlatformRuntime> = Rc::new(RuntimeTarget {
                runner: weak.clone(),
            });
            Self {
                library,
                _receiver: receiver.bind(target),
            }
        })
    }

    /// `ProcessHeaders(input_headers, callback)`. The callback runs before this
    /// returns. It gets the headers that the library wrote, or the reason it
    /// gave none.
    pub fn process_headers(
        &self,
        input_headers: &HttpRequestHeaders,
        callback: Box<dyn FnOnce(Result<HttpRequestHeaders, PlatformRuntimeStatus>)>,
    ) {
        let Some(library) = self.library.as_deref() else {
            callback(Err(PlatformRuntimeStatus::kLibraryUnavailable));
            return;
        };
        let mut output = HttpRequestHeaders::new();
        let result = {
            let mut get_header = |name: &CStr, value_buf: &mut [u8]| {
                get_header_callback(input_headers, name, value_buf)
            };
            let mut set_header =
                |name: &CStr, value: &CStr| set_header_callback(&mut output, name, value);
            library.process_request_headers(&mut get_header, &mut set_header, None)
        };
        if !result {
            callback(Err(PlatformRuntimeStatus::kFailure));
            return;
        }
        // A successful call does not imply the library produced anything, so an
        // empty output is reported separately rather than as success.
        if output.is_empty() {
            callback(Err(PlatformRuntimeStatus::kNoOutput));
            return;
        }
        callback(Ok(output));
    }
}

/// The target of the runner's pipe. It holds a `Weak` to the runner.
struct RuntimeTarget {
    runner: Weak<Runner>,
}

impl PlatformRuntime for RuntimeTarget {
    fn process_headers(
        &self,
        input_headers: MojomHttpRequestHeaders,
        callback: Box<dyn FnOnce(Result<MojomHttpRequestHeaders, PlatformRuntimeStatus>)>,
    ) {
        // The C++ mojom traits reject the whole message here and close the pipe.
        // This port drops the reply instead, since a target cannot close its own
        // pipe. The library is not called.
        let Some(input) = headers_from_mojom(&input_headers) else {
            return;
        };
        let Some(runner) = self.runner.upgrade() else {
            return;
        };
        runner.process_headers(
            &input,
            Box::new(move |result| callback(result.map(|headers| headers_to_mojom(&headers)))),
        );
    }
}

/// `PlatformRuntimeServiceImpl`: serves `PlatformRuntimeService` and keeps the
/// runner of the last `LoadLibrary`.
pub struct PlatformRuntimeServiceImpl {
    loader: Rc<dyn NativeLibraryLoader>,
    /// `runner_`: the runner of the last `LoadLibrary`, if any.
    runner: RefCell<Option<Rc<Runner>>>,
    /// Kept alive: dropping it closes the pipe.
    _receiver: Receiver<dyn PlatformRuntimeService>,
}

impl PlatformRuntimeServiceImpl {
    /// `PlatformRuntimeServiceImpl(receiver)`. The receiver is bound to a target
    /// that holds only a `Weak` to the service, so the pipe does not keep the
    /// service alive.
    pub fn new(
        loader: Rc<dyn NativeLibraryLoader>,
        receiver: PendingReceiver<dyn PlatformRuntimeService>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let target: Rc<dyn PlatformRuntimeService> = Rc::new(ServiceTarget {
                service: weak.clone(),
            });
            Self {
                loader,
                runner: RefCell::new(None),
                _receiver: receiver.bind(target),
            }
        })
    }

    /// `LoadLibrary(library_path, runtime)`. The old runner is destroyed before
    /// the new one is made, as `SequenceBound::emplace` does.
    pub fn load_library(
        &self,
        library_path: &FilePath,
        runtime: PendingReceiver<dyn PlatformRuntime>,
    ) {
        let old = self.runner.replace(None);
        drop(old);
        let runner = Runner::new(self.loader.as_ref(), library_path, runtime);
        self.runner.replace(Some(runner));
    }
}

/// The target of the service's pipe. It holds a `Weak` to the service.
struct ServiceTarget {
    service: Weak<PlatformRuntimeServiceImpl>,
}

impl PlatformRuntimeService for ServiceTarget {
    fn load_library(&self, library_path: FilePath, runtime: PendingReceiver<dyn PlatformRuntime>) {
        if let Some(service) = self.service.upgrade() {
            service.load_library(&library_path, runtime);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Remote};
    use chromium_mojom::chrome::common::request_header_integrity::platform_runtime::PlatformRuntimeStatus as Status;
    use std::cell::RefCell;

    /// The value that `platform_runtime_test_lib` writes when no URL is passed.
    const TEST_LIB_NO_URL_VALUE: &[u8] = b"no-url";

    /// `platform_runtime_test_lib.cc`, as a Rust library. The C++ tests load a
    /// shared object, which safe Rust std code cannot load here.
    struct TestLibrary;

    impl PlatformRuntimeLibrary for TestLibrary {
        fn process_request_headers(
            &self,
            get_header: &mut dyn FnMut(&CStr, &mut [u8]) -> bool,
            set_header: &mut dyn FnMut(&CStr, &CStr),
            url: Option<&CStr>,
        ) -> bool {
            let mut host = [0u8; 256];
            if !get_header(c"host", &mut host) {
                return false;
            }
            let Ok(host_name) = CStr::from_bytes_until_nul(&host) else {
                return false;
            };
            set_header(host_name, url.unwrap_or(c"no-url"));
            true
        }
    }

    /// Loads `TestLibrary` for the test library's name, and nothing else.
    struct TestLoader;

    impl NativeLibraryLoader for TestLoader {
        fn load(&self, library_path: &FilePath) -> Option<Box<dyn PlatformRuntimeLibrary>> {
            library_path
                .path
                .contains("platform_runtime_test_lib")
                .then(|| Box::new(TestLibrary) as Box<dyn PlatformRuntimeLibrary>)
        }
    }

    fn file_path(path: &str) -> FilePath {
        FilePath {
            path: path.to_string(),
        }
    }

    fn make_headers(headers: &[(&str, &str)]) -> MojomHttpRequestHeaders {
        MojomHttpRequestHeaders {
            headers: headers
                .iter()
                .map(|(key, value)| HttpRequestHeaderKeyValuePair {
                    key: key.to_string(),
                    value: value.as_bytes().to_vec(),
                })
                .collect(),
        }
    }

    struct Fixture {
        queue: TaskQueue,
        service_remote: Remote<dyn PlatformRuntimeService>,
        // Kept so that the service stays bound.
        _service: Rc<PlatformRuntimeServiceImpl>,
    }

    fn setup() -> Fixture {
        let queue = TaskQueue::default();
        let (pending, receiver) = pipe::<dyn PlatformRuntimeService>(&queue);
        let service = PlatformRuntimeServiceImpl::new(Rc::new(TestLoader), receiver);
        Fixture {
            queue,
            service_remote: pending.bind(),
            _service: service,
        }
    }

    /// `LoadLibrary(path)`, then the runtime that it binds.
    fn load_library(f: &Fixture, path: &str) -> Remote<dyn PlatformRuntime> {
        let (runtime_pending, runtime_receiver) = pipe::<dyn PlatformRuntime>(&f.queue);
        let path = file_path(path);
        f.service_remote
            .call(move |service| service.load_library(path, runtime_receiver));
        f.queue.run_until_idle();
        runtime_pending.bind()
    }

    /// One round trip of `ProcessHeaders`, over the pipe.
    fn process_headers(
        f: &Fixture,
        runtime: &Remote<dyn PlatformRuntime>,
        input: MojomHttpRequestHeaders,
    ) -> Option<Result<MojomHttpRequestHeaders, Status>> {
        let reply = Rc::new(RefCell::new(None));
        let reply_for_callback = reply.clone();
        runtime.call(move |runtime| {
            runtime.process_headers(
                input,
                Box::new(move |result| {
                    *reply_for_callback.borrow_mut() = Some(result);
                }),
            );
        });
        f.queue.run_until_idle();
        let result = reply.borrow_mut().take();
        result
    }

    #[test]
    fn library_unavailable() {
        let f = setup();
        let runtime = load_library(&f, "non_existent_library");
        assert_eq!(
            process_headers(&f, &runtime, make_headers(&[("host", "example.com")])),
            Some(Err(Status::kLibraryUnavailable))
        );
    }

    #[test]
    fn success() {
        let f = setup();
        let runtime = load_library(&f, "platform_runtime_test_lib");
        let result = process_headers(&f, &runtime, make_headers(&[("host", "example.com")]));
        let Some(Ok(headers)) = result else {
            panic!("expected success, got {result:?}");
        };
        let written = headers
            .headers
            .iter()
            .find(|pair| pair.key == "example.com")
            .map(|pair| pair.value.clone());
        assert_eq!(written.as_deref(), Some(TEST_LIB_NO_URL_VALUE));
    }

    #[test]
    fn library_reports_failure() {
        let f = setup();
        let runtime = load_library(&f, "platform_runtime_test_lib");
        assert_eq!(
            process_headers(&f, &runtime, make_headers(&[("accept", "text/html")])),
            Some(Err(Status::kFailure))
        );
    }

    #[test]
    fn ran_but_wrote_nothing() {
        let f = setup();
        let runtime = load_library(&f, "platform_runtime_test_lib");
        assert_eq!(
            process_headers(
                &f,
                &runtime,
                make_headers(&[("host", "not a valid header name")])
            ),
            Some(Err(Status::kNoOutput))
        );
    }

    #[test]
    fn library_is_reused_across_calls() {
        let f = setup();
        let runtime = load_library(&f, "platform_runtime_test_lib");
        assert!(matches!(
            process_headers(&f, &runtime, make_headers(&[("host", "first.test")])),
            Some(Ok(_))
        ));
        let result = process_headers(&f, &runtime, make_headers(&[("host", "second.test")]));
        let Some(Ok(headers)) = result else {
            panic!("expected success, got {result:?}");
        };
        let written = headers
            .headers
            .iter()
            .find(|pair| pair.key == "second.test")
            .map(|pair| pair.value.clone());
        assert_eq!(written.as_deref(), Some(TEST_LIB_NO_URL_VALUE));
    }

    #[test]
    fn reloads_after_failed_load() {
        let f = setup();
        let bad_runtime = load_library(&f, "non_existent_library");
        assert_eq!(
            process_headers(&f, &bad_runtime, make_headers(&[("host", "example.com")])),
            Some(Err(Status::kLibraryUnavailable))
        );
        let good_runtime = load_library(&f, "platform_runtime_test_lib");
        assert!(matches!(
            process_headers(&f, &good_runtime, make_headers(&[("host", "example.com")])),
            Some(Ok(_))
        ));
    }
}
