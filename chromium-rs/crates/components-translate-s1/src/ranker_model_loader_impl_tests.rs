// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/translate/core/browser/ranker_model_loader_impl_unittest.cc`.
//!
//! The C++ uses `TestURLLoaderFactory` and `base::test::TaskEnvironment`. Here
//! the fake factory replies through the `TaskQueue`, and the test runs the queue
//! until it is idle, in place of `RunUntilIdle()`.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use crypto_s1::reference::ReferencePrimitives;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::ranker_model::RankerModel;
use crate::ranker_model_loader::RankerModelLoader;
use crate::ranker_model_loader::RankerModelStatus;
use crate::ranker_model_loader_impl::RankerModelLoaderImpl;
use crate::ranker_url_fetcher::RankerUrlLoaderFactory;
use crate::translate_ranker_proto::{
    RankerModelMetadata, RankerModelProto, TranslateRankerModel,
    TranslateRankerModel_TranslateLogisticRegressionModel,
};

const INVALID_MODEL_DATA: &[u8] = b"not a valid model";
const HISTOGRAM_PREFIX: &str = "RankerModelLoaderImplTest";

/// `base::ScopedTempDir`: a directory that is removed when the value is dropped.
struct ScopedTempDir(PathBuf);

impl ScopedTempDir {
    fn new() -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "translate-ranker-loader-{}-{count}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("the test temp dir is created");
        Self(path)
    }
}

