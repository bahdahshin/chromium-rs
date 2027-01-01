// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/handwriting/handwriting_recognizer_impl_cros.{h,cc}`.
//!
//! The recognizer that the renderer uses on ChromeOS. Its renderer end is
//! bound to a receiver that keeps itself alive until the renderer's remote is
//! closed, as `mojo::MakeSelfOwnedReceiver` does in C++. The calls are passed
//! on to the machine learning service, through the connection that the caller
//! supplies in place of `ServiceConnection::GetInstance()`.
//!
//! The Blink types of `handwriting::mojom` are not in `chromium-mojom`, so
//! [`handwriting_mojom`] holds them, with the fields of
//! `third_party/blink/public/mojom/handwriting/handwriting.mojom`. The machine
//! learning types are the generated ones.
//!
//! The C++ class derives from `HandwritingRecognizerImpl`, which has no state.
//! Its port is `content_browser_s2::handwriting`, and it is not a base type
//! here: [`CrOSHandwritingRecognizerImpl`] implements the Blink interface
//! directly.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromeos_components_s2::ml_service_connection::ServiceConnection;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::chromeos::services::machine_learning::public::mojom::handwriting_recognizer::LoadHandwritingModelResult;
use chromium_mojom::chromeos::services::machine_learning::public::mojom::web_platform_handwriting as ml;
use chromium_mojom::ui::gfx::geometry::mojom::geometry::PointF;

/// `handwriting::mojom`, the Blink side of the interface.
pub mod handwriting_mojom {
    use chromium_base::time::TimeDelta;
    use chromium_mojom::bindings::PendingRemote;
    use chromium_mojom::ui::gfx::geometry::mojom::geometry::PointF;

    /// `handwriting::mojom::HandwritingPoint`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct HandwritingPoint {
        pub location: PointF,
        pub t: Option<TimeDelta>,
    }

    /// `handwriting::mojom::HandwritingStroke`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct HandwritingStroke {
        pub points: Vec<HandwritingPoint>,
    }

    /// `handwriting::mojom::HandwritingDrawingSegment`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct HandwritingDrawingSegment {
        pub stroke_index: u32,
        pub begin_point_index: u32,
        pub end_point_index: u32,
    }

    /// `handwriting::mojom::HandwritingSegment`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct HandwritingSegment {
        pub grapheme: String,
        pub begin_index: u32,
        pub end_index: u32,
        pub drawing_segments: Vec<HandwritingDrawingSegment>,
    }

    /// `handwriting::mojom::HandwritingPrediction`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct HandwritingPrediction {
        pub text: String,
        pub segmentation_result: Vec<HandwritingSegment>,
    }

    /// `handwriting::mojom::HandwritingHints`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct HandwritingHints {
        pub recognition_type: String,
        pub input_type: String,
        /// `string?`: `None` if the application gives no context.
        pub text_context: Option<String>,
        pub alternatives: u32,
    }

    /// `handwriting::mojom::HandwritingModelConstraint`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct HandwritingModelConstraint {
        pub languages: Vec<String>,
    }

    /// `handwriting::mojom::HandwritingRecognitionType`. The C++ `kText` is
    /// `Text`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum HandwritingRecognitionType {
        Text,
    }

    /// `handwriting::mojom::HandwritingInputType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum HandwritingInputType {
        Mouse,
        Stylus,
        Touch,
    }

    /// `handwriting::mojom::HandwritingHintsQueryResult`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct HandwritingHintsQueryResult {
        pub recognition_type: Vec<HandwritingRecognitionType>,
        pub input_type: Vec<HandwritingInputType>,
        pub text_context: bool,
        pub alternatives: bool,
    }

    /// `handwriting::mojom::QueryHandwritingRecognizerResult`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct QueryHandwritingRecognizerResult {
        pub text_alternatives: bool,
        pub text_segmentation: bool,
        pub hints: HandwritingHintsQueryResult,
    }

    /// `handwriting::mojom::CreateHandwritingRecognizerResult`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum CreateHandwritingRecognizerResult {
        Ok,
        Error,
        NotSupported,
    }

    /// `handwriting::mojom::HandwritingRecognizer`: the interface that the
    /// renderer calls.
    pub trait HandwritingRecognizer {
        /// Replies with `None` on an error, and with an empty list if nothing
        /// is recognized.
        fn get_prediction(
            &self,
            strokes: Vec<HandwritingStroke>,
            hints: HandwritingHints,
            callback: Box<dyn FnOnce(Option<Vec<HandwritingPrediction>>)>,
        );
    }

    /// The reply callback of `CreateHandwritingRecognizer`. `None` is the
    /// `mojo::NullRemote()` of the C++ code.
    pub type CreateHandwritingRecognizerCallback = Box<
        dyn FnOnce(
            CreateHandwritingRecognizerResult,
            Option<PendingRemote<dyn HandwritingRecognizer>>,
        ),
    >;
}

