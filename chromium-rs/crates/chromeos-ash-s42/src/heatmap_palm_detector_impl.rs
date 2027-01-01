// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/heatmap/heatmap_palm_detector_impl.h` and
//! `.cc`: the client of the heatmap palm detection service of the machine
//! learning service. It also gives the palm detection results to the touch
//! event code through [`HeatmapPalmDetector`].
//!
//! The C++ `OneShotTimer` is a task of the [`TaskQueue`]: the reconnect timer
//! posts its task with a delay, and a restart cancels the pending one. The
//! `Remote` and `Receiver` of the C++ class are `mojo` pipes of
//! `chromium_mojom::bindings`. The client receiver's target and every callback
//! hold a `Weak` reference to the detector state, so the pipes do not keep the
//! detector alive.
//!
//! The machine learning service connection is the `ServiceConnection` of
//! `chromeos_components_s2`. Its real instance is made by the
//! `create_real_instance` function that the owner passes to
//! [`HeatmapPalmDetectorImpl::new`], as `ServiceConnection::GetInstance()`
//! does in the C++ code.

use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
use std::rc::{Rc, Weak};

use chromeos_components_s2::ml_service_connection::{get_instance, ServiceConnection};
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::bindings::{pipe, Receiver, Remote};
use chromium_mojom::chromeos::services::machine_learning::public::mojom::heatmap_palm_rejection::{
    CropHeatmap as MojomCropHeatmap, HeatmapPalmRejectionClient, HeatmapPalmRejectionConfig,
    HeatmapProcessedEvent, LoadHeatmapPalmRejectionResult,
};
use chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::MachineLearningService;
use ui_events_s3::heatmap_palm_detector::{CropHeatmap, HeatmapPalmDetector, ModelId, TouchRecord};

/// `kSystemModelDir`.
const SYSTEM_MODEL_DIR: &str = "/opt/google/chrome/ml_models/";
/// `kTimestampDiffThreshold`.
const TIMESTAMP_DIFF_THRESHOLD: TimeDelta = TimeDelta::from_millis(20);
/// `kReconnectInitialDelay`.
const RECONNECT_INITIAL_DELAY: TimeDelta = TimeDelta::from_secs(1);
/// `kReconnectMaxDelay`.
const RECONNECT_MAX_DELAY: TimeDelta = TimeDelta::from_minutes(10);

/// `HeatmapModelMetadata`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct HeatmapModelMetadata {
    model_file: &'static str,
    input_node: u32,
    output_node: u32,
    palm_threshold: f64,
}

/// `GetHeatmapModelMetadata()`: the entry of a supported model. `None` for
/// a model that has no entry in the C++ map.
fn heatmap_model_metadata(model_id: ModelId) -> Option<HeatmapModelMetadata> {
    match model_id {
        ModelId::Rex => Some(HeatmapModelMetadata {
            model_file: "mlservice-model-poncho_palm_rejection-20230907-v0.tflite",
            input_node: 0,
            output_node: 23,
            palm_threshold: 0.6,
        }),
        ModelId::Geralt => Some(HeatmapModelMetadata {
            model_file: "mlservice-model-poncho-palm_rejection_g-20240313-v0.tflite",
            input_node: 0,
            output_node: 21,
            palm_threshold: 0.6,
        }),
        ModelId::NotSupported => None,
    }
}

/// `CanBeMatched`: whether the two times are closer than the threshold.
fn can_be_matched(t1: Time, t2: Time) -> bool {
    let diff = t1 - t2;
    let magnitude = if diff < TimeDelta::ZERO { -diff } else { diff };
    magnitude < TIMESTAMP_DIFF_THRESHOLD
}

/// The state that the callbacks and the timer reach through a `Weak`.
struct Inner {
    queue: TaskQueue,
    create_real_instance: fn() -> Option<Rc<dyn ServiceConnection>>,
    is_ready: bool,
    crop_heatmap: Option<CropHeatmap>,
    model_id: ModelId,
    hidraw_path: Vec<u8>,
    touch_records: VecDeque<TouchRecord>,
    palm_tracking_ids: HashSet<i32>,
    reconnect_delay: TimeDelta,
    delay_timer: Option<TaskId>,
    ml_service: Option<Remote<dyn MachineLearningService>>,
    client: Option<Receiver<dyn HeatmapPalmRejectionClient>>,
}