impl Drop for ScopedTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn spec_of(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn in_seconds(t: Time) -> i64 {
    (t - Time::default()).in_secs()
}

/// `TestURLLoaderFactory`: gives the responses that were added for a URL.
/// A URL with no response is never answered, as in the C++.
struct FakeLoaderFactory {
    queue: Rc<TaskQueue>,
    /// The body of each URL, or `None` for a failed request.
    responses: RefCell<HashMap<String, Option<Vec<u8>>>>,
}

impl FakeLoaderFactory {
    fn add_response(&self, url: &GURL, body: Option<&[u8]>) {
        self.responses
            .borrow_mut()
            .insert(spec_of(url), body.map(<[u8]>::to_vec));
    }
}

impl RankerUrlLoaderFactory for FakeLoaderFactory {
    fn download_to_string(&self, url: &GURL, callback: Box<dyn FnOnce(Option<Vec<u8>>)>) {
        let response = self.responses.borrow().get(&spec_of(url)).cloned();
        if let Some(response) = response {
            self.queue.post(move || callback(response));
        }
    }
}

/// What the loader calls back with: the models that were validated, the
/// models that were made available, and the responses of the validator.
#[derive(Default)]
struct Recorder {
    validate_responses: RefCell<VecDeque<RankerModelStatus>>,
    validated_models: RefCell<Vec<RankerModel>>,
    available_models: RefCell<Vec<RankerModel>>,
}

/// `RankerModelLoaderImplTest`.
struct Fixture {
    queue: Rc<TaskQueue>,
    histograms: Histograms,
    loader_factory: Rc<FakeLoaderFactory>,
    recorder: Rc<Recorder>,
    temp_dir: ScopedTempDir,
    local_model_path: PathBuf,
    expired_model_path: PathBuf,
    invalid_model_path: PathBuf,
    remote_model_url: GURL,
    invalid_model_url: GURL,
    failed_model_url: GURL,
    model_sha256: String,
    remote_model: RankerModel,
    local_model: RankerModel,
    expired_model: RankerModel,
}

impl Fixture {
    /// `SetUp()`.
    fn new() -> Self {
        let queue = Rc::new(TaskQueue::default());
        let temp_dir = ScopedTempDir::new();
        let local_model_path = temp_dir.0.join("local_model.bin");
        let expired_model_path = temp_dir.0.join("expired_model.bin");
        let invalid_model_path = temp_dir.0.join("invalid_model.bin");
        let mut fixture = Self {
            loader_factory: Rc::new(FakeLoaderFactory {
                queue: Rc::clone(&queue),
                responses: RefCell::new(HashMap::new()),
            }),
            queue,
            histograms: Histograms::default(),
            recorder: Rc::new(Recorder::default()),
            temp_dir,
            local_model_path,
            expired_model_path,
            invalid_model_path,
            remote_model_url: gurl("https://some.url.net/good.model.bin"),
            invalid_model_url: gurl("https://some.url.net/bad.model.bin"),
            failed_model_url: gurl("https://some.url.net/fail"),
            model_sha256: String::new(),
            remote_model: RankerModel::new(),
            local_model: RankerModel::new(),
            expired_model: RankerModel::new(),
        };
        fixture.init_remote_models();
        fixture.init_local_models();
        fixture
    }

    /// `InitRemoteModels`.
    fn init_remote_models(&mut self) {
        let mut remote_model = RankerModel::new();
        Self::init_model(
            &self.remote_model_url,
            Time::default(),
            TimeDelta::default(),
            &mut remote_model,
        );
        let remote_model_data = remote_model.serialize_as_string();
        self.model_sha256 = hex_lower(&sha256(&ReferencePrimitives, &remote_model_data));
        self.remote_model = remote_model;
        self.loader_factory
            .add_response(&self.remote_model_url, Some(&remote_model_data));
        self.loader_factory
            .add_response(&self.invalid_model_url, Some(INVALID_MODEL_DATA));
        self.loader_factory
            .add_response(&self.failed_model_url, None);
    }

    /// `InitLocalModels`.
    fn init_local_models(&mut self) {
        let now = crate::wall_clock_now();
        let days_30 = TimeDelta::from_days(30);
        let days_60 = TimeDelta::from_days(60);
        Self::init_model(&self.remote_model_url, now, days_30, &mut self.local_model);
        Self::init_model(
            &self.remote_model_url,
            now - days_60,
            days_30,
            &mut self.expired_model,
        );
        Self::save_model(&self.local_model, &self.local_model_path);
        Self::save_model(&self.expired_model, &self.expired_model_path);
        std::fs::write(&self.invalid_model_path, INVALID_MODEL_DATA)
            .expect("the invalid model is written");
    }

    /// `InitModel`.
    fn init_model(
        model_url: &GURL,
        last_modified: Time,
        cache_duration: TimeDelta,
        model: &mut RankerModel,
    ) {
        let mut metadata = RankerModelMetadata::default();
        if !model_url.is_empty() {
            metadata.source = Some(spec_of(model_url));
        }
        if !last_modified.is_null() {
            metadata.last_modified_sec = Some(in_seconds(last_modified));
        }
        if cache_duration.in_micros() != 0 {
            metadata.cache_duration_sec = Some(cache_duration.in_secs());
        }
        *model.mutable_proto() = RankerModelProto {
            metadata: Some(metadata),
            translate: Some(TranslateRankerModel {
                version: Some(1),
                translate_logistic_regression_model: Some(
                    TranslateRankerModel_TranslateLogisticRegressionModel {
                        bias: Some(0.1),
                        accept_ratio_weight: Some(0.2),
                        decline_ratio_weight: Some(0.3),
                        ignore_ratio_weight: Some(0.4),
                        ..Default::default()
                    },
                ),
                ..Default::default()
            }),
            ..Default::default()
        };
    }

    /// `SaveModel`.
    fn save_model(model: &RankerModel, model_path: &Path) {
        std::fs::write(model_path, model.serialize_as_string()).expect("the model is written");
    }

    /// `DoLoaderTest`: runs the loader for `model_path` and `model_url`, and runs
    /// the queue until it is idle.
    fn do_loader_test(&self, model_path: &Path, model_url: &GURL) {
        let validate_recorder = Rc::clone(&self.recorder);
        let available_recorder = Rc::clone(&self.recorder);
        let loader = RankerModelLoaderImpl::new(
            Box::new(move |model: &RankerModel| {
                validate_recorder
                    .validated_models
                    .borrow_mut()
                    .push(model.clone());
                validate_recorder
                    .validate_responses
                    .borrow_mut()
                    .pop_front()
                    .unwrap_or(RankerModelStatus::Ok)
            }),
            Box::new(move |model: Box<RankerModel>| {
                available_recorder
                    .available_models
                    .borrow_mut()
                    .push(*model);
            }),
            Some(Rc::clone(&self.loader_factory) as Rc<dyn RankerUrlLoaderFactory>),
            model_path.to_path_buf(),
            model_url.clone(),
            self.model_sha256.clone(),
            HISTOGRAM_PREFIX.to_string(),
            Rc::clone(&self.queue),
            self.histograms.clone(),
            Rc::new(ReferencePrimitives) as Rc<dyn Primitives>,
        );
        loader.notify_of_ranker_activity();
        self.queue.run_until_idle();
    }

    fn validated_count(&self) -> usize {
        self.recorder.validated_models.borrow().len()
    }

    fn available_count(&self) -> usize {
        self.recorder.available_models.borrow().len()
    }
}

/// `IsEqual`: the two models serialize to the same bytes.
fn is_equal(m1: &RankerModel, m2: &RankerModel) -> bool {
    m1.serialize_as_string() == m2.serialize_as_string()
}

/// `IsEquivalent`: the two models are equal once their metadata is cleared.
fn is_equivalent(m1: &RankerModel, m2: &RankerModel) -> bool {
    let mut copy_m1 = m1.clone();
    copy_m1.mutable_proto().metadata = Some(RankerModelMetadata::default());
    let mut copy_m2 = m2.clone();
    copy_m2.mutable_proto().metadata = Some(RankerModelMetadata::default());
    is_equal(&copy_m1, &copy_m2)
}

#[test]
fn no_local_or_remote_model() {
    let f = Fixture::new();
    f.do_loader_test(Path::new(""), &gurl(""));
    assert_eq!(0, f.validated_count());
    assert_eq!(0, f.available_count());
}

#[test]
fn bad_local_and_remote_model() {
    let mut f = Fixture::new();
    f.model_sha256 = hex_lower(&sha256(&ReferencePrimitives, INVALID_MODEL_DATA));
    let path = f.invalid_model_path.clone();
    let url = f.invalid_model_url.clone();
    f.do_loader_test(&path, &url);
    assert_eq!(0, f.validated_count());
    assert_eq!(0, f.available_count());
}

#[test]
fn load_from_file_only() {
    let f = Fixture::new();
    let path = f.local_model_path.clone();
    f.do_loader_test(&path, &gurl(""));
    assert_eq!(1, f.validated_count());
    assert_eq!(1, f.available_count());
    assert!(is_equal(
        &f.recorder.validated_models.borrow()[0],
        &f.local_model
    ));
    assert!(is_equal(
        &f.recorder.available_models.borrow()[0],
        &f.local_model
    ));
}

#[test]
fn load_from_file_skips_download() {
    let f = Fixture::new();
    let path = f.local_model_path.clone();
    let url = f.remote_model_url.clone();
    f.do_loader_test(&path, &url);
    assert_eq!(1, f.validated_count());
    assert_eq!(1, f.available_count());
    assert!(is_equal(
        &f.recorder.validated_models.borrow()[0],
        &f.local_model
    ));
    assert!(is_equal(
        &f.recorder.available_models.borrow()[0],
        &f.local_model
    ));
}

#[test]
fn load_from_file_and_bad_url() {
    let f = Fixture::new();
    let path = f.local_model_path.clone();
    let url = f.invalid_model_url.clone();
    f.do_loader_test(&path, &url);
    assert_eq!(1, f.validated_count());
    assert_eq!(1, f.available_count());
    assert!(is_equal(
        &f.recorder.validated_models.borrow()[0],
        &f.local_model
    ));
    assert!(is_equal(
        &f.recorder.available_models.borrow()[0],
        &f.local_model
    ));
}

#[test]
fn load_from_url_only() {
    let f = Fixture::new();
    let url = f.remote_model_url.clone();
    f.do_loader_test(Path::new(""), &url);
    assert_eq!(1, f.validated_count());
    assert_eq!(1, f.available_count());
    assert!(is_equivalent(
        &f.recorder.validated_models.borrow()[0],
        &f.remote_model
    ));
    assert!(is_equivalent(
        &f.recorder.available_models.borrow()[0],
        &f.remote_model
    ));
}

#[test]
fn load_from_url_with_unexpected_hash() {
    let mut f = Fixture::new();
    f.model_sha256 = "0".repeat(64);
    let model_path = f.temp_dir.0.join("new_model.bin");
    let url = f.remote_model_url.clone();
    f.do_loader_test(&model_path, &url);
    assert_eq!(0, f.validated_count());
    assert_eq!(0, f.available_count());
    assert!(!model_path.exists());
    assert_eq!(
        1,
        f.histograms.count(
            "RankerModelLoaderImplTest.Model.Status2",
            RankerModelStatus::ValidationFailed as i64
        )
    );
}

#[test]
fn load_from_expired_file_triggers_download() {
    let f = Fixture::new();
    let path = f.expired_model_path.clone();
    let url = f.remote_model_url.clone();
    f.do_loader_test(&path, &url);
    assert_eq!(2, f.validated_count());
    assert_eq!(2, f.available_count());
    let validated = f.recorder.validated_models.borrow();
    let available = f.recorder.available_models.borrow();
    assert!(is_equivalent(&validated[0], &f.local_model));
    assert!(is_equivalent(&available[0], &f.local_model));
    assert!(is_equivalent(&validated[1], &f.remote_model));
    assert!(is_equivalent(&available[1], &f.remote_model));
}

#[test]
fn load_from_bad_file_triggers_download() {
    let f = Fixture::new();
    let path = f.invalid_model_path.clone();
    let url = f.remote_model_url.clone();
    f.do_loader_test(&path, &url);
    assert_eq!(1, f.validated_count());
    assert_eq!(1, f.available_count());
    assert!(is_equivalent(
        &f.recorder.validated_models.borrow()[0],
        &f.remote_model
    ));
    assert!(is_equivalent(
        &f.recorder.available_models.borrow()[0],
        &f.remote_model
    ));
}

#[test]
fn incompatible_cached_file_triggers_download() {
    let f = Fixture::new();
    f.recorder
        .validate_responses
        .borrow_mut()
        .push_back(RankerModelStatus::Incompatible);
    let path = f.local_model_path.clone();
    let url = f.remote_model_url.clone();
    f.do_loader_test(&path, &url);
    assert_eq!(2, f.validated_count());
    assert_eq!(1, f.available_count());
    let validated = f.recorder.validated_models.borrow();
    let available = f.recorder.available_models.borrow();
    assert!(is_equivalent(&validated[0], &f.local_model));
    assert!(is_equivalent(&validated[1], &f.remote_model));
    assert!(is_equivalent(&available[0], &f.remote_model));
}

#[test]
fn incompatible_downloaded_file_keeps_expired() {
    let f = Fixture::new();
    f.recorder
        .validate_responses
        .borrow_mut()
        .extend([RankerModelStatus::Ok, RankerModelStatus::Incompatible]);
    let path = f.expired_model_path.clone();
    let url = f.remote_model_url.clone();
    f.do_loader_test(&path, &url);
    assert_eq!(2, f.validated_count());
    assert_eq!(1, f.available_count());
    let validated = f.recorder.validated_models.borrow();
    let available = f.recorder.available_models.borrow();
    assert!(is_equivalent(&validated[0], &f.local_model));
    assert!(is_equivalent(&validated[1], &f.remote_model));
    assert!(is_equivalent(&available[0], &f.local_model));
}
