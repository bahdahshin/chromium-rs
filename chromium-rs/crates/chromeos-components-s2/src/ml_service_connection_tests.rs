// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `chromeos/services/machine_learning/public/cpp/
//! service_connection_unittest.cc` that use `FakeServiceConnectionImpl`.
//!
//! The C++ tests call the service through mojo, and run a `RunLoop` until the
//! reply arrives. Here a call on a `Remote` is posted to the queue, and
//! [`settle`] runs the queue until it is empty. The shared memory regions
//! are [`Handle`]s: the fake does not read them, so the C++ 256 x 256 region
//! of zeros is represented by a handle.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, Handle, Remote};
use chromium_mojom::chromeos::services::machine_learning::public::mojom::{
    document_scanner::DocumentScannerResultStatus,
    document_scanner::{DetectCornersResult, DocumentScanner, DocumentScannerConfig},
    grammar_checker::{
        GrammarChecker, GrammarCheckerCandidate, GrammarCheckerQuery, GrammarCheckerResult,
        GrammarCheckerResult_Status, GrammarCorrectionFragment,
    },
    graph_executor::{ExecuteResult, GraphExecutor},
    handwriting_recognizer::{
        HandwritingRecognitionQuery, HandwritingRecognizer, HandwritingRecognizerCandidate,
        HandwritingRecognizerResult, HandwritingRecognizerResult_Status, HandwritingRecognizerSpec,
        LoadHandwritingModelResult,
    },
    heatmap_palm_rejection::{
        HeatmapPalmRejectionClient, HeatmapPalmRejectionConfig, HeatmapProcessedEvent,
        LoadHeatmapPalmRejectionResult,
    },
    image_content_annotation::{
        ImageAnnotationResult, ImageAnnotationResult_Status, ImageAnnotatorConfig,
        ImageContentAnnotator,
    },
    machine_learning_service::{LoadModelResult, MachineLearningService},
    model::{
        BuiltinModelId, BuiltinModelSpec, CreateGraphExecutorResult, FlatBufferModelSpec,
        GraphExecutorOptions, Model,
    },
    soda::{SodaClient, SodaConfig, SodaRecognizer, SpeechRecognizerEvent},
    tensor::{Tensor, ValueList},
    text_classifier::{
        TextAnnotation, TextAnnotationRequest, TextClassifier, TextEntity, TextEntityData,
        TextLanguage,
    },
    text_suggester::{
        MultiWordSuggestionCandidate, TextSuggester, TextSuggesterQuery, TextSuggesterResult,
        TextSuggesterResult_Status, TextSuggesterSpec, TextSuggestionCandidate,
    },
    web_platform_handwriting::{
        HandwritingHints, HandwritingModelConstraint, HandwritingPrediction,
        HandwritingRecognizer as WebPlatformHandwritingRecognizer,
    },
};
use chromium_mojom::mojo::public::mojom::base::shared_memory::ReadOnlySharedMemoryRegion;

use crate::ml_fakes::FakeMlConnection;
use crate::ml_service_connection::{
    get_instance, use_fake_service_connection_for_testing, ServiceConnection,
};

type Slot<T> = Rc<RefCell<Option<T>>>;

/// A callback that stores its reply in the returned slot.
fn slot<T: 'static>() -> (Slot<T>, Box<dyn FnOnce(T)>) {
    let slot: Slot<T> = Rc::new(RefCell::new(None));
    let sink = slot.clone();
    (
        slot,
        Box::new(move |value| *sink.borrow_mut() = Some(value)),
    )
}

fn take<T>(slot: &Slot<T>) -> Option<T> {
    slot.borrow_mut().take()
}

/// Runs the queue until no task is left, so that the replies have arrived.
fn settle(queue: &TaskQueue) {
    queue.run_until_idle();
}

