// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/customization/customization_wallpaper_downloader.{h,cc}`.
//!
//! Downloads a customized wallpaper to a temporary file, retries with growing
//! delays, and renames the file when the download is complete.
//!
//! The C++ `base::ThreadPool::PostTaskAndReply` calls are ported with
//! [`crate::background::post_task_and_reply`]: the blocking part runs on a
//! background thread, and the reply runs on the task queue of the downloader.
//!
//! The C++ `base::WeakPtr` of the downloader is a `Weak` to its shared state,
//! and the C++ `OneShotTimer` is a delayed task of the queue that is cancelled
//! when the downloader is dropped.

use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

use crate::background::post_task_and_reply;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, StringLiteralToHash,
};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_s2::gurl::GURL;

/// `kTemporarySuffix`: the suffix of the file that is downloaded into.
const K_TEMPORARY_SUFFIX: &str = ".tmp";

/// `kRetrySleepSeconds`: the base of the retry delay, in seconds.
const K_RETRY_SLEEP_SECONDS: i64 = 10;

/// `kMaxRetrySleepSeconds`: the longest delay between two retries (6 hours).
const K_MAX_RETRY_SLEEP_SECONDS: f64 = 6.0 * 3600.0;

/// `CreateWallpaperDirectory`: creates `wallpaper_dir`, and `NOTREACHED` when it
/// cannot. Runs on a background thread.
fn create_wallpaper_directory(wallpaper_dir: &Path) -> bool {
    let success = std::fs::create_dir_all(wallpaper_dir).is_ok();
    if !success {
        panic!("Failed to create directory '{}'", wallpaper_dir.display());
    }
    success
}

/// `RenameTemporaryFile`: renames `from` to `to`, replacing `to`. Runs on a
/// background thread.
fn rename_temporary_file(from: &Path, to: &Path) -> bool {
    // The C++ `base::ReplaceFile` renames the file on Linux and ChromeOS.
    std::fs::rename(from, to).is_ok()
}

/// The annotation of the request (`kCustomizationWallPaperDownloaderNetworkTag`).
fn customization_wallpaper_downloader_network_tag() -> MutableNetworkTrafficAnnotationTag {
    let tag = define_network_traffic_annotation(
        StringLiteralToHash::new("customization_wallpaper_downloader"),
        r#"
        semantics {
          sender: "Customization wallpaper"
          description:
            "Download wallpaper from OEM custom url to the wallpaper directory "
            "during OOBE. Admin/user can override the OEM wallpaper to have a "
            "custom wallpaper. If the admin/user set a custom wallpaper, after "
            "user sign in, the user will see their preferred wallpaper."
          trigger:
            "Triggered to get the OEM's custom wallpaper on device bootup."
            "The downloaded custom wallpaper is stored until powerwash."
          data: "None."
          destination: WEBSITE
        }
        policy {
         cookies_allowed: NO
         setting:
           "This feature is set by OEMs and can be overridden by users "
           "after sign in."
         policy_exception_justification:
           "This request is made based on OEM customization and does not "
           "send/store any sensitive data."
        })"#,
    );
    MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as u32,
    }
}

/// `wallpaper_downloaded_file_ + kTemporarySuffix`: the file that is downloaded
/// into. The suffix is appended to the bytes of the path.
fn temporary_file_of(downloaded_file: &Path) -> PathBuf {
    let mut name: OsString = downloaded_file.as_os_str().to_owned();
    name.push(K_TEMPORARY_SUFFIX);
    PathBuf::from(name)
}

/// `on_wallpaper_fetch_completed`: the callback of the caller. It gets whether
/// the download succeeded, and the wallpaper URL.
pub type OnWallpaperFetchCompleted = Box<dyn FnOnce(bool, &GURL)>;

