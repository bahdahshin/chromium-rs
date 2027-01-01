// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/crostini/baguette_download.{h,cc}`.
//!
//! `SimpleURLLoaderDownload` downloads a VM image to a temporary directory, and
//! reports its path and its SHA-256 digest.
//!
//! The network is the trait `SimpleUrlDownloader`, which stands for
//! `network::SimpleURLLoader::DownloadToFile` on a shared URL loader factory.
//! The hash is computed with a `crypto_s1::primitives::Primitives` that the
//! caller passes, since this crate has no cryptography of its own.
//!
//! The C++ class runs its blocking steps on the thread pool and replies later
//! on its sequence. This port runs them on the calling thread at once. The
//! callbacks therefore run earlier than in C++, before `start_download` returns,
//! when the network trait calls back at once.
//!
//! The traffic annotation of C++ is a `NetworkTrafficAnnotationTag`, which is
//! data for the annotation checker. Only its unique id is kept, in
//! `K_BAGUETTE_TRAFFIC_ANNOTATION_ID`.
//!
//! `LOG(ERROR)` on a failed download is not written.

use std::cell::RefCell;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};

use chromium_base::strings::hex_encode;
use crypto_s1::hash::{HashKind, Hasher, SHA256_SIZE};
use crypto_s1::primitives::Primitives;
use net_base_s2::load_flags::LOAD_DISABLE_CACHE;
use services_network_s6::resource_request::ResourceRequest;
use url_s2::gurl::GURL;

/// The unique id of `kBaguetteTrafficAnnotation`.
pub const K_BAGUETTE_TRAFFIC_ANNOTATION_ID: &str = "baguette_image_download";

/// The number of retries of the download, as in `SetRetryOptions`.
pub const K_BAGUETTE_DOWNLOAD_MAX_RETRIES: i32 = 5;

/// `BaguetteDownload`: starts a download of `url`, and calls `callback` with the
/// path of the file and its SHA-256 digest in hex. The path is empty if the
/// download failed, and the digest is then empty.
pub trait BaguetteDownload {
    fn start_download(&self, url: GURL, callback: Box<dyn FnOnce(PathBuf, String)>);
}

/// The network part of `SimpleURLLoader`, with `DownloadToFile`.
pub trait SimpleUrlDownloader {
    /// Downloads `request` with the traffic annotation `traffic_annotation_id`
    /// to `path`. Retries `max_retries` times, on a network change if
    /// `retry_on_network_change`. `finished` gets the path, which is empty on a
    /// failure, and the net error.
    fn download_to_file(
        &self,
        request: ResourceRequest,
        traffic_annotation_id: &str,
        max_retries: i32,
        retry_on_network_change: bool,
        path: PathBuf,
        finished: Box<dyn FnOnce(PathBuf, i32)>,
    );
}

/// `base::ScopedTempDir`: a directory that is deleted when this is dropped.
pub struct ScopedTempDir {
    path: PathBuf,
}

impl ScopedTempDir {
    /// `GetPath()`.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScopedTempDir {
    fn drop(&mut self) {
        // As in `ScopedTempDir::Delete`, an error is ignored.
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// `CreateUniqueTempDir()`: a new directory under the system temp directory, or
/// `None` if none can be made.
fn try_make_temp_dir() -> Option<ScopedTempDir> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = std::env::temp_dir();
    for _ in 0..100 {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = base.join(format!("baguette-download-{}-{n}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => return Some(ScopedTempDir { path }),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

/// `MakeTempDir()`.
///
/// # Panics
///
/// Panics if no temp directory can be created (`CHECK`).
fn make_temp_dir() -> ScopedTempDir {
    try_make_temp_dir().unwrap_or_else(|| panic!("CHECK failed: CreateUniqueTempDir"))
}

/// `Sha256File(path)`: the SHA-256 digest of the file at `path`, in hex. Returns
/// an empty string if the file cannot be opened. A read error ends the file
/// early, as in C++, and the digest of what was read is returned.
fn sha256_file(primitives: &dyn Primitives, path: &Path) -> String {
    let Ok(mut file) = File::open(path) else {
        return String::new();
    };
    let mut hasher = Hasher::new(primitives, HashKind::Sha256);
    let mut buffer = [0u8; 4096];
    loop {
        match file.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => hasher.update(buffer.get(..read).unwrap_or(&[])),
        }
    }
    let mut digest = [0u8; SHA256_SIZE];
    hasher.finish(&mut digest);
    hex_encode(&digest)
}

/// `Sha256FileForTesting(path)`.
pub fn sha256_file_for_testing(primitives: &dyn Primitives, path: &Path) -> String {
    sha256_file(primitives, path)
}

/// `SimpleURLLoaderDownload`: one download. Each instance is used once.
pub struct SimpleURLLoaderDownload<N: SimpleUrlDownloader> {
    network: Rc<N>,
    primitives: Rc<dyn Primitives>,
    state: RefCell<DownloadState>,
    post_deletion_closure_for_testing: RefCell<Option<Box<dyn FnOnce()>>>,
    // The network and the temp dir keep the download alive through `Weak`.
    weak_self: Weak<Self>,
}

/// The state of one download.
#[derive(Default)]
struct DownloadState {
    url: Option<GURL>,
    callback: Option<Box<dyn FnOnce(PathBuf, String)>>,
    scoped_temp_dir: Option<ScopedTempDir>,
}

impl<N: SimpleUrlDownloader + 'static> SimpleURLLoaderDownload<N> {
    /// `SimpleURLLoaderDownload(shared_url_loader_factory)`: the download uses
    /// `network`, and the hash uses `primitives`.
    pub fn new(network: Rc<N>, primitives: Rc<dyn Primitives>) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            network,
            primitives,
            state: RefCell::new(DownloadState::default()),
            post_deletion_closure_for_testing: RefCell::new(None),
            weak_self: weak.clone(),
        })
    }

