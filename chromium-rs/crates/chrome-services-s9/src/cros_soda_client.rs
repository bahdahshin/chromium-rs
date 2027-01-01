// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/speech/soda/cros_soda_client.h` and `.cc`.
//!
//! `CrosSodaClient` wraps the ML Service connection for SODA on Chrome. It
//! implements [`SodaClient`] itself, as the C++ class implements the mojom
//! interface. The receiver that the ML service calls is bound to a small
//! target that holds a `Weak` reference to the client, so the client does
//! not own its own receiver.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, Receiver, Remote};
use chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::{
    LoadModelResult, MachineLearningService,
};
use chromium_mojom::chromeos::services::machine_learning::public::mojom::soda::{
    FinalResult, PartialResult, SodaClient, SodaConfig, SodaRecognizer, SpeechRecognizerEvent,
};
use chromium_mojom::media::mojo::mojom::speech_recognition::{
    AsrSwitchResult, ConfidenceLevel, HypothesisParts, SpeechRecognitionResult, TimingInformation,
};
use chromeos_components_s2::ml_service_connection::ServiceConnection;

/// `CrosSodaClient::TranscriptionResultCallback`.
pub type TranscriptionResultCallback = Rc<dyn Fn(SpeechRecognitionResult)>;

/// `CrosSodaClient::OnStopCallback`.
pub type OnStopCallback = Rc<dyn Fn()>;

/// `CrosSodaClient::OnLanguageIdentificationEventCallback`.
pub type OnLanguageIdentificationEventCallback =
    Rc<dyn Fn(String, ConfidenceLevel, AsrSwitchResult)>;

/// Converts the `GetSpeechRecognitionResultFromFinalEvent` of the anonymous
/// namespace. The caller makes sure that the hypotheses are not empty, as the
/// C++ does.
fn get_speech_recognition_result_from_final_event(
    final_event: &FinalResult,
) -> SpeechRecognitionResult {
    let mut result = SpeechRecognitionResult {
        transcription: final_event
            .final_hypotheses
            .first()
            .cloned()
            .unwrap_or_default(),
        is_final: true,
        timing_information: None,
    };

    let (Some(timing_event), Some(hypothesis_parts)) =
        (&final_event.timing_event, &final_event.hypothesis_part)
    else {
        return result;
    };

    let timing = TimingInformation {
        audio_start_time: timing_event.audio_start_time,
        audio_end_time: timing_event.event_end_time,
        hypothesis_parts: Some(
            hypothesis_parts
                .iter()
                .map(|part| HypothesisParts {
                    text: part.text.clone(),
                    hypothesis_part_offset: part.alignment,
                })
                .collect(),
        ),
        originating_media_timestamps: None,
    };
    result.timing_information = Some(timing);
    result
}

/// Receives the calls of the ML service for one [`CrosSodaClient`]. It holds
/// the client only weakly.
struct SodaClientTarget {
    owner: Weak<CrosSodaClient>,
}

impl SodaClient for SodaClientTarget {
    fn on_start(&self) {
        if let Some(owner) = self.owner.upgrade() {
            owner.on_start();
        }
    }

    fn on_stop(&self) {
        if let Some(owner) = self.owner.upgrade() {
            owner.on_stop();
        }
    }

    fn on_speech_recognizer_event(&self, event: SpeechRecognizerEvent) {
        if let Some(owner) = self.owner.upgrade() {
            owner.on_speech_recognizer_event(event);
        }
    }
}

