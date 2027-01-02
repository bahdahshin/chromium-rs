// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fake of the machine learning service of `fake_service_connection.h` and
//! `.cc` in `chromeos/services/machine_learning/public/cpp`, for the tests of
//! [`crate::ml_service_connection`]. It is not part of the ported API.
//!
//! The fake answers every load call with success, and the test chooses the
//! outputs of the interfaces with the `set_output_*` methods. Calls are
//! answered when they arrive, in the order they are made. The fake keeps the
//! receivers it binds, so the pipes stay open. The receivers hold the objects
//! that answer them through a `Weak` reference, so that nothing is owned in a
//! cycle.
//!
//! As in the C++ fake, `load_speech_recognizer` and
//! `load_heatmap_palm_rejection` succeed: the fake keeps the client and binds
//! the recognizer. The methods of the SODA recognizer do nothing, and so do
//! the removed methods, which are `NOTIMPLEMENTED()` in the C++ fake. No
//! SODA or heatmap event is sent, since the C++ fake sends none either.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
use chromium_mojom::chromeos::services::machine_learning::public::mojom::{
    document_scanner::{
        DetectCornersResult, DoPostProcessingResult, DocumentScanner, DocumentScannerConfig,
    },
    document_scanner_param_types::Rotation,
    grammar_checker::{GrammarChecker, GrammarCheckerQuery, GrammarCheckerResult},
    graph_executor::{ExecuteResult, GraphExecutor},
    handwriting_recognizer::{
        HandwritingRecognitionQuery, HandwritingRecognizer, HandwritingRecognizerResult,
        HandwritingRecognizerSpec, LoadHandwritingModelResult,
    },
    heatmap_palm_rejection::{
        HeatmapPalmRejectionClient, HeatmapPalmRejectionConfig, LoadHeatmapPalmRejectionResult,
    },
    image_content_annotation::{
        ImageAnnotationResult, ImageAnnotatorConfig, ImageContentAnnotator,
    },
    machine_learning_service::{LoadModelResult, MachineLearningService},
    model::{
        BuiltinModelSpec, CreateGraphExecutorResult, FlatBufferModelSpec, GraphExecutorOptions,
        Model,
    },
    soda::{SodaClient, SodaConfig, SodaRecognizer},
    tensor::{FloatList, Int64List, Tensor, ValueList},
    text_classifier::{
        CodepointSpan, REMOVED_TextSuggestSelectionRequest, TextAnnotation, TextAnnotationRequest,
        TextClassifier, TextLanguage,
    },
    text_suggester::{TextSuggester, TextSuggesterQuery, TextSuggesterResult, TextSuggesterSpec},
    web_platform_handwriting::{
        HandwritingHints, HandwritingModelConstraint, HandwritingPrediction,
        HandwritingRecognizer as WebPlatformHandwritingRecognizer, HandwritingStroke,
    },
};
use chromium_mojom::mojo::public::mojom::base::shared_memory::ReadOnlySharedMemoryRegion;
use chromium_mojom::ui::gfx::geometry::mojom::geometry::PointF;

use crate::ml_service_connection::ServiceConnection;

/// The state that the answers read. It is owned by [`FakeMlConnection`].
struct State {
    initialized: Cell<bool>,
    output_tensor: RefCell<Tensor>,
    annotations: RefCell<Vec<TextAnnotation>>,
    languages: RefCell<Vec<TextLanguage>>,
    handwriting: RefCell<HandwritingRecognizerResult>,
    web_platform_predictions: RefCell<Vec<HandwritingPrediction>>,
    grammar: RefCell<GrammarCheckerResult>,
    suggester: RefCell<TextSuggesterResult>,
    detect_corners: RefCell<DetectCornersResult>,
    image_annotation: RefCell<ImageAnnotationResult>,
    /// The receivers that the fake has bound, in the order of binding.
    bound: RefCell<Vec<Box<dyn Any>>>,
}

impl State {
    fn keep(&self, receiver: impl Any) {
        self.bound.borrow_mut().push(Box::new(receiver));
    }
}

/// A reference from the objects of the fake to the state, which does not keep
/// the state alive.
#[derive(Clone)]
struct Link(Weak<State>);

impl Link {
    fn state(&self) -> Rc<State> {
        self.0
            .upgrade()
            .expect("the fake is alive while its pipes are used")
    }
}

/// One object of the fake. It implements each interface of the service, and
/// a receiver of any of them is bound to a clone of it.
struct Endpoint(Link);

