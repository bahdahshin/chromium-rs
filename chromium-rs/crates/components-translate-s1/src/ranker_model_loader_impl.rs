// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/translate/core/browser/ranker_model_loader_impl.h` and
//! `.cc`.
//!
//! The C++ runs the file access on a background sequence, and calls back on
//! the main sequence. Here both sequences are one `TaskQueue`, which is passed
//! in. The queue runs the file access as one task, and the reply as another,
//! as `PostTaskAndReplyWithResult` does. The callbacks are not `Send`, so they
//! run on the thread of the queue.

use std::cell::{Cell, RefCell};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{TimeDelta, TimeTicks};
use crypto_s1::hash::{sha256, SHA256_SIZE};
use crypto_s1::primitives::Primitives;
use url_s2::gurl::GURL;

use crate::ranker_model::RankerModel;
use crate::ranker_model_loader::{
    OnModelAvailableCallback, RankerModelLoader, RankerModelStatus, ValidateModelCallback,
};
use crate::ranker_url_fetcher::{RankerUrlFetcher, RankerUrlLoaderFactory};

/// The wait between two download attempts, in minutes.
const K_MIN_RETRY_DELAY_MINS: i64 = 3;

/// The suffix of the status histogram, after the prefix.
const K_MODEL_STATUS_HISTOGRAM: &str = ".Model.Status2";

/// The state of the loader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoaderState {
    NotStarted,
    LoadingFromFile,
    Idle,
    LoadingFromUrl,
    Finished,
}

/// The state that the callbacks of the loader need. The callbacks hold `Weak`
/// references to it, so a callback that runs after the loader is dropped does
/// nothing. That matches the `WeakPtr`s of the C++.
struct Shared {
    task_queue: Rc<TaskQueue>,
    validate_model_cb: Rc<dyn Fn(&RankerModel) -> RankerModelStatus>,
    on_model_available_cb: Rc<dyn Fn(Box<RankerModel>)>,
    url_loader_factory: Option<Rc<dyn RankerUrlLoaderFactory>>,
    model_path: PathBuf,
    model_url: GURL,
    model_sha256: String,
    uma_prefix: String,
    histograms: Histograms,
    primitives: Rc<dyn Primitives>,
    url_fetcher: RefCell<RankerUrlFetcher>,
    next_earliest_download_time: Cell<TimeTicks>,
    state: Cell<LoaderState>,
}

/// `translate::RankerModelLoaderImpl`.
pub struct RankerModelLoaderImpl {
    shared: Rc<Shared>,
}

impl RankerModelLoaderImpl {
    /// The C++ constructor. Two arguments are added:
    /// - `task_queue` is the sequence that does the file access and the replies,
    ///   in place of the thread-pool sequence of the C++.
    /// - `histograms` receives the status histogram, in place of the global UMA.
    /// - `primitives` computes the SHA-256 of the download.
    ///
    /// `model_sha256` is the lowercase hex SHA-256 of the remote model. It is
    /// checked only if `model_url` is valid, as in the C++.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        validate_model_callback: ValidateModelCallback,
        on_model_available_callback: OnModelAvailableCallback,
        url_loader_factory: Option<Rc<dyn RankerUrlLoaderFactory>>,
        model_path: PathBuf,
        model_url: GURL,
        model_sha256: String,
        uma_prefix: String,
        task_queue: Rc<TaskQueue>,
        histograms: Histograms,
        primitives: Rc<dyn Primitives>,
    ) -> Self {
        if model_url.is_valid() {
            debug_assert_eq!(model_sha256.len(), 2 * SHA256_SIZE);
            debug_assert!(model_sha256
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
        }
        Self {
            shared: Rc::new(Shared {
                task_queue,
                validate_model_cb: Rc::from(validate_model_callback),
                on_model_available_cb: Rc::from(on_model_available_callback),
                url_loader_factory,
                model_path,
                model_url,
                model_sha256,
                uma_prefix,
                histograms,
                primitives,
                url_fetcher: RefCell::new(RankerUrlFetcher::new()),
                next_earliest_download_time: Cell::new(TimeTicks::default()),
                state: Cell::new(LoaderState::NotStarted),
            }),
        }
    }
}

impl RankerModelLoader for RankerModelLoaderImpl {
    fn notify_of_ranker_activity(&self) {
        self.shared.notify_of_ranker_activity();
    }
}

impl Shared {
    /// `NotifyOfRankerActivity`.
    fn notify_of_ranker_activity(self: &Rc<Self>) {
        let mut state = self.state.get();
        if state == LoaderState::NotStarted {
            if !self.model_path.as_os_str().is_empty() {
                self.start_load_from_file();
                return;
            }
            self.state.set(LoaderState::Idle);
            state = LoaderState::Idle;
        }
        if state == LoaderState::Idle {
            if self.model_url.is_valid() {
                self.start_load_from_url();
                return;
            }
            self.state.set(LoaderState::Finished);
        }
        // `Finished`, `LoadingFromFile` and `LoadingFromUrl` need nothing more.
    }

    /// `StartLoadFromFile`.
    fn start_load_from_file(self: &Rc<Self>) {
        debug_assert_eq!(self.state.get(), LoaderState::NotStarted);
        self.state.set(LoaderState::LoadingFromFile);
        let path = self.model_path.clone();
        let reply_queue = Rc::clone(&self.task_queue);
        let weak: Weak<Self> = Rc::downgrade(self);
        self.task_queue.post(move || {
            let data = load_from_file(&path);
            reply_queue.post(move || {
                if let Some(this) = weak.upgrade() {
                    this.on_file_loaded(&data);
                }
            });
        });
    }