/// Client that wraps the ML Service connection for SODA on Chrome.
///
/// The C++ constructor takes no arguments. Here the object is made with
/// [`CrosSodaClient::new`] in an `Rc`, and it takes the task queue of the
/// sequence that owns the Mojo pipes.
pub struct CrosSodaClient {
    queue: TaskQueue,
    // The callbacks are cloned out of their cells before they run, so that a
    // callback may call back into the client.
    transcription_callback: RefCell<Option<TranscriptionResultCallback>>,
    stop_callback: RefCell<Option<OnStopCallback>>,
    langid_callback: RefCell<Option<OnLanguageIdentificationEventCallback>>,
    is_initialized: Cell<bool>,
    sample_rate: Cell<i32>,
    channel_count: Cell<i32>,
    soda_recognizer: RefCell<Option<Remote<dyn SodaRecognizer>>>,
    soda_client: RefCell<Option<Receiver<dyn SodaClient>>>,
    ml_service: RefCell<Option<Remote<dyn MachineLearningService>>>,
}

impl CrosSodaClient {
    /// `CrosSodaClient::CrosSodaClient()`. The client is not initialized until
    /// [`CrosSodaClient::reset`] is called.
    pub fn new(queue: &TaskQueue) -> Rc<Self> {
        Rc::new(Self {
            queue: queue.clone(),
            transcription_callback: RefCell::new(None),
            stop_callback: RefCell::new(None),
            langid_callback: RefCell::new(None),
            is_initialized: Cell::new(false),
            sample_rate: Cell::new(0),
            channel_count: Cell::new(0),
            soda_recognizer: RefCell::new(None),
            soda_client: RefCell::new(None),
            ml_service: RefCell::new(None),
        })
    }

    /// `AddAudio`: adds audio to this soda client. Only makes sense when
    /// initialized. Asynchronous callbacks to the [`SodaClient`] methods run
    /// later.
    pub fn add_audio(&self, audio_buffer: &[u8]) {
        debug_assert!(
            self.is_initialized(),
            "Unable to add audio before starting."
        );
        if let Some(recognizer) = self.soda_recognizer.borrow().as_ref() {
            let audio = audio_buffer.to_vec();
            recognizer.call(move |r| r.add_audio(audio));
        }
    }

    /// `MarkDone`: notifies the soda client to stop speech recognition after
    /// processing the audio it has received so far.
    pub fn mark_done(&self) {
        debug_assert!(self.is_initialized(), "Can't mark as done before starting");
        if let Some(recognizer) = self.soda_recognizer.borrow().as_ref() {
            recognizer.call(|r| r.mark_done());
        }
    }

    /// `DidAudioPropertyChange`: checks if the sample rate or channel count
    /// changed between calls.
    pub fn did_audio_property_change(&self, sample_rate: i32, channel_count: i32) -> bool {
        !self.is_initialized()
            || self.sample_rate.get() != sample_rate
            || self.channel_count.get() != channel_count
    }

    /// `IsInitialized`.
    pub fn is_initialized(&self) -> bool {
        self.is_initialized.get()
    }