/// Registers a new fake as the service connection, and initializes it, as the
/// C++ test does in `SetUpTestCase`.
fn setup() -> (TaskQueue, Rc<FakeMlConnection>, Rc<dyn ServiceConnection>) {
    let queue = TaskQueue::default();
    let fake = Rc::new(FakeMlConnection::new());
    let fake_dyn: Rc<dyn ServiceConnection> = fake.clone();
    use_fake_service_connection_for_testing(Some(&fake_dyn));
    let connection = get_instance(|| None).expect("the fake is set");
    connection.initialize();
    (queue, fake, connection)
}

fn load_text_classifier(
    queue: &TaskQueue,
    connection: &Rc<dyn ServiceConnection>,
) -> Remote<dyn TextClassifier> {
    let (pending, receiver) = pipe::<dyn TextClassifier>(queue);
    let classifier = pending.bind();
    let (loaded, on_loaded) = slot::<LoadModelResult>();
    connection
        .get_machine_learning_service()
        .load_text_classifier(receiver, on_loaded);
    assert_eq!(take(&loaded), Some(LoadModelResult::OK));
    assert!(classifier.is_connected());
    classifier
}

fn load_image_annotator(
    queue: &TaskQueue,
    connection: &Rc<dyn ServiceConnection>,
) -> Remote<dyn ImageContentAnnotator> {
    let (pending, receiver) = pipe::<dyn ImageContentAnnotator>(queue);
    let annotator = pending.bind();
    let (loaded, on_loaded) = slot::<LoadModelResult>();
    connection
        .get_machine_learning_service()
        .load_image_annotator(ImageAnnotatorConfig::default(), receiver, on_loaded);
    assert_eq!(take(&loaded), Some(LoadModelResult::OK));
    assert!(annotator.is_connected());
    annotator
}

/// Creates a graph executor on `model`, and runs it. The output must be the
/// one tensor that the test set, with `expected_value` as its first value.
fn create_graph_executor_and_execute(
    queue: &TaskQueue,
    model: &Remote<dyn Model>,
    expected_value: f64,
) {
    let (pending_graph, graph_receiver) = pipe::<dyn GraphExecutor>(queue);
    let graph: Remote<dyn GraphExecutor> = pending_graph.bind();
    let (created, on_created) = slot::<CreateGraphExecutorResult>();
    model.call(move |m| {
        m.create_graph_executor(GraphExecutorOptions::default(), graph_receiver, on_created);
    });
    settle(queue);
    assert_eq!(take(&created), Some(CreateGraphExecutorResult::OK));
    assert!(graph.is_connected());

    let executed: Slot<(ExecuteResult, Option<Vec<Tensor>>)> = Rc::new(RefCell::new(None));
    let sink = executed.clone();
    graph.call(move |g| {
        g.execute(
            BTreeMap::new(),
            Vec::new(),
            Box::new(move |result, outputs| *sink.borrow_mut() = Some((result, outputs))),
        );
    });
    settle(queue);
    let (result, outputs) = take(&executed).expect("Execute replies");
    assert_eq!(result, ExecuteResult::OK);
    let outputs = outputs.expect("the outputs are present");
    assert_eq!(outputs.len(), 1);
    match &outputs[0].data {
        ValueList::FloatList(list) => assert_eq!(list.value[0], expected_value),
        _ => panic!("the output is not a float list"),
    }
}

// Tests the fake ML service for builtin model.
#[test]
fn fake_service_connection_for_builtin_model() {
    let (queue, fake, connection) = setup();
    let expected_value = 200.002;
    fake.set_output_value(vec![1], vec![expected_value]);

    let (pending_model, model_receiver) = pipe::<dyn Model>(&queue);
    let model: Remote<dyn Model> = pending_model.bind();
    let (loaded, on_loaded) = slot::<LoadModelResult>();
    connection
        .get_machine_learning_service()
        .load_builtin_model(
            BuiltinModelSpec {
                id: BuiltinModelId::TEST_MODEL,
            },
            model_receiver,
            on_loaded,
        );
    assert_eq!(take(&loaded), Some(LoadModelResult::OK));
    assert!(model.is_connected());

    create_graph_executor_and_execute(&queue, &model, expected_value);
}