    /// `OnFileLoaded`.
    fn on_file_loaded(self: &Rc<Self>, data: &[u8]) {
        debug_assert_eq!(self.state.get(), LoaderState::LoadingFromFile);
        let model = if data.is_empty() {
            self.report_model_status(RankerModelStatus::LoadFromCacheFailed);
            None
        } else {
            self.create_and_validate_model(data)
        };
        match model {
            None => self.state.set(LoaderState::Idle),
            Some(model) => {
                let is_expired = model.is_expired();
                let is_finished =
                    model.get_source_url().as_bytes() == self.model_url.spec() && !is_expired;
                self.state.set(if is_finished {
                    LoaderState::Finished
                } else {
                    LoaderState::Idle
                });
                let on_available = Rc::clone(&self.on_model_available_cb);
                on_available(model);
            }
        }
        self.notify_of_ranker_activity();
    }

    /// `StartLoadFromURL`.
    fn start_load_from_url(self: &Rc<Self>) {
        debug_assert_eq!(self.state.get(), LoaderState::Idle);
        debug_assert!(self.model_url.is_valid());
        let now = crate::time_ticks_now();
        if now < self.next_earliest_download_time.get() {
            self.report_model_status(RankerModelStatus::DownloadThrottled);
            return;
        }
        self.state.set(LoaderState::LoadingFromUrl);
        self.next_earliest_download_time
            .set(now + TimeDelta::from_minutes(K_MIN_RETRY_DELAY_MINS));

        let weak: Weak<Self> = Rc::downgrade(self);
        let factory = self.url_loader_factory.clone();
        let request_started = self.url_fetcher.borrow_mut().request(
            &self.model_url,
            Box::new(move |success, data| {
                if let Some(this) = weak.upgrade() {
                    this.on_url_fetched(success, &data);
                }
            }),
            factory.as_deref(),
        );
        if !request_started {
            self.report_model_status(RankerModelStatus::ModelLoadingAbandoned);
            self.state.set(LoaderState::Finished);
        }
    }

    /// `OnURLFetched`.
    fn on_url_fetched(self: &Rc<Self>, success: bool, data: &[u8]) {
        debug_assert_eq!(self.state.get(), LoaderState::LoadingFromUrl);
        if !success || data.is_empty() {
            self.report_model_status(RankerModelStatus::DownloadFailed);
            self.state.set(LoaderState::Idle);
            return;
        }
        if hex_encode_lower(&sha256(&*self.primitives, data)) != self.model_sha256 {
            self.report_model_status(RankerModelStatus::ValidationFailed);
            self.state.set(LoaderState::Idle);
            return;
        }
        let Some(mut model) = self.create_and_validate_model(data) else {
            self.state.set(LoaderState::Idle);
            return;
        };

        let metadata = model
            .mutable_proto()
            .metadata
            .get_or_insert_with(Default::default);
        metadata.source = Some(String::from_utf8_lossy(self.model_url.spec()).into_owned());
        metadata.last_modified_sec =
            Some((crate::wall_clock_now() - chromium_base::time::Time::default()).in_secs());

        if !self.model_path.as_os_str().is_empty() {
            let path = self.model_path.clone();
            let serialized = model.serialize_as_string();
            self.task_queue.post(move || {
                // The result is not used, as in the C++.
                let _ = save_to_file(&path, &serialized);
            });
        }
        self.state.set(LoaderState::Finished);
        let on_available = Rc::clone(&self.on_model_available_cb);
        on_available(model);
    }

    /// `CreateAndValidateModel`. Returns `None` if the data does not parse, or
    /// if the model is not valid.
    fn create_and_validate_model(&self, data: &[u8]) -> Option<Box<RankerModel>> {
        let model = RankerModel::from_string(data);
        let status = match &model {
            Some(model) => (self.validate_model_cb)(model),
            None => RankerModelStatus::ParseFailed,
        };
        if self.report_model_status(status) != RankerModelStatus::Ok {
            return None;
        }
        model.map(Box::new)
    }

    /// `ReportModelStatus`: records `status` in the histogram, and returns it.
    fn report_model_status(&self, status: RankerModelStatus) -> RankerModelStatus {
        let name = format!("{}{}", self.uma_prefix, K_MODEL_STATUS_HISTOGRAM);
        self.histograms.record(&name, status as i64);
        status
    }
}

/// `LoadFromFile`: the content of the file, or nothing if it cannot be read or
/// is empty.
fn load_from_file(model_path: &Path) -> Vec<u8> {
    std::fs::read(model_path).unwrap_or_default()
}

/// `base::ImportantFileWriter::WriteFileAtomically`: writes the data to a
/// temporary file next to `model_path`, and renames it over `model_path`.
fn save_to_file(model_path: &Path, model_data: &[u8]) -> bool {
    let mut tmp_name = model_path.as_os_str().to_owned();
    tmp_name.push(".tmp");
    let tmp_path = PathBuf::from(tmp_name);
    let written = std::fs::File::create(&tmp_path).and_then(|mut file| {
        file.write_all(model_data)?;
        file.sync_all()
    });
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
        return false;
    }
    if std::fs::rename(&tmp_path, model_path).is_err() {
        let _ = std::fs::remove_file(&tmp_path);
        return false;
    }
    true
}

/// `base::HexEncodeLower`.
fn hex_encode_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