/// The state of one downloader. The downloader and its callbacks share it
/// through `Rc`, and the callbacks hold a `Weak`.
struct State {
    /// The task queue of the UI thread, where the downloader runs.
    queue: TaskQueue,
    /// `shared_url_loader_factory_`. Null in unit tests.
    shared_url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
    /// `simple_loader_`: the loader of the current download.
    simple_loader: Option<Rc<SimpleURLLoader>>,
    /// `wallpaper_url_`: the URL to fetch.
    wallpaper_url: GURL,
    /// `wallpaper_dir_`: the directory to create.
    wallpaper_dir: PathBuf,
    /// `wallpaper_downloaded_file_`: the final file.
    wallpaper_downloaded_file: PathBuf,
    /// `wallpaper_temporary_file_`: the file that is downloaded into.
    wallpaper_temporary_file: PathBuf,
    /// `request_scheduled_`: the pending retry, if any.
    request_scheduled: Option<TaskId>,
    /// `retries_`: the number of retries (the first attempt is not one).
    retries: usize,
    /// `retry_delay_`: the base delay between retries.
    retry_delay: TimeDelta,
    /// `retry_current_delay_`: the delay of the last retry.
    retry_current_delay: TimeDelta,
    /// `on_wallpaper_fetch_completed_`: the callback of the caller. It is run
    /// once.
    on_wallpaper_fetch_completed: Option<OnWallpaperFetchCompleted>,
}

/// Download customized wallpaper.
///
/// The owner must provide a callback, which is called when the wallpaper
/// download has finished, successfully or not.
pub struct CustomizationWallpaperDownloader {
    state: Rc<RefCell<State>>,
}

impl CustomizationWallpaperDownloader {
    /// `CustomizationWallpaperDownloader(shared_url_loader_factory, wallpaper_url,
    /// wallpaper_dir, wallpaper_downloaded_file, on_wallpaper_fetch_completed)`.
    ///
    /// `shared_url_loader_factory` may be `None` in unit tests. The download
    /// goes to `wallpaper_downloaded_file` + `.tmp`, which is then renamed to
    /// `wallpaper_downloaded_file`. `queue` is the task queue of the UI thread.
    pub fn new(
        queue: TaskQueue,
        shared_url_loader_factory: Option<Rc<dyn SharedURLLoaderFactory>>,
        wallpaper_url: GURL,
        wallpaper_dir: PathBuf,
        wallpaper_downloaded_file: PathBuf,
        on_wallpaper_fetch_completed: OnWallpaperFetchCompleted,
    ) -> Self {
        let wallpaper_temporary_file = temporary_file_of(&wallpaper_downloaded_file);
        Self {
            state: Rc::new(RefCell::new(State {
                queue,
                shared_url_loader_factory,
                simple_loader: None,
                wallpaper_url,
                wallpaper_dir,
                wallpaper_downloaded_file,
                wallpaper_temporary_file,
                request_scheduled: None,
                retries: 0,
                retry_delay: TimeDelta::from_secs(K_RETRY_SLEEP_SECONDS),
                retry_current_delay: TimeDelta::default(),
                on_wallpaper_fetch_completed: Some(on_wallpaper_fetch_completed),
            })),
        }
    }

    /// `Start()`: creates the wallpaper directory on a background thread, then
    /// starts the request on the UI thread, if the directory exists.
    pub fn start(&self) {
        let (queue, dir) = {
            let state = self.state.borrow();
            (state.queue.clone(), state.wallpaper_dir.clone())
        };
        let weak = Rc::downgrade(&self.state);
        post_task_and_reply(
            &queue,
            move || create_wallpaper_directory(&dir),
            move |success| {
                if let Some(state) = weak.upgrade() {
                    on_wallpaper_directory_created(&state, success);
                }
            },
        );
    }

    /// `set_retry_delay_for_testing(value)`: lowers the retry delay in tests.
    pub fn set_retry_delay_for_testing(&self, value: TimeDelta) {
        self.state.borrow_mut().retry_delay = value;
    }

    /// `retry_current_delay_for_testing()`: the delay of the last retry.
    pub fn retry_current_delay_for_testing(&self) -> TimeDelta {
        self.state.borrow().retry_current_delay
    }
}

impl Drop for CustomizationWallpaperDownloader {
    /// Cancels the pending retry and the download, as the C++ members do when the
    /// downloader is destroyed. The callbacks of the caller do not run.
    fn drop(&mut self) {
        let (queue, scheduled, loader) = {
            let mut state = self.state.borrow_mut();
            (
                state.queue.clone(),
                state.request_scheduled.take(),
                state.simple_loader.take(),
            )
        };
        if let Some(id) = scheduled {
            queue.cancel(id);
        }
        drop(loader);
    }
}