impl Endpoint {
    fn endpoint(&self) -> Endpoint {
        Endpoint(self.0.clone())
    }
}

impl MachineLearningService for Endpoint {
    fn clone(&self, receiver: PendingReceiver<dyn MachineLearningService>) {
        self.0.state().keep(receiver.bind(Rc::new(self.endpoint())));
    }

    fn load_builtin_model(
        &self,
        _spec: BuiltinModelSpec,
        receiver: PendingReceiver<dyn Model>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        self.0.state().keep(receiver.bind(Rc::new(self.endpoint())));
        callback(LoadModelResult::OK);
    }

    fn load_flat_buffer_model(
        &self,
        _spec: FlatBufferModelSpec,
        receiver: PendingReceiver<dyn Model>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        self.0.state().keep(receiver.bind(Rc::new(self.endpoint())));
        callback(LoadModelResult::OK);
    }

    fn load_text_classifier(
        &self,
        receiver: PendingReceiver<dyn TextClassifier>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        self.0.state().keep(receiver.bind(Rc::new(self.endpoint())));
        callback(LoadModelResult::OK);
    }

    fn load_handwriting_model(
        &self,
        _spec: HandwritingRecognizerSpec,
        receiver: PendingReceiver<dyn HandwritingRecognizer>,
        callback: Box<dyn FnOnce(LoadHandwritingModelResult)>,
    ) {
        self.0.state().keep(receiver.bind(Rc::new(self.endpoint())));
        callback(LoadHandwritingModelResult::OK);
    }

    fn load_speech_recognizer(
        &self,
        _config: SodaConfig,
        soda_client: PendingRemote<dyn SodaClient>,
        soda_recognizer: PendingReceiver<dyn SodaRecognizer>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        // The C++ fake binds the recognizer to itself and keeps the client.
        self.0
            .state()
            .keep(soda_recognizer.bind(Rc::new(self.endpoint())));
        self.0.state().keep(soda_client);
        callback(LoadModelResult::OK);
    }

    fn load_grammar_checker(
        &self,
        receiver: PendingReceiver<dyn GrammarChecker>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        self.0.state().keep(receiver.bind(Rc::new(self.endpoint())));
        callback(LoadModelResult::OK);
    }

    fn load_text_suggester(
        &self,
        receiver: PendingReceiver<dyn TextSuggester>,
        _spec: Option<TextSuggesterSpec>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        self.0.state().keep(receiver.bind(Rc::new(self.endpoint())));
        callback(LoadModelResult::OK);
    }

    fn load_web_platform_handwriting_model(
        &self,
        _constraint: HandwritingModelConstraint,
        receiver: PendingReceiver<dyn WebPlatformHandwritingRecognizer>,
        callback: Box<dyn FnOnce(LoadHandwritingModelResult)>,
    ) {
        self.0.state().keep(receiver.bind(Rc::new(self.endpoint())));
        callback(LoadHandwritingModelResult::OK);
    }

    fn load_document_scanner(
        &self,
        receiver: PendingReceiver<dyn DocumentScanner>,
        _config: Option<DocumentScannerConfig>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        self.0.state().keep(receiver.bind(Rc::new(self.endpoint())));
        callback(LoadModelResult::OK);
    }

    fn load_image_annotator(
        &self,
        _config: ImageAnnotatorConfig,
        receiver: PendingReceiver<dyn ImageContentAnnotator>,
        callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        self.0.state().keep(receiver.bind(Rc::new(self.endpoint())));
        callback(LoadModelResult::OK);
    }

    fn load_heatmap_palm_rejection(
        &self,
        _config: HeatmapPalmRejectionConfig,
        client: PendingRemote<dyn HeatmapPalmRejectionClient>,
        callback: Box<dyn FnOnce(LoadHeatmapPalmRejectionResult)>,
    ) {
        // The C++ fake keeps the client, so that the pipe stays open.
        self.0.state().keep(client);
        callback(LoadHeatmapPalmRejectionResult::OK);
    }

    fn removed_4(
        &self,
        _spec: HandwritingRecognizerSpec,
        _receiver: PendingReceiver<dyn HandwritingRecognizer>,
        _callback: Box<dyn FnOnce(LoadModelResult)>,
    ) {
        // NOTIMPLEMENTED() in the C++ fake: nothing happens.
    }
}

impl Model for Endpoint {
    fn removed_0(
        &self,
        _receiver: PendingReceiver<dyn GraphExecutor>,
        _callback: Box<dyn FnOnce(CreateGraphExecutorResult)>,
    ) {
        // NOTIMPLEMENTED() in the C++ fake: nothing happens.
    }