// Tests the fake ML service for flatbuffer model.
#[test]
fn fake_service_connection_for_flat_buffer_model() {
    let (queue, fake, connection) = setup();
    let expected_value = 200.002;
    fake.set_output_value(vec![1], vec![expected_value]);

    let (pending_model, model_receiver) = pipe::<dyn Model>(&queue);
    let model: Remote<dyn Model> = pending_model.bind();
    let (loaded, on_loaded) = slot::<LoadModelResult>();
    connection
        .get_machine_learning_service()
        .load_flat_buffer_model(FlatBufferModelSpec::default(), model_receiver, on_loaded);
    assert_eq!(take(&loaded), Some(LoadModelResult::OK));
    assert!(model.is_connected());

    create_graph_executor_and_execute(&queue, &model, expected_value);
}

// Tests the fake ML service for text classifier annotation.
#[test]
fn fake_service_connection_for_text_classifier_annotation() {
    let (queue, fake, connection) = setup();
    let dummy_data = TextEntityData::NumericValue(123456789.0);
    let entities = vec![TextEntity {
        name: "dummy".to_string(),
        confidence_score: 1.0,
        data: dummy_data,
    }];
    fake.set_output_annotation(vec![TextAnnotation {
        start_offset: 123,
        end_offset: 321,
        entities,
    }]);

    let text_classifier = load_text_classifier(&queue, &connection);
    let (annotated, on_annotated) = slot::<Vec<TextAnnotation>>();
    text_classifier.call(move |c| c.annotate(TextAnnotationRequest::default(), on_annotated));
    settle(&queue);

    let annotations = take(&annotated).expect("Annotate replies");
    assert_eq!(annotations[0].start_offset, 123);
    assert_eq!(annotations[0].end_offset, 321);
    assert_eq!(annotations[0].entities[0].name, "dummy");
    assert_eq!(annotations[0].entities[0].confidence_score, 1.0);
    match annotations[0].entities[0].data {
        TextEntityData::NumericValue(value) => assert_eq!(value, 123456789.0),
        _ => panic!("the entity is not numeric"),
    }
}

// Tests the fake ML service for text classifier language identification.
#[test]
fn fake_service_connection_for_text_classifier_find_languages() {
    let (queue, fake, connection) = setup();
    fake.set_output_languages(vec![
        TextLanguage {
            locale: "en".to_string(),
            confidence: 0.9,
        },
        TextLanguage {
            locale: "fr".to_string(),
            confidence: 0.1,
        },
    ]);

    let text_classifier = load_text_classifier(&queue, &connection);
    let input_text = "dummy input text";
    let (found, on_found) = slot::<Vec<TextLanguage>>();
    text_classifier.call(move |c| c.find_languages(input_text.to_string(), on_found));
    settle(&queue);

    let languages = take(&found).expect("FindLanguages replies");
    assert_eq!(languages.len(), 2);
    assert_eq!(languages[0].locale, "en");
    assert_eq!(languages[0].confidence, 0.9);
    assert_eq!(languages[1].locale, "fr");
    assert_eq!(languages[1].confidence, 0.1);
}