/// `StartRequest()`: starts one download of the wallpaper into the temporary
/// file.
fn start_request(state: &Rc<RefCell<State>>) {
    let (queue, url, factory, temporary_file) = {
        let s = state.borrow();
        (
            s.queue.clone(),
            s.wallpaper_url.clone(),
            s.shared_url_loader_factory.clone(),
            s.wallpaper_temporary_file.clone(),
        )
    };
    assert!(url.is_valid(), "CHECK(wallpaper_url_.is_valid())");

    let mut resource_request = Box::new(ResourceRequest::default());
    resource_request.url = url;
    resource_request.load_flags = LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE;
    resource_request.credentials_mode = CredentialsMode::kOmit;
    let loader = Rc::new(SimpleURLLoader::create(
        queue,
        resource_request,
        customization_wallpaper_downloader_network_tag(),
    ));
    state.borrow_mut().simple_loader = Some(Rc::clone(&loader));

    // In unit tests, the browser process can return a null
    // SharedURLLoaderFactory. The C++ CHECK_IS_TEST() allows only that case.
    let Some(factory) = factory else {
        if !cfg!(test) {
            panic!("CHECK_IS_TEST(): the SharedURLLoaderFactory is null outside tests");
        }
        return;
    };

    let weak = Rc::downgrade(state);
    loader.download_to_file(
        Some(factory as Rc<dyn URLLoaderFactory>),
        Box::new(move |response_path| {
            if let Some(state) = weak.upgrade() {
                on_simple_loader_complete(&state, response_path);
            }
        }),
        temporary_file,
        i64::MAX,
    );
}

/// `Retry()`: schedules the next request, after a delay that grows with the
/// square of the retry number, up to [`K_MAX_RETRY_SLEEP_SECONDS`].
fn retry(state: &Rc<RefCell<State>>) {
    let (queue, delay) = {
        let mut s = state.borrow_mut();
        s.retries += 1;
        let retries = s.retries as f64;
        let delay_seconds =
            K_MAX_RETRY_SLEEP_SECONDS.min(retries * retries * s.retry_delay.in_secs_f64());
        let delay = TimeDelta::from_secs_f64(delay_seconds);
        s.retry_current_delay = delay;
        (s.queue.clone(), delay)
    };

    let weak = Rc::downgrade(state);
    let id = queue.post_delayed(delay, move || {
        if let Some(state) = weak.upgrade() {
            state.borrow_mut().request_scheduled = None;
            start_request(&state);
        }
    });
    // `OneShotTimer::Start` replaces a pending start.
    let previous = state.borrow_mut().request_scheduled.replace(id);
    if let Some(previous) = previous {
        queue.cancel(previous);
    }
}

/// `OnWallpaperDirectoryCreated(success)`: starts the request if the directory
/// exists.
fn on_wallpaper_directory_created(state: &Rc<RefCell<State>>, success: bool) {
    if success {
        start_request(state);
    }
}

/// `OnSimpleLoaderComplete(response_path)`: retries when the download failed,
/// and otherwise renames the temporary file.
fn on_simple_loader_complete(state: &Rc<RefCell<State>>, response_path: PathBuf) {
    let error = response_path.as_os_str().is_empty();

    // `simple_loader_.reset()`: the loader is released before the next step.
    let loader = state.borrow_mut().simple_loader.take();
    drop(loader);

    if error {
        retry(state);
        return;
    }

    let (queue, downloaded_file) = {
        let s = state.borrow();
        (s.queue.clone(), s.wallpaper_downloaded_file.clone())
    };
    let weak = Rc::downgrade(state);
    post_task_and_reply(
        &queue,
        move || rename_temporary_file(&response_path, &downloaded_file),
        move |success| {
            if let Some(state) = weak.upgrade() {
                on_temporary_file_renamed(&state, success);
            }
        },
    );
}

/// `OnTemporaryFileRenamed(success)`: runs the caller's callback.
fn on_temporary_file_renamed(state: &Rc<RefCell<State>>, success: bool) {
    let (callback, url) = {
        let mut s = state.borrow_mut();
        (
            s.on_wallpaper_fetch_completed.take(),
            s.wallpaper_url.clone(),
        )
    };
    if let Some(callback) = callback {
        callback(success, &url);
    }
}