use handwriting_mojom::{
    CreateHandwritingRecognizerCallback, CreateHandwritingRecognizerResult,
    HandwritingDrawingSegment, HandwritingHints, HandwritingHintsQueryResult, HandwritingInputType,
    HandwritingModelConstraint, HandwritingPrediction, HandwritingRecognitionType,
    HandwritingRecognizer as BlinkHandwritingRecognizer, HandwritingSegment, HandwritingStroke,
    QueryHandwritingRecognizerResult,
};

// Supported language tags. At the moment, CrOS only ships two models.
const LANGUAGE_TAG_ENGLISH: &str = "en";
const LANGUAGE_TAG_GESTURE: &str = "zxx-x-Gesture";

// Supported model identifiers. This is passed to mlservice.
const MODEL_EN: &str = "en";
const MODEL_GESTURE: &str = "gesture_in_context";

/// The hints that both models support: text, and the mouse, stylus and touch
/// input types, with the text context and the alternatives.
fn text_hints_query_result() -> HandwritingHintsQueryResult {
    HandwritingHintsQueryResult {
        recognition_type: vec![HandwritingRecognitionType::Text],
        input_type: vec![
            HandwritingInputType::Mouse,
            HandwritingInputType::Stylus,
            HandwritingInputType::Touch,
        ],
        text_context: true,
        alternatives: true,
    }
}

/// `CreateEnglishModelDescriptor()`.
fn create_english_model_descriptor() -> QueryHandwritingRecognizerResult {
    QueryHandwritingRecognizerResult {
        text_alternatives: true,
        text_segmentation: true,
        hints: text_hints_query_result(),
    }
}

/// `CreateGestureModelDescriptor()`.
fn create_gesture_model_descriptor() -> QueryHandwritingRecognizerResult {
    QueryHandwritingRecognizerResult {
        text_alternatives: true,
        text_segmentation: false,
        hints: text_hints_query_result(),
    }
}

/// `LanguageTagsAreMatching()`. Per BCP 47, language tag comparisons are
/// case-insensitive.
fn language_tags_are_matching(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// `GetModelIdentifier()`: the language in the `HandwritingRecognizerSpec` of
/// the ML service, or `None` if the language tag is not supported.
fn get_model_identifier(language_tag: &str) -> Option<&'static str> {
    if language_tags_are_matching(language_tag, LANGUAGE_TAG_ENGLISH) {
        return Some(MODEL_EN);
    }
    if language_tags_are_matching(language_tag, LANGUAGE_TAG_GESTURE) {
        return Some(MODEL_GESTURE);
    }
    None
}

/// The callback for `LoadWebPlatformHandwritingModel` of the ML service.
fn on_model_binding(
    result: LoadHandwritingModelResult,
    remote: PendingRemote<dyn BlinkHandwritingRecognizer>,
    callback: CreateHandwritingRecognizerCallback,
) {
    match result {
        LoadHandwritingModelResult::OK => {
            callback(CreateHandwritingRecognizerResult::Ok, Some(remote));
        }
        // Report as NotSupported if MLService indicates the model isn't
        // available, or user doesn't want to use handwriting recognition.
        LoadHandwritingModelResult::FEATURE_NOT_SUPPORTED_ERROR
        | LoadHandwritingModelResult::LANGUAGE_NOT_SUPPORTED_ERROR
        | LoadHandwritingModelResult::FEATURE_DISABLED_BY_USER
        | LoadHandwritingModelResult::DLC_DOES_NOT_EXIST => {
            callback(CreateHandwritingRecognizerResult::NotSupported, None);
        }
        // Report as error otherwise.
        LoadHandwritingModelResult::DLC_GET_PATH_ERROR
        | LoadHandwritingModelResult::DLC_INSTALL_ERROR
        | LoadHandwritingModelResult::LOAD_NATIVE_LIB_ERROR
        | LoadHandwritingModelResult::LOAD_FUNC_PTR_ERROR
        | LoadHandwritingModelResult::LOAD_MODEL_FILES_ERROR
        | LoadHandwritingModelResult::LOAD_MODEL_ERROR
        | LoadHandwritingModelResult::DEPRECATED_MODEL_SPEC_ERROR => {
            callback(CreateHandwritingRecognizerResult::Error, None);
        }
    }
}