// Tests the fake ML service for handwriting.
#[test]
fn fake_hand_writing_recognizer() {
    let (queue, fake, connection) = setup();
    fake.set_output_handwriting_recognizer_result(HandwritingRecognizerResult {
        status: HandwritingRecognizerResult_Status::OK,
        candidates: vec![HandwritingRecognizerCandidate {
            text: "cat".to_string(),
            score: 0.5,
            ..Default::default()
        }],
    });

    let (pending, receiver) = pipe::<dyn HandwritingRecognizer>(&queue);
    let recognizer: Remote<dyn HandwritingRecognizer> = pending.bind();
    let (loaded, on_loaded) = slot::<LoadHandwritingModelResult>();
    connection
        .get_machine_learning_service()
        .load_handwriting_model(
            HandwritingRecognizerSpec {
                language: "en".to_string(),
                ..Default::default()
            },
            receiver,
            on_loaded,
        );
    assert_eq!(take(&loaded), Some(LoadHandwritingModelResult::OK));
    assert!(recognizer.is_connected());

    let (recognized, on_recognized) = slot::<HandwritingRecognizerResult>();
    recognizer.call(move |r| r.recognize(HandwritingRecognitionQuery::default(), on_recognized));
    settle(&queue);

    let result = take(&recognized).expect("Recognize replies");
    assert_eq!(result.status, HandwritingRecognizerResult_Status::OK);
    assert_eq!(result.candidates[0].text, "cat");
    assert_eq!(result.candidates[0].score, 0.5);
}

// Tests the fake ML service for web platform handwriting recognizer.
#[test]
fn fake_web_platform_hand_writing_recognizer() {
    let (queue, fake, connection) = setup();
    fake.set_output_web_platform_handwriting_recognizer_result(vec![HandwritingPrediction {
        text: "recognition1".to_string(),
        ..Default::default()
    }]);

    let (pending, receiver) = pipe::<dyn WebPlatformHandwritingRecognizer>(&queue);
    let recognizer: Remote<dyn WebPlatformHandwritingRecognizer> = pending.bind();
    let constraint = HandwritingModelConstraint {
        languages: vec!["en".to_string()],
    };
    let (loaded, on_loaded) = slot::<LoadHandwritingModelResult>();
    connection
        .get_machine_learning_service()
        .load_web_platform_handwriting_model(constraint, receiver, on_loaded);
    assert_eq!(take(&loaded), Some(LoadHandwritingModelResult::OK));
    assert!(recognizer.is_connected());

    let (predicted, on_predicted) = slot::<Option<Vec<HandwritingPrediction>>>();
    recognizer.call(move |r| {
        r.get_prediction(Vec::new(), HandwritingHints::default(), on_predicted);
    });
    settle(&queue);

    let predictions = take(&predicted)
        .expect("GetPrediction replies")
        .expect("the predictions have a value");
    assert_eq!(predictions.len(), 1);
}

// Tests the fake ML service for grammar checker.
#[test]
fn fake_grammar_checker() {
    let (queue, fake, connection) = setup();
    fake.set_output_grammar_checker_result(GrammarCheckerResult {
        status: GrammarCheckerResult_Status::OK,
        candidates: vec![GrammarCheckerCandidate {
            text: "cat".to_string(),
            score: 0.5,
            fragments: vec![GrammarCorrectionFragment {
                offset: 3,
                length: 5,
                replacement: "dog".to_string(),
            }],
        }],
    });

    let (pending, receiver) = pipe::<dyn GrammarChecker>(&queue);
    let checker: Remote<dyn GrammarChecker> = pending.bind();
    let (loaded, on_loaded) = slot::<LoadModelResult>();
    connection
        .get_machine_learning_service()
        .load_grammar_checker(receiver, on_loaded);
    assert_eq!(take(&loaded), Some(LoadModelResult::OK));
    assert!(checker.is_connected());

    let (checked, on_checked) = slot::<GrammarCheckerResult>();
    checker.call(move |c| c.check(GrammarCheckerQuery::default(), on_checked));
    settle(&queue);

    let result = take(&checked).expect("Check replies");
    assert_eq!(result.status, GrammarCheckerResult_Status::OK);
    assert_eq!(result.candidates.len(), 1);
    let candidate = &result.candidates[0];
    assert_eq!(candidate.text, "cat");
    assert_eq!(candidate.score, 0.5);
    assert_eq!(candidate.fragments.len(), 1);
    assert_eq!(candidate.fragments[0].offset, 3);
    assert_eq!(candidate.fragments[0].length, 5);
    assert_eq!(candidate.fragments[0].replacement, "dog");
}

