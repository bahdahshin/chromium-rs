// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/search/local_image_search/image_content_annotator.h`
//! and `.cc`.
//!
//! The C++ connects to the machine learning service through
//! `chromeos::machine_learning::ServiceConnection`, which is not ported. Its one
//! call is the trait [`MachineLearningServiceConnection`]. The UMA histograms
//! are recorded into the [`Histograms`] that the caller passes, as
//! `search_utils::LogIcaUma` takes them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chrome_browser_s1::search_utils::{log_ica_uma, IcaStatus};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, Remote};
use chromium_mojom::chromeos::services::machine_learning::public::mojom::image_content_annotation::{
    ImageAnnotationResult, ImageAnnotatorConfig, ImageContentAnnotator as ImageContentAnnotatorMojom,
};
use chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::{
    LoadModelResult, MachineLearningService,
};
use chromium_mojom::mojo::public::mojom::base::shared_memory::ReadOnlySharedMemoryRegion;

/// `ServiceConnection`: the connection to the machine learning service. Only
/// its binding call is used here.
pub trait MachineLearningServiceConnection {
    /// `ServiceConnection::BindMachineLearningService`.
    fn bind_machine_learning_service(&self, receiver: PendingReceiver<dyn MachineLearningService>);
}

/// The result of the load, as recorded in
/// `Apps.AppList.AnnotationStorage.ImageAnnotationWorker.ImageContentAnnotator.Status`.
/// These values are persisted to logs, so they are not renumbered. The C++
/// enum also has `kFeatureNotSupportedError = 3`, which is never logged: that
/// result is a `NOTREACHED` in the C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Ok = 0,
    ModelSpecError = 1,
    LoadModelError = 2,
    LanguageNotSupportedError = 4,
}

const STATUS_HISTOGRAM: &str =
    "Apps.AppList.AnnotationStorage.ImageAnnotationWorker.ImageContentAnnotator.Status";
const NUMBER_OF_RETRIES_HISTOGRAM: &str =
    "Apps.AppList.AnnotationStorage.ImageAnnotationWorker.ImageContentAnnotator.NumberOfRetries";

fn log_status_uma(histograms: &Histograms, status: Status) {
    histograms.record(STATUS_HISTOGRAM, status as i64);
}

/// The handle value that mojo uses for an invalid handle.
fn region_is_valid(region: &ReadOnlySharedMemoryRegion) -> bool {
    region.buffer.0 != 0
}

/// The state that the callbacks of the annotator share.
struct Inner {
    connection: Rc<dyn MachineLearningServiceConnection>,
    histograms: Histograms,
    task_queue: TaskQueue,
    ml_service: RefCell<Option<Remote<dyn MachineLearningService>>>,
    image_content_annotator: RefCell<Option<Remote<dyn ImageContentAnnotatorMojom>>>,
    ica_dlc_initialized: Rc<Cell<bool>>,
    num_retries_passed: Rc<Cell<i32>>,
    // Called when `image_content_annotator` is disconnected.
    ica_disconnected_callback: Box<dyn Fn()>,
}

/// `app_list::ImageContentAnnotator`: annotates encoded images with the image
/// content annotation service.
pub struct ImageContentAnnotator {
    inner: Rc<Inner>,
}