    fn create_graph_executor(
        &self,
        _options: GraphExecutorOptions,
        receiver: PendingReceiver<dyn GraphExecutor>,
        callback: Box<dyn FnOnce(CreateGraphExecutorResult)>,
    ) {
        self.0.state().keep(receiver.bind(Rc::new(self.endpoint())));
        callback(CreateGraphExecutorResult::OK);
    }
}

impl GraphExecutor for Endpoint {
    fn execute(
        &self,
        _inputs: BTreeMap<String, Tensor>,
        _output_names: Vec<String>,
        callback: Box<dyn FnOnce(ExecuteResult, Option<Vec<Tensor>>)>,
    ) {
        // The output is the one tensor that the test set, for any names.
        let output = self.0.state().output_tensor.borrow().clone();
        callback(ExecuteResult::OK, Some(vec![output]));
    }
}

impl SodaRecognizer for Endpoint {
    // The C++ fake does nothing for these calls: `AddAudio` is empty, and
    // `Start`, `Stop` and `MarkDone` only run empty handlers.
    fn add_audio(&self, _audio: Vec<u8>) {}
    fn stop(&self) {}
    fn start(&self) {}
    fn mark_done(&self) {}
}

impl TextClassifier for Endpoint {
    fn annotate(
        &self,
        _request: TextAnnotationRequest,
        callback: Box<dyn FnOnce(Vec<TextAnnotation>)>,
    ) {
        let annotations = self.0.state().annotations.borrow().clone();
        callback(annotations);
    }

    fn find_languages(&self, _text: String, callback: Box<dyn FnOnce(Vec<TextLanguage>)>) {
        let languages = self.0.state().languages.borrow().clone();
        callback(languages);
    }

    fn removed_1(
        &self,
        _request: REMOVED_TextSuggestSelectionRequest,
        _callback: Box<dyn FnOnce(CodepointSpan)>,
    ) {
        // NOTIMPLEMENTED() in the C++ fake: nothing happens.
    }
}

impl HandwritingRecognizer for Endpoint {
    fn recognize(
        &self,
        _query: HandwritingRecognitionQuery,
        callback: Box<dyn FnOnce(HandwritingRecognizerResult)>,
    ) {
        let result = self.0.state().handwriting.borrow().clone();
        callback(result);
    }
}

impl WebPlatformHandwritingRecognizer for Endpoint {
    fn get_prediction(
        &self,
        _strokes: Vec<HandwritingStroke>,
        _hints: HandwritingHints,
        callback: Box<dyn FnOnce(Option<Vec<HandwritingPrediction>>)>,
    ) {
        let predictions = self.0.state().web_platform_predictions.borrow().clone();
        callback(Some(predictions));
    }
}

impl GrammarChecker for Endpoint {
    fn check(&self, _query: GrammarCheckerQuery, callback: Box<dyn FnOnce(GrammarCheckerResult)>) {
        let result = self.0.state().grammar.borrow().clone();
        callback(result);
    }
}

impl TextSuggester for Endpoint {
    fn suggest(&self, _query: TextSuggesterQuery, callback: Box<dyn FnOnce(TextSuggesterResult)>) {
        let result = self.0.state().suggester.borrow().clone();
        callback(result);
    }
}

impl DocumentScanner for Endpoint {
    fn detect_corners_from_nv12_image(
        &self,
        _nv12_image: ReadOnlySharedMemoryRegion,
        callback: Box<dyn FnOnce(DetectCornersResult)>,
    ) {
        let result = self.0.state().detect_corners.borrow().clone();
        callback(result);
    }

    fn detect_corners_from_jpeg_image(
        &self,
        _jpeg_image: ReadOnlySharedMemoryRegion,
        callback: Box<dyn FnOnce(DetectCornersResult)>,
    ) {
        let result = self.0.state().detect_corners.borrow().clone();
        callback(result);
    }

    fn do_post_processing(
        &self,
        _jpeg_image: ReadOnlySharedMemoryRegion,
        _corners: Vec<PointF>,
        _rotation: Rotation,
        callback: Box<dyn FnOnce(DoPostProcessingResult)>,
    ) {
        // No test sets a post-processing result: the fake answers the default.
        callback(DoPostProcessingResult::default());
    }
}