// Tests the fake ML service for text suggester.
#[test]
fn fake_text_suggester() {
    let (queue, fake, connection) = setup();
    fake.set_output_text_suggester_result(TextSuggesterResult {
        status: TextSuggesterResult_Status::OK,
        candidates: vec![TextSuggestionCandidate::MultiWord(
            MultiWordSuggestionCandidate {
                text: "hello".to_string(),
                normalized_score: 0.5,
            },
        )],
    });

    let (pending, receiver) = pipe::<dyn TextSuggester>(&queue);
    let suggester: Remote<dyn TextSuggester> = pending.bind();
    let (loaded, on_loaded) = slot::<LoadModelResult>();
    connection
        .get_machine_learning_service()
        .load_text_suggester(receiver, Some(TextSuggesterSpec::default()), on_loaded);
    assert_eq!(take(&loaded), Some(LoadModelResult::OK));
    assert!(suggester.is_connected());

    let (suggested, on_suggested) = slot::<TextSuggesterResult>();
    suggester.call(move |s| s.suggest(TextSuggesterQuery::default(), on_suggested));
    settle(&queue);

    let result = take(&suggested).expect("Suggest replies");
    assert_eq!(result.status, TextSuggesterResult_Status::OK);
    assert_eq!(result.candidates.len(), 1);
    match &result.candidates[0] {
        TextSuggestionCandidate::MultiWord(candidate) => {
            assert_eq!(candidate.text, "hello");
            assert_eq!(candidate.normalized_score, 0.5);
        }
    }
}

// Tests the fake ML service for document scanner.
#[test]
fn fake_document_scanner() {
    let (queue, fake, connection) = setup();
    let (pending, receiver) = pipe::<dyn DocumentScanner>(&queue);
    let scanner: Remote<dyn DocumentScanner> = pending.bind();
    let (loaded, on_loaded) = slot::<LoadModelResult>();
    connection
        .get_machine_learning_service()
        .load_document_scanner(receiver, Some(DocumentScannerConfig::default()), on_loaded);
    assert_eq!(take(&loaded), Some(LoadModelResult::OK));
    assert!(scanner.is_connected());

    fake.set_output_detect_corners_result(DetectCornersResult {
        status: DocumentScannerResultStatus::OK,
        corners: Vec::new(),
    });
    let (detected, on_detected) = slot::<DetectCornersResult>();
    let region = ReadOnlySharedMemoryRegion { buffer: Handle(1) };
    scanner.call(move |s| s.detect_corners_from_nv12_image(region, on_detected));
    settle(&queue);

    let result = take(&detected).expect("DetectCornersFromNV12Image replies");
    assert_eq!(result.status, DocumentScannerResultStatus::OK);
    assert!(result.corners.is_empty());
}

// Tests the fake ML service for image content annotator.
#[test]
fn fak_annotate_encoded_image() {
    let (queue, fake, connection) = setup();
    let annotator = load_image_annotator(&queue, &connection);
    fake.set_output_image_content_annotation_result(ImageAnnotationResult {
        status: ImageAnnotationResult_Status::OK,
        annotations: Vec::new(),
    });

    let (annotated, on_annotated) = slot::<ImageAnnotationResult>();
    let region = ReadOnlySharedMemoryRegion { buffer: Handle(1) };
    annotator.call(move |a| a.annotate_encoded_image(region, on_annotated));
    settle(&queue);

    let result = take(&annotated).expect("AnnotateEncodedImage replies");
    assert_eq!(result.status, ImageAnnotationResult_Status::OK);
    assert!(result.annotations.is_empty());
}