    /// `SetPostDeletionCallbackForTesting(closure)`: `closure` runs after the
    /// temp directory is deleted, when this download is dropped.
    pub fn set_post_deletion_callback_for_testing(&self, closure: Box<dyn FnOnce()>) {
        *self.post_deletion_closure_for_testing.borrow_mut() = Some(closure);
    }

    /// `Download(dir)`: downloads the file into `dir`.
    fn download(&self, dir: ScopedTempDir) {
        let (path, url) = {
            let mut state = self.state.borrow_mut();
            let path = dir.path().join("download");
            state.scoped_temp_dir = Some(dir);
            (path, state.url.clone())
        };
        let Some(url) = url else {
            return;
        };
        let request = ResourceRequest {
            url,
            method: b"GET".to_vec(),
            load_flags: LOAD_DISABLE_CACHE,
            credentials_mode:
                chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode::kOmit,
            ..ResourceRequest::default()
        };
        let weak = self.weak_self.clone();
        self.network.download_to_file(
            request,
            K_BAGUETTE_TRAFFIC_ANNOTATION_ID,
            K_BAGUETTE_DOWNLOAD_MAX_RETRIES,
            true,
            path,
            Box::new(move |path, _net_error| {
                if let Some(download) = weak.upgrade() {
                    download.finished(path);
                }
            }),
        );
    }

    /// `Finished(path)`: hashes the file, or reports a failure.
    fn finished(&self, path: PathBuf) {
        let callback = self.state.borrow_mut().callback.take();
        let Some(callback) = callback else {
            return;
        };
        if path.as_os_str().is_empty() {
            callback(path, String::new());
            return;
        }
        let sha256 = sha256_file(self.primitives.as_ref(), &path);
        callback(path, sha256);
    }
}

impl<N: SimpleUrlDownloader + 'static> BaguetteDownload for SimpleURLLoaderDownload<N> {
    /// `StartDownload(url, callback)`.
    fn start_download(&self, url: GURL, callback: Box<dyn FnOnce(PathBuf, String)>) {
        {
            let mut state = self.state.borrow_mut();
            debug_assert!(state.url.is_none(), "each instance is single use");
            state.url = Some(url);
            state.callback = Some(callback);
        }
        let dir = make_temp_dir();
        if self.weak_self.upgrade().is_some() {
            self.download(dir);
        }
    }
}