impl ImageContentAnnotator {
    /// `ImageContentAnnotator::ImageContentAnnotator`. `callback` runs when the
    /// annotator is disconnected, and `histograms` receives the UMA values.
    pub fn new(
        connection: Rc<dyn MachineLearningServiceConnection>,
        histograms: Histograms,
        task_queue: TaskQueue,
        callback: Box<dyn Fn()>,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                connection,
                histograms,
                task_queue,
                ml_service: RefCell::new(None),
                image_content_annotator: RefCell::new(None),
                ica_dlc_initialized: Rc::new(Cell::new(false)),
                num_retries_passed: Rc::new(Cell::new(0)),
                ica_disconnected_callback: callback,
            }),
        }
    }

    /// `ImageContentAnnotator::IsDlcInitialized`.
    pub fn is_dlc_initialized(&self) -> bool {
        self.inner.ica_dlc_initialized.get()
    }

    /// `ImageContentAnnotator::set_num_retries_passed`. Only for debugging.
    pub fn set_num_retries_passed(&self, num: i32) {
        self.inner.num_retries_passed.set(num);
    }

    /// `ImageContentAnnotator::EnsureAnnotatorIsConnected`.
    pub fn ensure_annotator_is_connected(&self) {
        let inner = &self.inner;
        let ml_service_bound = inner
            .ml_service
            .borrow()
            .as_ref()
            .is_some_and(Remote::is_connected);
        let annotator_bound = inner
            .image_content_annotator
            .borrow()
            .as_ref()
            .is_some_and(Remote::is_connected);
        if ml_service_bound && annotator_bound {
            return;
        }

        if !ml_service_bound {
            let (pending_remote, pending_receiver) =
                pipe::<dyn MachineLearningService>(&inner.task_queue);
            inner
                .connection
                .bind_machine_learning_service(pending_receiver);
            *inner.ml_service.borrow_mut() = Some(pending_remote.bind());
        }

        if !annotator_bound {
            connect_to_image_annotator(inner);
            let weak = Rc::downgrade(inner);
            if let Some(remote) = inner.image_content_annotator.borrow().as_ref() {
                remote.set_disconnect_handler(move || {
                    if let Some(inner) = weak.upgrade() {
                        on_ica_disconnected(&inner);
                    }
                });
            }
        }
    }

    /// `ImageContentAnnotator::DisconnectAnnotator`.
    pub fn disconnect_annotator(&self) {
        *self.inner.image_content_annotator.borrow_mut() = None;
    }

    /// `ImageContentAnnotator::AnnotateEncodedImage`. The callback is not run
    /// when `region` is invalid, as in the C++.
    pub fn annotate_encoded_image(
        &self,
        region: ReadOnlySharedMemoryRegion,
        callback: Box<dyn FnOnce(ImageAnnotationResult)>,
    ) {
        log_ica_uma(&self.inner.histograms, IcaStatus::AnnotateStart);
        if !region_is_valid(&region) {
            log_ica_uma(&self.inner.histograms, IcaStatus::MappedRegionInvalid);
            // Tells the image annotation worker.
            (self.inner.ica_disconnected_callback)();
            return;
        }

        self.ensure_annotator_is_connected();
        log_ica_uma(&self.inner.histograms, IcaStatus::RequestSent);
        if let Some(remote) = self.inner.image_content_annotator.borrow().as_ref() {
            remote.call(move |annotator| annotator.annotate_encoded_image(region, callback));
        }
    }
}

/// `ImageContentAnnotator::ConnectToImageAnnotator`.
fn connect_to_image_annotator(inner: &Rc<Inner>) {
    let config = ImageAnnotatorConfig {
        locale: "en-US".to_owned(),
    };

    let (pending_remote, pending_receiver) =
        pipe::<dyn ImageContentAnnotatorMojom>(&inner.task_queue);
    *inner.image_content_annotator.borrow_mut() = Some(pending_remote.bind());

    let ica_dlc_initialized = inner.ica_dlc_initialized.clone();
    let num_retries_passed = inner.num_retries_passed.clone();
    let histograms = inner.histograms.clone();
    let callback = Box::new(move |result: LoadModelResult| {
        load_image_annotator_done(
            &histograms,
            &ica_dlc_initialized,
            &num_retries_passed,
            result,
        );
    });
    if let Some(ml_service) = inner.ml_service.borrow().as_ref() {
        ml_service.call(move |service| {
            service.load_image_annotator(config, pending_receiver, callback);
        });
    }
}

/// The reply of `LoadImageAnnotator`.
///
/// # Panics
///
/// Panics on a result that the port does not know, as the C++ `NOTREACHED`
/// does.
fn load_image_annotator_done(
    histograms: &Histograms,
    ica_dlc_initialized: &Cell<bool>,
    num_retries_passed: &Cell<i32>,
    result: LoadModelResult,
) {
    match result {
        LoadModelResult::OK => {
            log_status_uma(histograms, Status::Ok);
            // Tracks how many retries have been done before the DLC is ready.
            histograms.record(
                NUMBER_OF_RETRIES_HISTOGRAM,
                i64::from(num_retries_passed.get()),
            );
            ica_dlc_initialized.set(true);
            return;
        }
        LoadModelResult::MODEL_SPEC_ERROR => {
            log_status_uma(histograms, Status::ModelSpecError);
        }
        LoadModelResult::LOAD_MODEL_ERROR => {
            log_status_uma(histograms, Status::LoadModelError);
        }
        LoadModelResult::LANGUAGE_NOT_SUPPORTED_ERROR => {
            log_status_uma(histograms, Status::LanguageNotSupportedError);
        }
        LoadModelResult::FEATURE_NOT_SUPPORTED_ERROR => {
            panic!("Implement logging for new error codes.");
        }
    }
    ica_dlc_initialized.set(false);
}