impl ImageContentAnnotator for Endpoint {
    fn annotate_raw_image(
        &self,
        _rgb_bytes: ReadOnlySharedMemoryRegion,
        _width: u32,
        _height: u32,
        _line_stride: u32,
        callback: Box<dyn FnOnce(ImageAnnotationResult)>,
    ) {
        let result = self.0.state().image_annotation.borrow().clone();
        callback(result);
    }

    fn annotate_encoded_image(
        &self,
        _encoded_image: ReadOnlySharedMemoryRegion,
        callback: Box<dyn FnOnce(ImageAnnotationResult)>,
    ) {
        let result = self.0.state().image_annotation.borrow().clone();
        callback(result);
    }
}

/// `FakeServiceConnectionImpl`: the fake platform connection of the service.
pub struct FakeMlConnection {
    state: Rc<State>,
    service: Endpoint,
}

impl Default for FakeMlConnection {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeMlConnection {
    pub fn new() -> Self {
        let state = Rc::new(State {
            initialized: Cell::new(false),
            // The C++ default is a tensor without data; the fake answers an
            // empty float list for it.
            output_tensor: RefCell::new(Tensor {
                data: ValueList::FloatList(FloatList { value: Vec::new() }),
                shape: Int64List { value: Vec::new() },
            }),
            annotations: RefCell::new(Vec::new()),
            languages: RefCell::new(Vec::new()),
            handwriting: RefCell::new(HandwritingRecognizerResult::default()),
            web_platform_predictions: RefCell::new(Vec::new()),
            grammar: RefCell::new(GrammarCheckerResult::default()),
            suggester: RefCell::new(TextSuggesterResult::default()),
            detect_corners: RefCell::new(DetectCornersResult::default()),
            image_annotation: RefCell::new(ImageAnnotationResult::default()),
            bound: RefCell::new(Vec::new()),
        });
        let service = Endpoint(Link(Rc::downgrade(&state)));
        FakeMlConnection { state, service }
    }

    /// `SetOutputValue`: the tensor that `Execute` returns.
    pub fn set_output_value(&self, shape: Vec<i64>, value: Vec<f64>) {
        *self.state.output_tensor.borrow_mut() = Tensor {
            shape: Int64List { value: shape },
            data: ValueList::FloatList(FloatList { value }),
        };
    }

    /// `SetOutputAnnotation`: what `Annotate` returns.
    pub fn set_output_annotation(&self, annotations: Vec<TextAnnotation>) {
        *self.state.annotations.borrow_mut() = annotations;
    }

    /// `SetOutputLanguages`: what `FindLanguages` returns.
    pub fn set_output_languages(&self, languages: Vec<TextLanguage>) {
        *self.state.languages.borrow_mut() = languages;
    }

    /// `SetOutputHandwritingRecognizerResult`.
    pub fn set_output_handwriting_recognizer_result(&self, result: HandwritingRecognizerResult) {
        *self.state.handwriting.borrow_mut() = result;
    }

    /// `SetOutputWebPlatformHandwritingRecognizerResult`.
    pub fn set_output_web_platform_handwriting_recognizer_result(
        &self,
        predictions: Vec<HandwritingPrediction>,
    ) {
        *self.state.web_platform_predictions.borrow_mut() = predictions;
    }

    /// `SetOutputGrammarCheckerResult`.
    pub fn set_output_grammar_checker_result(&self, result: GrammarCheckerResult) {
        *self.state.grammar.borrow_mut() = result;
    }

    /// `SetOutputTextSuggesterResult`.
    pub fn set_output_text_suggester_result(&self, result: TextSuggesterResult) {
        *self.state.suggester.borrow_mut() = result;
    }

    /// `SetOutputDetectCornersResult`.
    pub fn set_output_detect_corners_result(&self, result: DetectCornersResult) {
        *self.state.detect_corners.borrow_mut() = result;
    }

    /// `SetOutputImageContentAnnotationResult`.
    pub fn set_output_image_content_annotation_result(&self, result: ImageAnnotationResult) {
        *self.state.image_annotation.borrow_mut() = result;
    }
}

impl ServiceConnection for FakeMlConnection {
    fn get_machine_learning_service(&self) -> &dyn MachineLearningService {
        assert!(
            self.state.initialized.get(),
            "Call Initialize() before GetMachineLearningService()"
        );
        &self.service
    }

    fn bind_machine_learning_service(&self, receiver: PendingReceiver<dyn MachineLearningService>) {
        assert!(
            self.state.initialized.get(),
            "Call Initialize() before BindMachineLearningService()"
        );
        MachineLearningService::clone(&self.service, receiver);
    }

    fn initialize(&self) {
        self.state.initialized.set(true);
    }
}