/// The client that the machine learning service calls. It holds only a
/// `Weak`, so the receiver that it is bound to does not keep the detector.
struct ClientTarget(Weak<RefCell<Inner>>);

impl HeatmapPalmRejectionClient for ClientTarget {
    fn on_heatmap_processed_event(&self, event: HeatmapProcessedEvent) {
        if let Some(shared) = self.0.upgrade() {
            on_heatmap_processed_event(&mut shared.borrow_mut(), &event);
        }
    }
}

/// `HeatmapPalmDetectorImpl`.
pub struct HeatmapPalmDetectorImpl {
    shared: Rc<RefCell<Inner>>,
}

impl HeatmapPalmDetectorImpl {
    /// `HeatmapPalmDetectorImpl()`. The timers and the pipes run on `queue`.
    /// `create_real_instance` makes the service connection when no test fake
    /// is set.
    pub fn new(
        queue: TaskQueue,
        create_real_instance: fn() -> Option<Rc<dyn ServiceConnection>>,
    ) -> Self {
        Self {
            shared: Rc::new(RefCell::new(Inner {
                queue,
                create_real_instance,
                is_ready: false,
                crop_heatmap: None,
                model_id: ModelId::NotSupported,
                hidraw_path: Vec::new(),
                touch_records: VecDeque::new(),
                palm_tracking_ids: HashSet::new(),
                reconnect_delay: RECONNECT_INITIAL_DELAY,
                delay_timer: None,
                ml_service: None,
                client: None,
            })),
        }
    }
}

impl Drop for HeatmapPalmDetectorImpl {
    /// The C++ timer is destroyed with the object, so its task is cancelled.
    fn drop(&mut self) {
        let (queue, timer) = {
            let mut inner = self.shared.borrow_mut();
            (inner.queue.clone(), inner.delay_timer.take())
        };
        if let Some(timer) = timer {
            queue.cancel(timer);
        }
    }
}

impl HeatmapPalmDetector for HeatmapPalmDetectorImpl {
    fn start(&mut self, model_id: ModelId, hidraw_path: &[u8], crop_heatmap: Option<CropHeatmap>) {
        start(&self.shared, model_id, hidraw_path.to_vec(), crop_heatmap);
    }

    fn is_palm(&self, tracking_id: i32) -> bool {
        self.shared
            .borrow()
            .palm_tracking_ids
            .contains(&tracking_id)
    }

    fn is_ready(&self) -> bool {
        self.shared.borrow().is_ready
    }

    fn add_touch_record(&mut self, timestamp: Time, tracking_ids: &[i32]) {
        self.shared
            .borrow_mut()
            .touch_records
            .push_back(TouchRecord::new(timestamp, tracking_ids));
    }

    fn remove_touch(&mut self, tracking_id: i32) {
        self.shared
            .borrow_mut()
            .palm_tracking_ids
            .remove(&tracking_id);
    }
}