    /// `Reset`: resets this client with the provided configuration, and sends
    /// recognition callbacks of (text, is_final) to the given callbacks.
    ///
    /// `connection` is the result of `ServiceConnection::GetInstance()` in the
    /// C++, which the caller passes in.
    pub fn reset(
        self: &Rc<Self>,
        connection: &dyn ServiceConnection,
        soda_config: SodaConfig,
        transcription_callback: TranscriptionResultCallback,
        stop_callback: OnStopCallback,
        langid_callback: OnLanguageIdentificationEventCallback,
    ) {
        // The C++ stores the rates as int, from the uint32 fields.
        self.sample_rate.set(soda_config.sample_rate as i32);
        self.channel_count.set(soda_config.channel_count as i32);
        if self.is_initialized.get() {
            if let Some(recognizer) = self.soda_recognizer.borrow().as_ref() {
                recognizer.call(|r| r.stop());
            }
        }
        // Drop the old ends. They are taken out of their cells first, so that
        // the drop does not run while a cell is borrowed.
        let old_recognizer = self.soda_recognizer.replace(None);
        let old_client = self.soda_client.replace(None);
        let old_service = self.ml_service.replace(None);
        drop(old_recognizer);
        drop(old_client);
        drop(old_service);
        self.is_initialized.set(true);

        let (service_remote, service_receiver) = pipe::<dyn MachineLearningService>(&self.queue);
        connection.bind_machine_learning_service(service_receiver);
        let service = service_remote.bind();

        // The client pipe: the ML service calls this client through the
        // receiver, which stays here.
        let (client_remote, client_receiver) = pipe::<dyn SodaClient>(&self.queue);
        let target = Rc::new(SodaClientTarget {
            owner: Rc::downgrade(self),
        });
        *self.soda_client.borrow_mut() = Some(client_receiver.bind(target));

        // The recognizer pipe: this client calls the recognizer through the
        // remote, and the ML service binds the receiver.
        let (recognizer_remote, recognizer_receiver) = pipe::<dyn SodaRecognizer>(&self.queue);
        let recognizer = recognizer_remote.bind();

        let model_callback = Box::new(move |result: LoadModelResult| {
            // LOG(DFATAL): a fatal error in debug builds, a log line otherwise.
            debug_assert!(
                result == LoadModelResult::OK,
                "Could not load recognizer, error: {result:?}"
            );
        });
        service.call(move |ml| {
            ml.load_speech_recognizer(
                soda_config,
                client_remote,
                recognizer_receiver,
                model_callback,
            );
        });

        *self.transcription_callback.borrow_mut() = Some(transcription_callback);
        *self.stop_callback.borrow_mut() = Some(stop_callback);
        *self.langid_callback.borrow_mut() = Some(langid_callback);
        *self.ml_service.borrow_mut() = Some(service);
        *self.soda_recognizer.borrow_mut() = Some(recognizer);

        // Ensure this one is started.
        if let Some(recognizer) = self.soda_recognizer.borrow().as_ref() {
            recognizer.call(|r| r.start());
        }
    }

    fn on_stop(&self) {
        let callback = self.stop_callback.borrow().clone();
        if let Some(callback) = callback {
            callback();
        }
    }

    fn on_start(&self) {
        // Do nothing OnStart.
    }

    fn on_speech_recognizer_event(&self, event: SpeechRecognizerEvent) {
        match event {
            SpeechRecognizerEvent::FinalResult(final_result) => {
                if !final_result.final_hypotheses.is_empty() {
                    let callback = self.transcription_callback.borrow().clone();
                    if let Some(callback) = callback {
                        callback(get_speech_recognition_result_from_final_event(
                            &final_result,
                        ));
                    }
                }
            }
            SpeechRecognizerEvent::PartialResult(PartialResult { partial_text, .. }) => {
                if let Some(partial_hyp) = partial_text.first() {
                    let callback = self.transcription_callback.borrow().clone();
                    if let Some(callback) = callback {
                        callback(SpeechRecognitionResult {
                            transcription: partial_hyp.clone(),
                            is_final: false,
                            timing_information: None,
                        });
                    }
                }
            }
            SpeechRecognizerEvent::LangidEvent(langid_event) => {
                // The C++ casts the values to the enums. A value that the
                // enum does not have is rejected by the mojo validation of
                // the receiving end, so it is dropped here.
                let confidence = ConfidenceLevel::from_i32(langid_event.confidence_level);
                let switch_result =
                    AsrSwitchResult::from_i32(langid_event.asr_switch_result as i32);
                let callback = self.langid_callback.borrow().clone();
                if let (Some(callback), Some(confidence), Some(switch_result)) =
                    (callback, confidence, switch_result)
                {
                    callback(langid_event.language, confidence, switch_result);
                }
            }
            // The C++ logs an error for the other kinds of events, and does
            // nothing for audio and endpointer events.
            SpeechRecognizerEvent::AudioEvent(_)
            | SpeechRecognizerEvent::EndpointerEvent(_)
            | SpeechRecognizerEvent::LabelCorrectionEvent(_) => {}
        }
    }
}

impl SodaClient for CrosSodaClient {
    fn on_start(&self) {
        CrosSodaClient::on_start(self);
    }

    fn on_stop(&self) {
        CrosSodaClient::on_stop(self);
    }