impl<N: SimpleUrlDownloader> Drop for SimpleURLLoaderDownload<N> {
    fn drop(&mut self) {
        // The temp directory is deleted first, then the testing closure runs.
        let dir = self.state.borrow_mut().scoped_temp_dir.take();
        drop(dir);
        let closure = self.post_deletion_closure_for_testing.borrow_mut().take();
        if let Some(closure) = closure {
            closure();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::ScopedTempDir as TestTempDir;
    use crypto_s1::reference::ReferencePrimitives;
    use std::cell::Cell;

    /// The digest of `'d'` repeated 8193 times, in uppercase hex as in C++.
    const EXPECTED_DIGEST_OF_8193_D: &str =
        "B1AAAD3DBE85816D70C94C35B873D45F0C68F9D3B3DB6F6AB858A1560540E4DF";

    /// The SHA-256 digest of `abc`, from the standard test vectors.
    const EXPECTED_DIGEST_OF_ABC: &str =
        "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";

    /// The method, the annotation, the retries and the retry flag of a request.
    type RecordedRequest = (Vec<u8>, String, i32, bool);

    /// The path and digest that the callback of a download got.
    type DownloadResult = Rc<RefCell<Option<(PathBuf, String)>>>;

    /// A network that writes `contents` to the path, or fails.
    struct FakeNetwork {
        contents: Vec<u8>,
        fail: bool,
        requests: RefCell<Vec<RecordedRequest>>,
    }

    impl SimpleUrlDownloader for FakeNetwork {
        fn download_to_file(
            &self,
            request: ResourceRequest,
            traffic_annotation_id: &str,
            max_retries: i32,
            retry_on_network_change: bool,
            path: PathBuf,
            finished: Box<dyn FnOnce(PathBuf, i32)>,
        ) {
            self.requests.borrow_mut().push((
                request.method.clone(),
                traffic_annotation_id.to_string(),
                max_retries,
                retry_on_network_change,
            ));
            if self.fail {
                finished(PathBuf::new(), -1);
                return;
            }
            let written = fs::write(&path, &self.contents).is_ok();
            finished(if written { path } else { PathBuf::new() }, 0);
        }
    }

    fn primitives() -> Rc<dyn Primitives> {
        Rc::new(ReferencePrimitives)
    }

    fn run(network: Rc<FakeNetwork>) -> (Rc<SimpleURLLoaderDownload<FakeNetwork>>, DownloadResult) {
        let download = SimpleURLLoaderDownload::new(network, primitives());
        let result = Rc::new(RefCell::new(None));
        let sink = result.clone();
        download.start_download(
            GURL::default(),
            Box::new(move |path, sha256| *sink.borrow_mut() = Some((path, sha256))),
        );
        (download, result)
    }

    #[test]
    fn test_sha256_file() {
        let dir = TestTempDir::new();
        // The file is a multiple of 4096 bytes and one byte more, as in C++.
        let path = dir.path().join("file");
        fs::write(&path, vec![b'd'; 4096 * 2 + 1]).expect("the file is written");
        let hash = sha256_file_for_testing(&ReferencePrimitives, &path);
        assert_eq!(hash, EXPECTED_DIGEST_OF_8193_D);
    }

    #[test]
    fn sha256_of_missing_file_is_empty() {
        let dir = TestTempDir::new();
        let hash = sha256_file_for_testing(&ReferencePrimitives, &dir.path().join("none"));
        assert_eq!(hash, "");
    }

    #[test]
    fn download_reports_path_and_digest() {
        let network = Rc::new(FakeNetwork {
            contents: b"abc".to_vec(),
            fail: false,
            requests: RefCell::new(Vec::new()),
        });
        let (download, result) = run(network.clone());
        let result = result.borrow().clone();
        let (path, sha256) = result.expect("the callback ran");
        assert!(!path.as_os_str().is_empty());
        assert_eq!(sha256, EXPECTED_DIGEST_OF_ABC);
        let requests = network.requests.borrow();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].0, b"GET".to_vec());
        assert_eq!(requests[0].1, K_BAGUETTE_TRAFFIC_ANNOTATION_ID);
        assert_eq!(requests[0].2, K_BAGUETTE_DOWNLOAD_MAX_RETRIES);
        assert!(requests[0].3);
        drop(download);
    }

    #[test]
    fn failed_download_reports_empty_path() {
        let network = Rc::new(FakeNetwork {
            contents: Vec::new(),
            fail: true,
            requests: RefCell::new(Vec::new()),
        });
        let (_download, result) = run(network);
        let result = result.borrow().clone();
        let (path, sha256) = result.expect("the callback ran");
        assert!(path.as_os_str().is_empty());
        assert_eq!(sha256, "");
    }

    #[test]
    fn temp_dir_is_deleted_and_closure_runs_on_drop() {
        let network = Rc::new(FakeNetwork {
            contents: b"abc".to_vec(),
            fail: false,
            requests: RefCell::new(Vec::new()),
        });
        let (download, result) = run(network);
        let path = result
            .borrow()
            .clone()
            .map(|(path, _)| path)
            .expect("the callback ran");
        assert!(path.exists());
        let ran = Rc::new(Cell::new(false));
        let flag = ran.clone();
        download.set_post_deletion_callback_for_testing(Box::new(move || flag.set(true)));
        drop(download);
        assert!(!path.exists());
        assert!(ran.get());
    }
}