/// `HeatmapPalmDetectorImpl::Start`. The stored model, path and crop are set
/// first, as in the C++ code. The reconnect timer calls this again with them.
fn start(
    shared: &Rc<RefCell<Inner>>,
    model_id: ModelId,
    hidraw_path: Vec<u8>,
    crop_heatmap: Option<CropHeatmap>,
) {
    let create_real_instance = {
        let mut inner = shared.borrow_mut();
        inner.crop_heatmap = crop_heatmap;
        inner.model_id = model_id;
        inner.hidraw_path = hidraw_path.clone();
        inner.create_real_instance
    };
    // An unknown model id is refused. The C++ code logs an error here.
    let Some(metadata) = heatmap_model_metadata(model_id) else {
        return;
    };
    // The mojo `string` of the device path is UTF-8 text. A path that is not
    // UTF-8 is refused here, so that no request is sent for it.
    let Ok(hidraw_device) = String::from_utf8(hidraw_path) else {
        return;
    };

    let config = HeatmapPalmRejectionConfig {
        tf_model_path: format!("{SYSTEM_MODEL_DIR}{}", metadata.model_file),
        heatmap_hidraw_device: hidraw_device,
        input_node: metadata.input_node,
        output_node: metadata.output_node,
        palm_threshold: metadata.palm_threshold,
        crop_heatmap: crop_heatmap_of(&crop_heatmap),
    };

    let needs_service = shared.borrow().ml_service.is_none();
    if needs_service {
        let queue = shared.borrow().queue.clone();
        let Some(connection) = get_instance(create_real_instance) else {
            return;
        };
        let (service_remote, service_receiver) = pipe::<dyn MachineLearningService>(&queue);
        connection.bind_machine_learning_service(service_receiver);
        shared.borrow_mut().ml_service = Some(service_remote.bind());
    }

    let weak = Rc::downgrade(shared);
    {
        let inner = shared.borrow();
        if let Some(service) = &inner.ml_service {
            let weak = weak.clone();
            service.set_disconnect_handler(move || {
                if let Some(shared) = weak.upgrade() {
                    on_connection_error(&shared);
                }
            });
        }
    }

    let queue = shared.borrow().queue.clone();
    let (client_remote, client_receiver) = pipe::<dyn HeatmapPalmRejectionClient>(&queue);
    let target: Rc<dyn HeatmapPalmRejectionClient> = Rc::new(ClientTarget(weak.clone()));
    // Replacing the receiver closes an earlier pipe, as `BindNewPipeAndPassRemote`.
    let old_client = shared
        .borrow_mut()
        .client
        .replace(client_receiver.bind(target));
    drop(old_client);

    let callback_weak = weak;
    let inner = shared.borrow();
    if let Some(service) = &inner.ml_service {
        service.call(move |service| {
            service.load_heatmap_palm_rejection(
                config,
                client_remote,
                Box::new(move |result| {
                    if let Some(shared) = callback_weak.upgrade() {
                        on_load_heatmap_palm_rejection(&shared, result);
                    }
                }),
            );
        });
    }
}

/// `MojomCropHeatmap` of the stored crop, with the C++ narrowing to `uint8`.
fn crop_heatmap_of(crop: &Option<CropHeatmap>) -> Option<MojomCropHeatmap> {
    crop.as_ref().map(|crop| MojomCropHeatmap {
        bottom_crop: crop.bottom_crop as u8,
        left_crop: crop.left_crop as u8,
        right_crop: crop.right_crop as u8,
        top_crop: crop.top_crop as u8,
    })
}

/// `OnConnectionError`: drops the connection, clears the state and schedules
/// the next `Start` with the current delay. The delay then doubles up to the
/// maximum.
fn on_connection_error(shared: &Rc<RefCell<Inner>>) {
    let (service, client, queue, delay, model_id, hidraw_path, crop) = {
        let mut inner = shared.borrow_mut();
        inner.is_ready = false;
        inner.touch_records.clear();
        inner.palm_tracking_ids.clear();
        let delay = inner.reconnect_delay;
        if inner.reconnect_delay < RECONNECT_MAX_DELAY {
            // Exponential backoff with a maximum.
            inner.reconnect_delay = inner.reconnect_delay.mul(2);
        }
        (
            inner.ml_service.take(),
            inner.client.take(),
            inner.queue.clone(),
            delay,
            inner.model_id,
            inner.hidraw_path.clone(),
            inner.crop_heatmap,
        )
    };
    // The pipes close outside the borrow.
    drop(service);
    drop(client);

    let weak = Rc::downgrade(shared);
    let timer = queue.post_delayed(delay, move || {
        if let Some(shared) = weak.upgrade() {
            shared.borrow_mut().delay_timer = None;
            start(&shared, model_id, hidraw_path, crop);
        }
    });
    let previous = shared.borrow_mut().delay_timer.replace(timer);
    if let Some(previous) = previous {
        queue.cancel(previous);
    }
}

/// `OnLoadHeatmapPalmRejection`.
fn on_load_heatmap_palm_rejection(
    shared: &Rc<RefCell<Inner>>,
    result: LoadHeatmapPalmRejectionResult,
) {
    let mut inner = shared.borrow_mut();
    inner.reconnect_delay = RECONNECT_INITIAL_DELAY;
    if result == LoadHeatmapPalmRejectionResult::OK {
        inner.touch_records.clear();
        inner.palm_tracking_ids.clear();
        inner.is_ready = true;
    }
}