    fn on_speech_recognizer_event(&self, event: SpeechRecognizerEvent) {
        CrosSodaClient::on_speech_recognizer_event(self, event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
    use chromium_mojom::chromeos::services::machine_learning::public::mojom::soda::{
        AsrSwitchResult as SodaAsrSwitchResult, EndpointerEvent, EndpointerType, EndpointReason,
        FinalResult as SodaFinalResult, HypothesisPartInResult, LangIdEvent, PartialResult as SodaPartialResult,
        TimingInfo,
    };
    use chromium_mojom::chromeos::services::machine_learning::public::mojom::machine_learning_service::LoadModelResult as Load;

    /// The fake of `MachineLearningService`. Only `load_speech_recognizer`
    /// does anything. It keeps the pipes that the client gives it.
    struct FakeMl {
        log: Rc<RefCell<Vec<String>>>,
        client: RefCell<Option<Remote<dyn SodaClient>>>,
        recognizer_receiver: RefCell<Option<Receiver<dyn SodaRecognizer>>>,
        recognizer: Rc<FakeRecognizer>,
    }

    struct FakeRecognizer {
        log: Rc<RefCell<Vec<String>>>,
    }

    impl FakeRecognizer {
        fn record(&self, entry: String) {
            let mut log = self.log.take();
            log.push(entry);
            self.log.replace(log);
        }
    }

    impl SodaRecognizer for FakeRecognizer {
        fn add_audio(&self, audio: Vec<u8>) {
            self.record(format!("add_audio {audio:?}"));
        }
        fn stop(&self) {
            self.record("stop".to_string());
        }
        fn start(&self) {
            self.record("start".to_string());
        }
        fn mark_done(&self) {
            self.record("mark_done".to_string());
        }
    }

    impl MachineLearningService for FakeMl {
        fn clone(&self, _receiver: PendingReceiver<dyn MachineLearningService>) {}
        fn load_builtin_model(
            &self,
            _spec: chromium_mojom::chromeos::services::machine_learning::public::mojom::model::BuiltinModelSpec,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::model::Model>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }
        fn load_flat_buffer_model(
            &self,
            _spec: chromium_mojom::chromeos::services::machine_learning::public::mojom::model::FlatBufferModelSpec,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::model::Model>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }
        fn load_text_classifier(
            &self,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::text_classifier::TextClassifier>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }
        fn load_handwriting_model(
            &self,
            _spec: chromium_mojom::chromeos::services::machine_learning::public::mojom::handwriting_recognizer::HandwritingRecognizerSpec,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::handwriting_recognizer::HandwritingRecognizer>,
            _callback: Box<dyn FnOnce(chromium_mojom::chromeos::services::machine_learning::public::mojom::handwriting_recognizer::LoadHandwritingModelResult)>,
        ) {
        }
        fn load_speech_recognizer(
            &self,
            config: SodaConfig,
            soda_client: PendingRemote<dyn SodaClient>,
            soda_recognizer: PendingReceiver<dyn SodaRecognizer>,
            callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
            let mut log = self.log.take();
            log.push(format!(
                "load {} {}",
                config.sample_rate, config.channel_count
            ));
            self.log.replace(log);
            *self.client.borrow_mut() = Some(soda_client.bind());
            *self.recognizer_receiver.borrow_mut() =
                Some(soda_recognizer.bind(self.recognizer.clone()));
            callback(Load::OK);
        }
        fn load_grammar_checker(
            &self,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::grammar_checker::GrammarChecker>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }
        fn load_text_suggester(
            &self,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::text_suggester::TextSuggester>,
            _spec: Option<chromium_mojom::chromeos::services::machine_learning::public::mojom::text_suggester::TextSuggesterSpec>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }
        fn load_web_platform_handwriting_model(
            &self,
            _constraint: chromium_mojom::chromeos::services::machine_learning::public::mojom::web_platform_handwriting::HandwritingModelConstraint,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::web_platform_handwriting::HandwritingRecognizer>,
            _callback: Box<dyn FnOnce(chromium_mojom::chromeos::services::machine_learning::public::mojom::handwriting_recognizer::LoadHandwritingModelResult)>,
        ) {
        }
        fn load_document_scanner(
            &self,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::document_scanner::DocumentScanner>,
            _config: Option<chromium_mojom::chromeos::services::machine_learning::public::mojom::document_scanner::DocumentScannerConfig>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }
        fn load_image_annotator(
            &self,
            _config: chromium_mojom::chromeos::services::machine_learning::public::mojom::image_content_annotation::ImageAnnotatorConfig,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::image_content_annotation::ImageContentAnnotator>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }
        fn load_heatmap_palm_rejection(
            &self,
            _config: chromium_mojom::chromeos::services::machine_learning::public::mojom::heatmap_palm_rejection::HeatmapPalmRejectionConfig,
            _client: PendingRemote<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::heatmap_palm_rejection::HeatmapPalmRejectionClient>,
            _callback: Box<dyn FnOnce(chromium_mojom::chromeos::services::machine_learning::public::mojom::heatmap_palm_rejection::LoadHeatmapPalmRejectionResult)>,
        ) {
        }
        fn removed_4(
            &self,
            _spec: chromium_mojom::chromeos::services::machine_learning::public::mojom::handwriting_recognizer::HandwritingRecognizerSpec,
            _receiver: PendingReceiver<dyn chromium_mojom::chromeos::services::machine_learning::public::mojom::handwriting_recognizer::HandwritingRecognizer>,
            _callback: Box<dyn FnOnce(LoadModelResult)>,
        ) {
        }
    }

    /// The fake `ServiceConnection`: it binds the receiver to its fake
    /// service.
    struct FakeConnection {
        ml: Rc<FakeMl>,
        ml_receiver: RefCell<Option<Receiver<dyn MachineLearningService>>>,
    }

    impl ServiceConnection for FakeConnection {
        fn get_machine_learning_service(&self) -> &dyn MachineLearningService {
            self.ml.as_ref()
        }
        fn bind_machine_learning_service(
            &self,
            receiver: PendingReceiver<dyn MachineLearningService>,
        ) {
            *self.ml_receiver.borrow_mut() = Some(receiver.bind(self.ml.clone()));
        }
        fn initialize(&self) {}
    }

    struct Fixture {
        queue: TaskQueue,
        log: Rc<RefCell<Vec<String>>>,
        connection: FakeConnection,
        client: Rc<CrosSodaClient>,
        transcripts: Rc<RefCell<Vec<SpeechRecognitionResult>>>,
        stops: Rc<Cell<u32>>,
        langids: Rc<RefCell<Vec<(String, ConfidenceLevel, AsrSwitchResult)>>>,
    }

    fn fixture() -> Fixture {
        let queue = TaskQueue::default();
        let log = Rc::new(RefCell::new(Vec::new()));
        let recognizer = Rc::new(FakeRecognizer {
            log: Rc::clone(&log),
        });
        let ml = Rc::new(FakeMl {
            log: Rc::clone(&log),
            client: RefCell::new(None),
            recognizer_receiver: RefCell::new(None),
            recognizer,
        });
        Fixture {
            client: CrosSodaClient::new(&queue),
            queue,
            log,
            connection: FakeConnection {
                ml,
                ml_receiver: RefCell::new(None),
            },
            transcripts: Rc::new(RefCell::new(Vec::new())),
            stops: Rc::new(Cell::new(0)),
            langids: Rc::new(RefCell::new(Vec::new())),
        }
    }

    fn config(rate: u32, channels: u32) -> SodaConfig {
        SodaConfig {
            sample_rate: rate,
            channel_count: channels,
            ..Default::default()
        }
    }

    impl Fixture {
        fn reset(&self, rate: u32, channels: u32) {
            let transcripts = Rc::clone(&self.transcripts);
            let stops = Rc::clone(&self.stops);
            let langids = Rc::clone(&self.langids);
            self.client.reset(
                &self.connection,
                config(rate, channels),
                Rc::new(move |result| {
                    let mut all = transcripts.take();
                    all.push(result);
                    transcripts.replace(all);
                }),
                Rc::new(move || stops.set(stops.get() + 1)),
                Rc::new(move |language, confidence, switch| {
                    let mut all = langids.take();
                    all.push((language, confidence, switch));
                    langids.replace(all);
                }),
            );
            self.queue.run_until_idle();
        }

        /// Sends an event to the client, the way the ML service does.
        fn send_event(&self, event: SpeechRecognizerEvent) {
            {
                let client = self.connection.ml.client.borrow();
                let client = client.as_ref().expect("the client pipe is bound");
                client.call(move |c| c.on_speech_recognizer_event(event));
            }
            self.queue.run_until_idle();
        }

        fn send_stop(&self) {
            {
                let client = self.connection.ml.client.borrow();
                let client = client.as_ref().expect("the client pipe is bound");
                client.call(|c| c.on_stop());
            }
            self.queue.run_until_idle();
        }
    }

    fn log_entries(f: &Fixture) -> Vec<String> {
        let log = f.log.take();
        let copy = log.clone();
        f.log.replace(log);
        copy
    }

    #[test]
    fn not_initialized_before_reset() {
        let f = fixture();
        assert!(!f.client.is_initialized());
        assert!(f.client.did_audio_property_change(16000, 1));
    }

    #[test]
    fn reset_loads_and_starts_recognizer() {
        let f = fixture();
        f.reset(16000, 1);
        assert!(f.client.is_initialized());
        assert_eq!(
            log_entries(&f),
            vec!["load 16000 1".to_string(), "start".to_string()]
        );
    }

    #[test]
    fn did_audio_property_change_compares_rate_and_channels() {
        let f = fixture();
        f.reset(16000, 1);
        assert!(!f.client.did_audio_property_change(16000, 1));
        assert!(f.client.did_audio_property_change(44100, 1));
        assert!(f.client.did_audio_property_change(16000, 2));
    }

    #[test]
    fn add_audio_and_mark_done_reach_the_recognizer() {
        let f = fixture();
        f.reset(16000, 1);
        f.client.add_audio(&[1, 2, 255]);
        f.client.mark_done();
        f.queue.run_until_idle();
        assert_eq!(
            log_entries(&f),
            vec![
                "load 16000 1".to_string(),
                "start".to_string(),
                "add_audio [1, 2, 255]".to_string(),
                "mark_done".to_string(),
            ]
        );
    }

    #[test]
    fn reset_again_stops_the_old_recognizer_first() {
        let f = fixture();
        f.reset(16000, 1);
        f.reset(44100, 2);
        assert_eq!(
            log_entries(&f),
            vec![
                "load 16000 1".to_string(),
                "start".to_string(),
                "stop".to_string(),
                "load 44100 2".to_string(),
                "start".to_string(),
            ]
        );
        assert!(!f.client.did_audio_property_change(44100, 2));
    }

    #[test]
    fn final_result_with_timing_is_reported() {
        let f = fixture();
        f.reset(16000, 1);
        let final_result = SodaFinalResult {
            final_hypotheses: vec!["hello world".to_string()],
            endpoint_reason: EndpointReason::default(),
            timing_event: Some(TimingInfo {
                audio_start_time: TimeDelta::from_micros(100),
                event_end_time: TimeDelta::from_micros(900),
                ..Default::default()
            }),
            hypothesis_part: Some(vec![HypothesisPartInResult {
                text: vec!["hello".to_string(), "world".to_string()],
                alignment: TimeDelta::from_micros(500),
                ..Default::default()
            }]),
        };
        f.send_event(SpeechRecognizerEvent::FinalResult(final_result));
        let got = f.transcripts.take();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].transcription, "hello world");
        assert!(got[0].is_final);
        let timing = got[0].timing_information.clone().expect("timing");
        assert_eq!(timing.audio_start_time, TimeDelta::from_micros(100));
        assert_eq!(timing.audio_end_time, TimeDelta::from_micros(900));
        let parts = timing.hypothesis_parts.expect("parts");
        assert_eq!(parts.len(), 1);
        assert_eq!(
            parts[0].text,
            vec!["hello".to_string(), "world".to_string()]
        );
        assert_eq!(parts[0].hypothesis_part_offset, TimeDelta::from_micros(500));
    }