/// `ImageContentAnnotator::OnIcaDisconnected`.
fn on_ica_disconnected(inner: &Inner) {
    *inner.image_content_annotator.borrow_mut() = None;
    // Tells the image annotation worker that the annotator is disconnected.
    (inner.ica_disconnected_callback)();
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use chromium_mojom::bindings::Handle;

    use super::*;

    const ICA_STATUS_HISTOGRAM: &str = "Apps.AppList.AnnotationStorage.IcaStatus";

    /// Counts the bindings of the machine learning service. The service keeps
    /// the receivers, as the real service does.
    #[derive(Default)]
    struct FakeConnection {
        binds: Cell<usize>,
        receivers: RefCell<Vec<PendingReceiver<dyn MachineLearningService>>>,
    }

    impl MachineLearningServiceConnection for FakeConnection {
        fn bind_machine_learning_service(
            &self,
            receiver: PendingReceiver<dyn MachineLearningService>,
        ) {
            self.binds.set(self.binds.get() + 1);
            self.receivers.borrow_mut().push(receiver);
        }
    }

    fn make_annotator(
        connection: &Rc<FakeConnection>,
        histograms: &Histograms,
        disconnected: &Rc<Cell<usize>>,
    ) -> ImageContentAnnotator {
        let disconnected = disconnected.clone();
        ImageContentAnnotator::new(
            connection.clone(),
            histograms.clone(),
            TaskQueue::default(),
            Box::new(move || disconnected.set(disconnected.get() + 1)),
        )
    }

    fn region(handle: u64) -> ReadOnlySharedMemoryRegion {
        ReadOnlySharedMemoryRegion {
            buffer: Handle(handle),
        }
    }

    #[test]
    fn invalid_region_reports_and_does_not_connect() {
        let connection = Rc::new(FakeConnection::default());
        let histograms = Histograms::default();
        let disconnected = Rc::new(Cell::new(0));
        let annotator = make_annotator(&connection, &histograms, &disconnected);

        annotator.annotate_encoded_image(region(0), Box::new(|_| panic!("not called")));

        assert_eq!(
            1,
            histograms.count(ICA_STATUS_HISTOGRAM, IcaStatus::AnnotateStart as i64)
        );
        assert_eq!(
            1,
            histograms.count(ICA_STATUS_HISTOGRAM, IcaStatus::MappedRegionInvalid as i64)
        );
        assert_eq!(1, disconnected.get());
        assert_eq!(0, connection.binds.get());
        assert!(!annotator.is_dlc_initialized());
    }

    #[test]
    fn valid_region_binds_the_service_once() {
        let connection = Rc::new(FakeConnection::default());
        let histograms = Histograms::default();
        let disconnected = Rc::new(Cell::new(0));
        let annotator = make_annotator(&connection, &histograms, &disconnected);

        annotator.annotate_encoded_image(region(5), Box::new(|_| {}));
        annotator.ensure_annotator_is_connected();

        assert_eq!(
            1,
            histograms.count(ICA_STATUS_HISTOGRAM, IcaStatus::RequestSent as i64)
        );
        assert_eq!(1, connection.binds.get());
        assert_eq!(0, disconnected.get());
        assert!(!annotator.is_dlc_initialized());
    }

    #[test]
    fn load_ok_marks_the_dlc_initialized_and_records_retries() {
        let histograms = Histograms::default();
        let initialized = Cell::new(false);
        let retries = Cell::new(3);
        load_image_annotator_done(&histograms, &initialized, &retries, LoadModelResult::OK);
        assert!(initialized.get());
        assert_eq!(1, histograms.count(STATUS_HISTOGRAM, Status::Ok as i64));
        assert_eq!(vec![3], histograms.samples(NUMBER_OF_RETRIES_HISTOGRAM));
    }

    #[test]
    fn load_errors_record_their_status() {
        let histograms = Histograms::default();
        let initialized = Cell::new(true);
        let retries = Cell::new(0);
        load_image_annotator_done(
            &histograms,
            &initialized,
            &retries,
            LoadModelResult::LOAD_MODEL_ERROR,
        );
        assert!(!initialized.get());
        assert_eq!(
            1,
            histograms.count(STATUS_HISTOGRAM, Status::LoadModelError as i64)
        );
        assert!(histograms.samples(NUMBER_OF_RETRIES_HISTOGRAM).is_empty());

        load_image_annotator_done(
            &histograms,
            &initialized,
            &retries,
            LoadModelResult::LANGUAGE_NOT_SUPPORTED_ERROR,
        );
        assert_eq!(
            1,
            histograms.count(STATUS_HISTOGRAM, Status::LanguageNotSupportedError as i64)
        );
        load_image_annotator_done(
            &histograms,
            &initialized,
            &retries,
            LoadModelResult::MODEL_SPEC_ERROR,
        );
        assert_eq!(
            1,
            histograms.count(STATUS_HISTOGRAM, Status::ModelSpecError as i64)
        );
    }

    #[test]
    #[should_panic(expected = "Implement logging for new error codes.")]
    fn feature_not_supported_is_not_handled() {
        let histograms = Histograms::default();
        load_image_annotator_done(
            &histograms,
            &Cell::new(false),
            &Cell::new(0),
            LoadModelResult::FEATURE_NOT_SUPPORTED_ERROR,
        );
    }

    #[test]
    fn a_handle_of_zero_is_invalid() {
        assert!(!region_is_valid(&region(0)));
        assert!(region_is_valid(&region(1)));
    }
}