/// Converts one prediction of the ML service to the Blink type.
fn prediction_to_blink(prediction_ml: &ml::HandwritingPrediction) -> HandwritingPrediction {
    HandwritingPrediction {
        text: prediction_ml.text.clone(),
        segmentation_result: prediction_ml
            .segmentation_result
            .iter()
            .map(|segment_ml| HandwritingSegment {
                grapheme: segment_ml.grapheme.clone(),
                begin_index: segment_ml.begin_index,
                end_index: segment_ml.end_index,
                drawing_segments: segment_ml
                    .drawing_segments
                    .iter()
                    .map(|drawing_segment_ml| HandwritingDrawingSegment {
                        stroke_index: drawing_segment_ml.stroke_index,
                        begin_point_index: drawing_segment_ml.begin_point_index,
                        end_point_index: drawing_segment_ml.end_point_index,
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// The callback for `GetPrediction` of the ML service.
fn on_recognition_result(
    callback: Box<dyn FnOnce(Option<Vec<HandwritingPrediction>>)>,
    result_from_mlservice: Option<Vec<ml::HandwritingPrediction>>,
) {
    match result_from_mlservice {
        None => callback(None),
        Some(predictions) => callback(Some(predictions.iter().map(prediction_to_blink).collect())),
    }
}

/// Converts the strokes of the renderer to the ML service types.
fn stroke_to_ml(stroke_blink: &HandwritingStroke) -> ml::HandwritingStroke {
    ml::HandwritingStroke {
        points: stroke_blink
            .points
            .iter()
            .map(|point_blink| ml::HandwritingPoint {
                location: PointF {
                    x: point_blink.location.x,
                    y: point_blink.location.y,
                },
                t: point_blink.t,
            })
            .collect(),
    }
}

thread_local! {
    /// The receivers that `MakeSelfOwnedReceiver` keeps alive. Each one stays
    /// until the renderer's remote is closed.
    static SELF_OWNED: RefCell<SelfOwnedReceivers> = RefCell::new(SelfOwnedReceivers::default());
}

#[derive(Default)]
struct SelfOwnedReceivers {
    next_id: u64,
    receivers: BTreeMap<u64, Receiver<dyn BlinkHandwritingRecognizer>>,
}

/// `mojo::MakeSelfOwnedReceiver`: the receiver passes the calls to `target`,
/// and is released when the remote end is closed. `target` holds no reference
/// to the receiver, so nothing is owned in a cycle.
fn make_self_owned_receiver(
    receiver: PendingReceiver<dyn BlinkHandwritingRecognizer>,
    target: Rc<dyn BlinkHandwritingRecognizer>,
) {
    let id = SELF_OWNED.with(|owned| {
        let mut owned = owned.borrow_mut();
        let id = owned.next_id;
        owned.next_id += 1;
        id
    });
    let bound = receiver.bind(target);
    bound.set_disconnect_handler(move || {
        // Take the receiver out before it is dropped, so that no borrow is held.
        let removed = SELF_OWNED.with(|owned| owned.borrow_mut().receivers.remove(&id));
        drop(removed);
    });
    SELF_OWNED.with(|owned| {
        owned.borrow_mut().receivers.insert(id, bound);
    });
}

/// `CrOSHandwritingRecognizerImpl`: the recognizer of the renderer on ChromeOS.
pub struct CrOSHandwritingRecognizerImpl {
    remote_cros: Remote<dyn ml::HandwritingRecognizer>,
}

impl CrOSHandwritingRecognizerImpl {
    /// The private constructor.
    fn new(pending_remote: PendingRemote<dyn ml::HandwritingRecognizer>) -> Self {
        Self {
            remote_cros: pending_remote.bind(),
        }
    }

    /// `CrOSHandwritingRecognizerImpl::Create`: called by the handwriting
    /// service. `queue` carries the pipes, and `connection` is the result of
    /// `ServiceConnection::GetInstance()`.
    pub fn create(
        queue: &TaskQueue,
        connection: &dyn ServiceConnection,
        constraint_blink: HandwritingModelConstraint,
        callback: CreateHandwritingRecognizerCallback,
    ) {
        // On CrOS, only one language is supported.
        let language = match constraint_blink.languages.as_slice() {
            [language] => language,
            _ => {
                callback(CreateHandwritingRecognizerResult::NotSupported, None);
                return;
            }
        };

        let Some(model_spec_language) = get_model_identifier(language) else {
            callback(CreateHandwritingRecognizerResult::NotSupported, None);
            return;
        };

        let (cros_remote, cros_receiver) = bindings::pipe::<dyn ml::HandwritingRecognizer>(queue);
        let impl_rc: Rc<dyn BlinkHandwritingRecognizer> = Rc::new(Self::new(cros_remote));
        let (renderer_remote, renderer_receiver) =
            bindings::pipe::<dyn BlinkHandwritingRecognizer>(queue);
        make_self_owned_receiver(renderer_receiver, impl_rc);

        let constraint_ml = ml::HandwritingModelConstraint {
            languages: vec![model_spec_language.to_string()],
        };
        connection
            .get_machine_learning_service()
            .load_web_platform_handwriting_model(
                constraint_ml,
                cros_receiver,
                Box::new(move |result| on_model_binding(result, renderer_remote, callback)),
            );
    }

    /// `CrOSHandwritingRecognizerImpl::SupportsLanguageTag`.
    pub fn supports_language_tag(language_tag: &str) -> bool {
        get_model_identifier(language_tag).is_some()
    }

    /// `CrOSHandwritingRecognizerImpl::GetModelDescriptor`: the description of
    /// the model that best satisfies `constraint`, or `None` if there is no
    /// such model.
    pub fn get_model_descriptor(
        constraint: Option<HandwritingModelConstraint>,
    ) -> Option<QueryHandwritingRecognizerResult> {
        // CrOS doesn't provide a default recognizer.
        let constraint = constraint?;
        // CrOS only supports single language recognizers.
        let [language] = constraint.languages.as_slice() else {
            return None;
        };
        // Open item (crbug.com/1231900): integrate with language packs
        // instead of returning hard-coded values.
        match get_model_identifier(language) {
            Some(MODEL_EN) => Some(create_english_model_descriptor()),
            Some(MODEL_GESTURE) => Some(create_gesture_model_descriptor()),
            _ => None,
        }
    }
}

impl BlinkHandwritingRecognizer for CrOSHandwritingRecognizerImpl {
    /// `CrOSHandwritingRecognizerImpl::GetPrediction`.
    fn get_prediction(
        &self,
        strokes_blink: Vec<HandwritingStroke>,
        hints_blink: HandwritingHints,
        callback: Box<dyn FnOnce(Option<Vec<HandwritingPrediction>>)>,
    ) {
        let strokes_ml: Vec<ml::HandwritingStroke> =
            strokes_blink.iter().map(stroke_to_ml).collect();
        let hints_ml = ml::HandwritingHints {
            recognition_type: hints_blink.recognition_type,
            input_type: hints_blink.input_type,
            text_context: hints_blink.text_context,
            alternatives: hints_blink.alternatives,
            ..Default::default()
        };
        self.remote_cros.call(move |remote| {
            remote.get_prediction(
                strokes_ml,
                hints_ml,
                Box::new(move |result| on_recognition_result(callback, result)),
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromeos_components_s2::ml_service_connection::ServiceConnection;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::TimeDelta;
    use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver};
    use chromium_mojom::chromeos::services::machine_learning::public::mojom::handwriting_recognizer::LoadHandwritingModelResult;
    use chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::MachineLearningService;
    use chromium_mojom::chromeos::services::machine_learning::public::mojom::web_platform_handwriting as ml;
    use chromium_mojom::ui::gfx::geometry::mojom::geometry::PointF;

    use super::handwriting_mojom::{
        CreateHandwritingRecognizerResult, HandwritingDrawingSegment, HandwritingHints,
        HandwritingHintsQueryResult, HandwritingInputType, HandwritingModelConstraint,
        HandwritingPoint, HandwritingPrediction, HandwritingRecognitionType,
        HandwritingRecognizer as BlinkHandwritingRecognizer, HandwritingSegment, HandwritingStroke,
        QueryHandwritingRecognizerResult,
    };
    use super::CrOSHandwritingRecognizerImpl;

    /// The ML recognizer. It records the calls and answers with `reply`.
    struct FakeMlRecognizer {
        calls: RefCell<Vec<(Vec<ml::HandwritingStroke>, ml::HandwritingHints)>>,
        reply: RefCell<Option<Vec<ml::HandwritingPrediction>>>,
        reply_is_error: Cell<bool>,
    }

    impl ml::HandwritingRecognizer for FakeMlRecognizer {
        fn get_prediction(
            &self,
            strokes: Vec<ml::HandwritingStroke>,
            hints: ml::HandwritingHints,
            callback: Box<dyn FnOnce(Option<Vec<ml::HandwritingPrediction>>)>,
        ) {
            self.calls.borrow_mut().push((strokes, hints));
            if self.reply_is_error.get() {
                callback(None);
            } else {
                callback(Some(self.reply.borrow().clone().unwrap_or_default()));
            }
        }
    }

    /// The machine learning service. It answers the load call with `result`,
    /// and keeps the receiver that it binds, so that the pipe stays open.
    struct FakeService {
        result: LoadHandwritingModelResult,
        requested: RefCell<Vec<ml::HandwritingModelConstraint>>,
        recognizer: Rc<FakeMlRecognizer>,
        kept: RefCell<Vec<Receiver<dyn ml::HandwritingRecognizer>>>,
    }

    impl MachineLearningService for FakeService {
        fn clone(&self, _receiver: PendingReceiver<dyn MachineLearningService>) {
            unreachable!("not used by these tests")
        }
        fn load_builtin_model(
            &self,
            _spec: chromium_mojom::chromeos::services::machine_learning::public::mojom::model::BuiltinModelSpec,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::model::Model>,
            _callback: Box<dyn FnOnce(chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::LoadModelResult)>,
        ) {
            unreachable!("not used by these tests")
        }
        fn load_flat_buffer_model(
            &self,
            _spec: chromium_mojom::chromeos::services::machine_learning::public::mojom::model::FlatBufferModelSpec,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::model::Model>,
            _callback: Box<dyn FnOnce(chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::LoadModelResult)>,
        ) {
            unreachable!("not used by these tests")
        }
        fn load_text_classifier(
            &self,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::text_classifier::TextClassifier>,
            _callback: Box<dyn FnOnce(chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::LoadModelResult)>,
        ) {
            unreachable!("not used by these tests")
        }
        fn load_handwriting_model(
            &self,
            _spec: chromium_mojom::chromeos::services::machine_learning::public::mojom::handwriting_recognizer::HandwritingRecognizerSpec,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::handwriting_recognizer::HandwritingRecognizer>,
            _callback: Box<dyn FnOnce(LoadHandwritingModelResult)>,
        ) {
            unreachable!("not used by these tests")
        }
        fn load_speech_recognizer(
            &self,
            _config: chromium_mojom::chromeos::services::machine_learning::public::mojom::soda::SodaConfig,
            _soda_client: PendingRemote<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::soda::SodaClient>,
            _soda_recognizer: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::soda::SodaRecognizer>,
            _callback: Box<dyn FnOnce(chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::LoadModelResult)>,
        ) {
            unreachable!("not used by these tests")
        }
        fn load_grammar_checker(
            &self,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::grammar_checker::GrammarChecker>,
            _callback: Box<dyn FnOnce(chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::LoadModelResult)>,
        ) {
            unreachable!("not used by these tests")
        }
        fn load_text_suggester(
            &self,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::text_suggester::TextSuggester>,
            _spec: Option<chromium_mojom::chromeos::services::machine_learning::public::mojom::text_suggester::TextSuggesterSpec>,
            _callback: Box<dyn FnOnce(chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::LoadModelResult)>,
        ) {
            unreachable!("not used by these tests")
        }
        fn load_web_platform_handwriting_model(
            &self,
            constraint: ml::HandwritingModelConstraint,
            receiver: PendingReceiver<dyn ml::HandwritingRecognizer>,
            callback: Box<dyn FnOnce(LoadHandwritingModelResult)>,
        ) {
            self.requested.borrow_mut().push(constraint);
            let recognizer: Rc<dyn ml::HandwritingRecognizer> = self.recognizer.clone();
            self.kept.borrow_mut().push(receiver.bind(recognizer));
            callback(self.result);
        }
        fn load_document_scanner(
            &self,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::document_scanner::DocumentScanner>,
            _config: Option<chromium_mojom::chromeos::services::machine_learning::public::mojom::document_scanner::DocumentScannerConfig>,
            _callback: Box<dyn FnOnce(chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::LoadModelResult)>,
        ) {
            unreachable!("not used by these tests")
        }
        fn load_image_annotator(
            &self,
            _config: chromium_mojom::chromeos::services::machine_learning::public::mojom::image_content_annotation::ImageAnnotatorConfig,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::image_content_annotation::ImageContentAnnotator>,
            _callback: Box<dyn FnOnce(chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::LoadModelResult)>,
        ) {
            unreachable!("not used by these tests")
        }
        fn load_heatmap_palm_rejection(
            &self,
            _config: chromium_mojom::chromeos::services::machine_learning::public::mojom::heatmap_palm_rejection::HeatmapPalmRejectionConfig,
            _client: PendingRemote<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::heatmap_palm_rejection::HeatmapPalmRejectionClient>,
            _callback: Box<dyn FnOnce(chromium_mojom::chromeos::services::machine_learning::public::mojom::heatmap_palm_rejection::LoadHeatmapPalmRejectionResult)>,
        ) {
            unreachable!("not used by these tests")
        }
        fn removed_4(
            &self,
            _spec: chromium_mojom::chromeos::services::machine_learning::public::mojom::handwriting_recognizer::HandwritingRecognizerSpec,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::handwriting_recognizer::HandwritingRecognizer>,
            _callback: Box<dyn FnOnce(chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::LoadModelResult)>,
        ) {
            unreachable!("not used by these tests")
        }
    }

    /// The connection. Its `GetInstance()` is the fake.
    struct FakeConnection {
        service: FakeService,
    }

    impl ServiceConnection for FakeConnection {
        fn get_machine_learning_service(&self) -> &dyn MachineLearningService {
            &self.service
        }
        fn bind_machine_learning_service(
            &self,
            _receiver: PendingReceiver<dyn MachineLearningService>,
        ) {
        }
        fn initialize(&self) {}
    }

    fn fake_connection(
        result: LoadHandwritingModelResult,
    ) -> (FakeConnection, Rc<FakeMlRecognizer>) {
        let recognizer = Rc::new(FakeMlRecognizer {
            calls: RefCell::new(Vec::new()),
            reply: RefCell::new(None),
            reply_is_error: Cell::new(false),
        });
        let connection = FakeConnection {
            service: FakeService {
                result,
                requested: RefCell::new(Vec::new()),
                recognizer: Rc::clone(&recognizer),
                kept: RefCell::new(Vec::new()),
            },
        };
        (connection, recognizer)
    }

    fn languages(tags: &[&str]) -> HandwritingModelConstraint {
        HandwritingModelConstraint {
            languages: tags.iter().map(|tag| tag.to_string()).collect(),
        }
    }

    /// Runs `create` and returns the status and whether a remote was returned.
    fn create_and_report(
        queue: &TaskQueue,
        connection: &FakeConnection,
        constraint: HandwritingModelConstraint,
    ) -> (
        CreateHandwritingRecognizerResult,
        Option<PendingRemote<dyn BlinkHandwritingRecognizer>>,
    ) {
        let slot = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&slot);
        CrOSHandwritingRecognizerImpl::create(
            queue,
            connection,
            constraint,
            Box::new(move |status, remote| {
                *sink.borrow_mut() = Some((status, remote));
            }),
        );
        let reply = slot.borrow_mut().take();
        reply.expect("the callback runs at once for this fake")
    }

    #[test]
    fn supports_language_tag_ignores_ascii_case() {
        assert!(CrOSHandwritingRecognizerImpl::supports_language_tag("en"));
        assert!(CrOSHandwritingRecognizerImpl::supports_language_tag("EN"));
        assert!(CrOSHandwritingRecognizerImpl::supports_language_tag(
            "zxx-x-Gesture"
        ));
        assert!(CrOSHandwritingRecognizerImpl::supports_language_tag(
            "zxx-x-gesture"
        ));
        assert!(!CrOSHandwritingRecognizerImpl::supports_language_tag("fr"));
        assert!(!CrOSHandwritingRecognizerImpl::supports_language_tag(
            "en-US"
        ));
        assert!(!CrOSHandwritingRecognizerImpl::supports_language_tag(""));
    }

    #[test]
    fn get_model_descriptor_without_constraint_is_none() {
        assert_eq!(
            CrOSHandwritingRecognizerImpl::get_model_descriptor(None),
            None
        );
    }

    #[test]
    fn get_model_descriptor_needs_exactly_one_language() {
        assert_eq!(
            CrOSHandwritingRecognizerImpl::get_model_descriptor(Some(languages(&[]))),
            None
        );
        assert_eq!(
            CrOSHandwritingRecognizerImpl::get_model_descriptor(Some(languages(&["en", "en"]))),
            None
        );
    }

    #[test]
    fn get_model_descriptor_english() {
        let desc = CrOSHandwritingRecognizerImpl::get_model_descriptor(Some(languages(&["EN"])));
        assert_eq!(
            desc,
            Some(QueryHandwritingRecognizerResult {
                text_alternatives: true,
                text_segmentation: true,
                hints: HandwritingHintsQueryResult {
                    recognition_type: vec![HandwritingRecognitionType::Text],
                    input_type: vec![
                        HandwritingInputType::Mouse,
                        HandwritingInputType::Stylus,
                        HandwritingInputType::Touch,
                    ],
                    text_context: true,
                    alternatives: true,
                },
            })
        );
    }

    #[test]
    fn get_model_descriptor_gesture_has_no_segmentation() {
        let desc = CrOSHandwritingRecognizerImpl::get_model_descriptor(Some(languages(&[
            "zxx-x-Gesture",
        ])))
        .expect("the gesture model exists");
        assert!(desc.text_alternatives);
        assert!(!desc.text_segmentation);
        assert!(desc.hints.alternatives);
        assert!(desc.hints.text_context);
    }

    #[test]
    fn get_model_descriptor_unknown_language_is_none() {
        assert_eq!(
            CrOSHandwritingRecognizerImpl::get_model_descriptor(Some(languages(&["fr"]))),
            None
        );
    }

    #[test]
    fn create_rejects_other_than_one_language() {
        let queue = TaskQueue::default();
        let (connection, _) = fake_connection(LoadHandwritingModelResult::OK);
        let (status, remote) = create_and_report(&queue, &connection, languages(&["en", "fr"]));
        assert_eq!(status, CreateHandwritingRecognizerResult::NotSupported);
        assert!(remote.is_none());
        assert!(connection.service.requested.borrow().is_empty());
    }

    #[test]
    fn create_rejects_unknown_language_without_loading() {
        let queue = TaskQueue::default();
        let (connection, _) = fake_connection(LoadHandwritingModelResult::OK);
        let (status, remote) = create_and_report(&queue, &connection, languages(&["fr"]));
        assert_eq!(status, CreateHandwritingRecognizerResult::NotSupported);
        assert!(remote.is_none());
        assert!(connection.service.requested.borrow().is_empty());
    }

    #[test]
    fn create_sends_the_model_identifier_to_the_service() {
        let queue = TaskQueue::default();
        let (connection, _) = fake_connection(LoadHandwritingModelResult::OK);
        let (status, remote) = create_and_report(&queue, &connection, languages(&["EN"]));
        assert_eq!(status, CreateHandwritingRecognizerResult::Ok);
        assert!(remote.is_some());
        create_and_report(&queue, &connection, languages(&["zxx-x-Gesture"]));
        assert_eq!(
            *connection.service.requested.borrow(),
            vec![
                ml::HandwritingModelConstraint {
                    languages: vec!["en".to_string()],
                },
                ml::HandwritingModelConstraint {
                    languages: vec!["gesture_in_context".to_string()],
                },
            ]
        );
    }

    #[test]
    fn create_maps_the_load_results() {
        let cases = [
            (
                LoadHandwritingModelResult::OK,
                CreateHandwritingRecognizerResult::Ok,
            ),
            (
                LoadHandwritingModelResult::FEATURE_NOT_SUPPORTED_ERROR,
                CreateHandwritingRecognizerResult::NotSupported,
            ),
            (
                LoadHandwritingModelResult::LANGUAGE_NOT_SUPPORTED_ERROR,
                CreateHandwritingRecognizerResult::NotSupported,
            ),
            (
                LoadHandwritingModelResult::FEATURE_DISABLED_BY_USER,
                CreateHandwritingRecognizerResult::NotSupported,
            ),
            (
                LoadHandwritingModelResult::DLC_DOES_NOT_EXIST,
                CreateHandwritingRecognizerResult::NotSupported,
            ),
            (
                LoadHandwritingModelResult::LOAD_MODEL_ERROR,
                CreateHandwritingRecognizerResult::Error,
            ),
            (
                LoadHandwritingModelResult::DEPRECATED_MODEL_SPEC_ERROR,
                CreateHandwritingRecognizerResult::Error,
            ),
            (
                LoadHandwritingModelResult::DLC_GET_PATH_ERROR,
                CreateHandwritingRecognizerResult::Error,
            ),
            (
                LoadHandwritingModelResult::DLC_INSTALL_ERROR,
                CreateHandwritingRecognizerResult::Error,
            ),
            (
                LoadHandwritingModelResult::LOAD_NATIVE_LIB_ERROR,
                CreateHandwritingRecognizerResult::Error,
            ),
            (
                LoadHandwritingModelResult::LOAD_FUNC_PTR_ERROR,
                CreateHandwritingRecognizerResult::Error,
            ),
            (
                LoadHandwritingModelResult::LOAD_MODEL_FILES_ERROR,
                CreateHandwritingRecognizerResult::Error,
            ),
        ];
        for (load_result, expected) in cases {
            let queue = TaskQueue::default();
            let (connection, _) = fake_connection(load_result);
            let (status, remote) = create_and_report(&queue, &connection, languages(&["en"]));
            assert_eq!(status, expected, "load result {load_result:?}");
            assert_eq!(
                remote.is_some(),
                expected == CreateHandwritingRecognizerResult::Ok
            );
        }
    }

    #[test]
    fn renderer_remote_reaches_the_service_and_copies_the_hints() {
        let queue = TaskQueue::default();
        let (connection, recognizer) = fake_connection(LoadHandwritingModelResult::OK);
        let (_, remote) = create_and_report(&queue, &connection, languages(&["en"]));
        let remote = remote.expect("the remote is returned on success").bind();

        recognizer
            .reply
            .replace(Some(vec![ml::HandwritingPrediction {
                text: "hi".to_string(),
                segmentation_result: vec![ml::HandwritingSegment {
                    grapheme: "h".to_string(),
                    begin_index: 0,
                    end_index: 1,
                    drawing_segments: vec![ml::HandwritingDrawingSegment {
                        stroke_index: 2,
                        begin_point_index: 3,
                        end_point_index: 4,
                    }],
                }],
            }]));

        let seen = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&seen);
        let strokes = vec![HandwritingStroke {
            points: vec![HandwritingPoint {
                location: PointF { x: 1.5, y: -2.0 },
                t: Some(TimeDelta::from_millis(7)),
            }],
        }];
        let hints = HandwritingHints {
            recognition_type: "text".to_string(),
            input_type: "mouse".to_string(),
            text_context: Some("Hello".to_string()),
            alternatives: 3,
        };
        remote.call(move |blink| {
            blink.get_prediction(
                strokes,
                hints,
                Box::new(move |prediction| *sink.borrow_mut() = Some(prediction)),
            );
        });
        queue.run_until_idle();

        let calls = recognizer.calls.borrow();
        assert_eq!(calls.len(), 1);
        let (strokes_ml, hints_ml) = &calls[0];
        assert_eq!(strokes_ml.len(), 1);
        assert_eq!(strokes_ml[0].points.len(), 1);
        assert_eq!(strokes_ml[0].points[0].location, PointF { x: 1.5, y: -2.0 });
        assert_eq!(strokes_ml[0].points[0].t, Some(TimeDelta::from_millis(7)));
        assert_eq!(hints_ml.recognition_type, "text");
        assert_eq!(hints_ml.input_type, "mouse");
        assert_eq!(hints_ml.text_context, Some("Hello".to_string()));
        assert_eq!(hints_ml.alternatives, 3);
        assert_eq!(hints_ml.deprecated_text_context, "");

        assert_eq!(
            *seen.borrow(),
            Some(Some(vec![HandwritingPrediction {
                text: "hi".to_string(),
                segmentation_result: vec![HandwritingSegment {
                    grapheme: "h".to_string(),
                    begin_index: 0,
                    end_index: 1,
                    drawing_segments: vec![HandwritingDrawingSegment {
                        stroke_index: 2,
                        begin_point_index: 3,
                        end_point_index: 4,
                    }],
                }],
            }]))
        );
    }

    #[test]
    fn service_error_reply_is_none() {
        let queue = TaskQueue::default();
        let (connection, recognizer) = fake_connection(LoadHandwritingModelResult::OK);
        recognizer.reply_is_error.set(true);
        let (_, remote) = create_and_report(&queue, &connection, languages(&["en"]));
        let remote = remote.expect("the remote is returned on success").bind();
        let seen = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&seen);
        remote.call(move |blink| {
            blink.get_prediction(
                Vec::new(),
                HandwritingHints::default(),
                Box::new(move |prediction| *sink.borrow_mut() = Some(prediction)),
            );
        });
        queue.run_until_idle();
        assert_eq!(*seen.borrow(), Some(None));
    }
}