    #[test]
    fn final_result_without_timing_has_no_timing_information() {
        let f = fixture();
        f.reset(16000, 1);
        f.send_event(SpeechRecognizerEvent::FinalResult(SodaFinalResult {
            final_hypotheses: vec!["hi".to_string()],
            ..Default::default()
        }));
        let got = f.transcripts.take();
        assert_eq!(got.len(), 1);
        assert!(got[0].timing_information.is_none());
        assert!(got[0].is_final);
    }

    #[test]
    fn final_result_with_no_hypotheses_is_ignored() {
        let f = fixture();
        f.reset(16000, 1);
        f.send_event(SpeechRecognizerEvent::FinalResult(
            SodaFinalResult::default(),
        ));
        assert!(f.transcripts.take().is_empty());
    }

    #[test]
    fn partial_result_uses_the_first_text() {
        let f = fixture();
        f.reset(16000, 1);
        f.send_event(SpeechRecognizerEvent::PartialResult(SodaPartialResult {
            partial_text: vec!["he".to_string(), "ignored".to_string()],
            ..Default::default()
        }));
        let got = f.transcripts.take();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].transcription, "he");
        assert!(!got[0].is_final);
        assert!(got[0].timing_information.is_none());
    }

    #[test]
    fn empty_partial_result_is_ignored() {
        let f = fixture();
        f.reset(16000, 1);
        f.send_event(SpeechRecognizerEvent::PartialResult(
            SodaPartialResult::default(),
        ));
        assert!(f.transcripts.take().is_empty());
    }

    #[test]
    fn langid_event_passes_language_and_mapped_enums() {
        let f = fixture();
        f.reset(16000, 1);
        f.send_event(SpeechRecognizerEvent::LangidEvent(LangIdEvent {
            language: "fr-FR".to_string(),
            confidence_level: 3,
            asr_switch_result: SodaAsrSwitchResult::SWITCH_FAILED,
        }));
        let got = f.langids.take();
        assert_eq!(
            got,
            vec![(
                "fr-FR".to_string(),
                ConfidenceLevel::kHighlyConfident,
                AsrSwitchResult::kSwitchFailed,
            )]
        );
    }

    #[test]
    fn langid_event_with_unknown_confidence_is_dropped() {
        let f = fixture();
        f.reset(16000, 1);
        f.send_event(SpeechRecognizerEvent::LangidEvent(LangIdEvent {
            language: "en".to_string(),
            confidence_level: 9,
            asr_switch_result: SodaAsrSwitchResult::DEFAULT_NO_SWITCH,
        }));
        assert!(f.langids.take().is_empty());
    }

    #[test]
    fn stop_event_runs_the_stop_callback() {
        let f = fixture();
        f.reset(16000, 1);
        f.send_stop();
        f.send_stop();
        assert_eq!(f.stops.get(), 2);
    }

    #[test]
    fn audio_and_endpointer_events_are_ignored() {
        let f = fixture();
        f.reset(16000, 1);
        f.send_event(SpeechRecognizerEvent::EndpointerEvent(EndpointerEvent {
            endpointer_type: EndpointerType::default(),
            timing_event: None,
        }));
        f.send_event(SpeechRecognizerEvent::AudioEvent(Default::default()));
        assert!(f.transcripts.take().is_empty());
        assert!(f.langids.take().is_empty());
    }
}