// Tests the fake ML service for raw image annotation.
#[test]
fn fak_annotate_raw_image() {
    let (queue, fake, connection) = setup();
    let annotator = load_image_annotator(&queue, &connection);
    fake.set_output_image_content_annotation_result(ImageAnnotationResult {
        status: ImageAnnotationResult_Status::OK,
        annotations: Vec::new(),
    });

    let (annotated, on_annotated) = slot::<ImageAnnotationResult>();
    let region = ReadOnlySharedMemoryRegion { buffer: Handle(1) };
    annotator.call(move |a| a.annotate_raw_image(region, 256, 256, 10, on_annotated));
    settle(&queue);

    let result = take(&annotated).expect("AnnotateRawImage replies");
    assert_eq!(result.status, ImageAnnotationResult_Status::OK);
    assert!(result.annotations.is_empty());
}

/// The heatmap client of the C++ test: it ignores the events.
struct TestHeatmapClient;

impl HeatmapPalmRejectionClient for TestHeatmapClient {
    fn on_heatmap_processed_event(&self, _event: HeatmapProcessedEvent) {}
}

/// The SODA client of the C++ test: it ignores the events.
struct TestSodaClient;

impl SodaClient for TestSodaClient {
    fn on_start(&self) {}
    fn on_stop(&self) {}
    fn on_speech_recognizer_event(&self, _event: SpeechRecognizerEvent) {}
}

// Tests that LoadHeatmapPalmRejection runs OK (no crash) in a basic Mojo
// environment.
#[test]
fn load_heatmap_palm_rejection() {
    let (queue, _fake, connection) = setup();
    let (client_remote, client_receiver) = pipe::<dyn HeatmapPalmRejectionClient>(&queue);
    let _heatmap_client = client_receiver.bind(Rc::new(TestHeatmapClient));
    let (loaded, on_loaded) = slot::<LoadHeatmapPalmRejectionResult>();
    connection
        .get_machine_learning_service()
        .load_heatmap_palm_rejection(
            HeatmapPalmRejectionConfig::default(),
            client_remote,
            on_loaded,
        );
    assert_eq!(take(&loaded), Some(LoadHeatmapPalmRejectionResult::OK));
}

// Tests the fake ML service for binding ml_service receiver.
#[test]
fn bind_machine_learning_service() {
    let (queue, _fake, connection) = setup();
    let (pending_ml_service, ml_service_receiver) = pipe::<dyn MachineLearningService>(&queue);
    connection.bind_machine_learning_service(ml_service_receiver);
    let ml_service = pending_ml_service.bind();
    assert!(ml_service.is_connected());

    // Check the bound ml_service remote can be used to call
    // MachineLearningService methods.
    let (pending_model, model_receiver) = pipe::<dyn Model>(&queue);
    let model: Remote<dyn Model> = pending_model.bind();
    let (loaded, on_loaded) = slot::<LoadModelResult>();
    ml_service.call(move |service| {
        service.load_builtin_model(
            BuiltinModelSpec {
                id: BuiltinModelId::TEST_MODEL,
            },
            model_receiver,
            on_loaded,
        );
    });
    settle(&queue);
    assert_eq!(take(&loaded), Some(LoadModelResult::OK));
    assert!(model.is_connected());
}

// Tests that LoadSpeechRecognizer runs OK without a crash in a basic Mojo
// Environment.
#[test]
fn load_speech_recognizer_and_callback() {
    let (queue, _fake, connection) = setup();
    let (pending_recognizer, recognizer_receiver) = pipe::<dyn SodaRecognizer>(&queue);
    let soda_recognizer = pending_recognizer.bind();
    let (pending_client, client_receiver) = pipe::<dyn SodaClient>(&queue);
    let _soda_client = client_receiver.bind(Rc::new(TestSodaClient));
    let (loaded, on_loaded) = slot::<LoadModelResult>();
    connection
        .get_machine_learning_service()
        .load_speech_recognizer(
            SodaConfig::default(),
            pending_client,
            recognizer_receiver,
            on_loaded,
        );
    assert_eq!(take(&loaded), Some(LoadModelResult::OK));
    assert!(soda_recognizer.is_connected());
}