/// `OnHeatmapProcessedEvent`: matches the result to the closest touch record
/// within the threshold, and marks its touches as palms if the result says so.
fn on_heatmap_processed_event(inner: &mut Inner, event: &HeatmapProcessedEvent) {
    let Some(first) = inner.touch_records.front() else {
        return;
    };
    let mut best_match = first.clone();
    if best_match.timestamp > event.timestamp {
        if can_be_matched(best_match.timestamp, event.timestamp) {
            inner.touch_records.pop_front();
        } else {
            // Cannot find a matching record.
            return;
        }
    } else {
        // Find the last record which is before the heatmap data.
        while let Some(front) = inner.touch_records.front() {
            if front.timestamp >= event.timestamp {
                break;
            }
            best_match = front.clone();
            inner.touch_records.pop_front();
        }
        // Check if the next record is a better match.
        if let Some(next) = inner.touch_records.front() {
            if next.timestamp - event.timestamp < event.timestamp - best_match.timestamp
                && can_be_matched(next.timestamp, event.timestamp)
            {
                best_match = next.clone();
                inner.touch_records.pop_front();
            }
        }
        if !can_be_matched(best_match.timestamp, event.timestamp) {
            // Cannot find a matching record.
            return;
        }
    }
    if event.is_palm {
        inner.palm_tracking_ids.extend(best_match.tracking_ids);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_components_s2::ml_service_connection::use_fake_service_connection_for_testing;
    use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
    use chromium_mojom::chromeos::services::machine_learning::public::mojom::{
        document_scanner::{DocumentScanner, DocumentScannerConfig},
        grammar_checker::GrammarChecker,
        handwriting_recognizer::{
            HandwritingRecognizer, HandwritingRecognizerSpec, LoadHandwritingModelResult,
        },
        image_content_annotation::{ImageAnnotatorConfig, ImageContentAnnotator},
        machine_learning_service::LoadModelResult,
        model::{BuiltinModelSpec, FlatBufferModelSpec, Model},
        soda::{SodaClient, SodaConfig, SodaRecognizer},
        text_classifier::TextClassifier,
        text_suggester::{TextSuggester, TextSuggesterSpec},
        web_platform_handwriting::{
            HandwritingModelConstraint, HandwritingRecognizer as WebPlatformHandwritingRecognizer,
        },
    };

    /// `TestTime`: `base::Time::FromMillisecondsSinceUnixEpoch`.
    fn test_time(millis: i64) -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_millis(millis)
    }

    /// The machine learning service of the C++ fake. It keeps the client of
    /// the heatmap palm rejection, so that a test can send it events.
    #[derive(Default)]
    struct FakeService {
        client: RefCell<Option<Remote<dyn HeatmapPalmRejectionClient>>>,
    }

    impl MachineLearningService for FakeService {
        fn clone(&self, _receiver: PendingReceiver<dyn MachineLearningService>) {}

        fn load_builtin_model(
            &self,
            _spec: BuiltinModelSpec,
            _receiver: PendingReceiver<dyn Model>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }

        fn load_flat_buffer_model(
            &self,
            _spec: FlatBufferModelSpec,
            _receiver: PendingReceiver<dyn Model>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }

        fn load_text_classifier(
            &self,
            _receiver: PendingReceiver<dyn TextClassifier>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }

        fn load_handwriting_model(
            &self,
            _spec: HandwritingRecognizerSpec,
            _receiver: PendingReceiver<dyn HandwritingRecognizer>,
            _callback: Box<dyn FnOnce(LoadHandwritingModelResult)>,
        ) {
        }

        fn load_speech_recognizer(
            &self,
            _config: SodaConfig,
            _soda_client: PendingRemote<dyn SodaClient>,
            _soda_recognizer: PendingReceiver<dyn SodaRecognizer>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }

        fn load_grammar_checker(
            &self,
            _receiver: PendingReceiver<dyn GrammarChecker>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }

        fn load_text_suggester(
            &self,
            _receiver: PendingReceiver<dyn TextSuggester>,
            _spec: Option<TextSuggesterSpec>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }

        fn load_web_platform_handwriting_model(
            &self,
            _constraint: HandwritingModelConstraint,
            _receiver: PendingReceiver<dyn WebPlatformHandwritingRecognizer>,
            _callback: Box<dyn FnOnce(LoadHandwritingModelResult)>,
        ) {
        }

        fn load_document_scanner(
            &self,
            _receiver: PendingReceiver<dyn DocumentScanner>,
            _config: Option<DocumentScannerConfig>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }

        fn load_image_annotator(
            &self,
            _config: ImageAnnotatorConfig,
            _receiver: PendingReceiver<dyn ImageContentAnnotator>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }

        fn load_heatmap_palm_rejection(
            &self,
            _config: HeatmapPalmRejectionConfig,
            client: PendingRemote<dyn HeatmapPalmRejectionClient>,
            callback: Box<dyn FnOnce(LoadHeatmapPalmRejectionResult)>,
        ) {
            *self.client.borrow_mut() = Some(client.bind());
            callback(LoadHeatmapPalmRejectionResult::OK);
        }

        fn removed_4(
            &self,
            _spec: HandwritingRecognizerSpec,
            _receiver: PendingReceiver<dyn HandwritingRecognizer>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }
    }

    /// The `FakeServiceConnectionImpl` of the C++ test: it binds every
    /// machine learning receiver to the fake service, and keeps the pipes.
    struct FakeConnection {
        service: Rc<FakeService>,
        bound: RefCell<Vec<Receiver<dyn MachineLearningService>>>,
    }

    impl ServiceConnection for FakeConnection {
        fn get_machine_learning_service(&self) -> &dyn MachineLearningService {
            self.service.as_ref()
        }

        fn bind_machine_learning_service(
            &self,
            receiver: PendingReceiver<dyn MachineLearningService>,
        ) {
            let target = Rc::clone(&self.service) as Rc<dyn MachineLearningService>;
            self.bound.borrow_mut().push(receiver.bind(target));
        }

        fn initialize(&self) {}
    }

    struct Setup {
        queue: TaskQueue,
        service: Rc<FakeService>,
        // Keeps the connection alive: the test override holds only a `Weak`.
        _connection: Rc<FakeConnection>,
        detector: HeatmapPalmDetectorImpl,
    }

    /// The `SetUp` of the C++ fixture: starts the detector with the fake
    /// connection and waits until it is ready.
    fn setup() -> Setup {
        let queue = TaskQueue::default();
        let service = Rc::new(FakeService::default());
        let connection = Rc::new(FakeConnection {
            service: Rc::clone(&service),
            bound: RefCell::default(),
        });
        let as_dyn = Rc::clone(&connection) as Rc<dyn ServiceConnection>;
        use_fake_service_connection_for_testing(Some(&as_dyn));

        let mut detector = HeatmapPalmDetectorImpl::new(queue.clone(), || None);
        assert!(!detector.is_ready());
        detector.start(ModelId::Rex, b"/dev/hidraw0", None);
        queue.run_until_idle();
        assert!(detector.is_ready());

        Setup {
            queue,
            service,
            _connection: connection,
            detector,
        }
    }

    /// Sends a heatmap processed event to the detector through the client.
    fn send_heatmap_event(setup: &Setup, timestamp: Time, is_palm: bool) {
        {
            let client = setup.service.client.borrow();
            let client = client.as_ref().expect("the client is bound");
            client.call(move |client| {
                client.on_heatmap_processed_event(HeatmapProcessedEvent { timestamp, is_palm });
            });
        }
        setup.queue.run_until_idle();
    }

    #[test]
    fn detects_palm() {
        let mut setup = setup();
        setup.detector.add_touch_record(test_time(40), &[0]);
        setup.detector.add_touch_record(test_time(50), &[1]);
        send_heatmap_event(&setup, test_time(52), true);
        assert!(!setup.detector.is_palm(0));
        assert!(setup.detector.is_palm(1));
    }

    #[test]
    fn matches_closest_record() {
        let mut setup = setup();
        setup.detector.add_touch_record(test_time(40), &[0]);
        setup.detector.add_touch_record(test_time(50), &[1]);
        send_heatmap_event(&setup, test_time(46), true);
        assert!(!setup.detector.is_palm(0));
        assert!(setup.detector.is_palm(1));
    }

    #[test]
    fn does_not_match_faraway_record_even_if_it_is_closest() {
        let mut setup = setup();
        setup.detector.add_touch_record(test_time(40), &[0]);
        setup.detector.add_touch_record(test_time(100), &[1]);
        send_heatmap_event(&setup, test_time(70), true);
        assert!(!setup.detector.is_palm(0));
        assert!(!setup.detector.is_palm(1));
    }
}
