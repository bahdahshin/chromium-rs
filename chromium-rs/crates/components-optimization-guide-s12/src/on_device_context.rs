// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/model_execution/on_device_context.h`
//! and `.cc`.
//!
//! An [`OnDeviceContext`] builds a model session with the input context of a
//! request. It processes the context incrementally, and keeps the input that it
//! has sent, so that a later request that extends the input only sends the new
//! pieces.
//!
//! The mojo calls are made through the bindings of `chromium_mojom`: the session
//! is a `Remote<dyn Session>`, and the appends report back to a `ContextClient`
//! receiver per call. The receivers are targets that hold a `Weak` reference to
//! the context, so no reference cycle is made.
//!
//! ## Differences from the C++
//!
//! - [`OnDeviceOptions`] has three fields that C++ does not: the task queue
//!   that the mojo pipes run on, the histograms that C++ records with the
//!   static `UmaHistogram*` functions, and the function that makes the mojom
//!   form of a bitmap (the `SkBitmap` typemap in C++).
//! - `OnDeviceOptions::Client::Clone()` is [`OnDeviceOptionsClient::clone_client`].
//!   `OnDeviceContext::Clone()` is [`OnDeviceContext::clone_context`].
//! - With no `adapter`, the request is rejected with
//!   `OnDeviceError::InvalidRequest`.
//! - Two bitmaps match when their image info, row bytes and pixels are equal.
//!   The mojom bitmap has no shared pixel reference, so the C++ check that the
//!   two bitmaps share their pixels cannot be made. Two bitmaps with equal pixels
//!   are therefore treated as the same input piece.
//! - The uint32 token counts wrap, as in C++, instead of panicking.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{self, PendingReceiver, ReceiverSet, Remote};
use chromium_mojom::components::optimization_guide::core::optimization_guide_common::LogSource;
use chromium_mojom::components::optimization_guide::public::mojom::model_broker::OnDeviceFeature;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::{
    AppendOptions, AudioData, Capabilities as MojomCapabilities, ContextClient, Input, InputPiece,
    Priority, Session, SessionParams,
};
use chromium_mojom::skia::public::mojom::bitmap::BitmapWithArbitraryBpp;
use chromium_proto::components::optimization_guide::proto::model_quality_metadata::{
    OnDeviceModelServiceRequest, OnDeviceModelVersions,
};
use components_optimization_guide_s1::on_device_model_names::OnDeviceBaseModel;
use components_optimization_guide_s1::optimization_guide_logger::OptimizationGuideLogger;
use components_optimization_guide_s2::multimodal_message::{
    MultimodalMessageReadView, MultimodalProto,
};
use components_optimization_guide_s2::on_device_features::get_variant_name;
use components_optimization_guide_s3::on_device_capability::{
    OnDeviceError, SamplingParams, SessionConfigParams, TokenLimits,
};
use components_optimization_guide_s9::on_device_model_feature_adapter::{
    CreateSubstitutions, MultimodalRequest, OnDeviceModelFeatureAdapter,
    SubstitutionResult as AdapterResult,
};
use services_on_device_model_s1::chrome_ml_audio_buffer::AudioBuffer;
use services_webnn_s1::on_device_model_capabilities::{Capabilities, CapabilityFlags};
use third_party_api::skia::Bitmap;

use crate::substitution::{create_substitutions, on_device_input_to_string, SubstitutionResult};

/// `OnDeviceSession::SetInputCallback`: called once with the number of tokens
/// that were processed, or with the error.
pub type SetInputCallback = Box<dyn FnOnce(Result<usize, OnDeviceError>)>;

/// `OnDeviceOptions::Client`: the model that a context gets its sessions from.
pub trait OnDeviceOptionsClient {
    /// `Clone()`: another client for the same model.
    fn clone_client(&self) -> Box<dyn OnDeviceOptionsClient>;

    /// `ShouldUse()`: whether this client is still usable.
    fn should_use(&self) -> bool;

    /// `StartSession()`: starts a new empty session on `pending`.
    fn start_session(&self, pending: PendingReceiver<dyn Session>, params: SessionParams);

    /// `OnResponseCompleted()`: a successful execution of the model.
    fn on_response_completed(&self);
}

/// Makes the mojom form of a bitmap of a request.
pub type BitmapToMojom = Rc<dyn Fn(&Bitmap) -> BitmapWithArbitraryBpp>;

/// `OnDeviceOptions`: what a context needs to create its sessions.
pub struct OnDeviceOptions {
    pub model_client: Box<dyn OnDeviceOptionsClient>,
    pub model_versions: OnDeviceModelVersions,
    pub base_model: OnDeviceBaseModel,
    /// `nullptr` in C++ when there is no adapter.
    pub adapter: Option<Rc<OnDeviceModelFeatureAdapter>>,
    pub token_limits: TokenLimits,
    pub session_params: SessionConfigParams,
    pub logger: Option<Weak<OptimizationGuideLogger>>,
    /// The queue that the mojo pipes of the contexts run on.
    pub task_queue: TaskQueue,
    /// Where the token counts are recorded.
    pub histograms: Histograms,
    /// Makes the mojom form of the bitmaps of a request.
    pub bitmap_to_mojom: BitmapToMojom,
}

impl Clone for OnDeviceOptions {
    /// The copy constructor of C++, which clones the model client.
    fn clone(&self) -> Self {
        Self {
            model_client: self.model_client.clone_client(),
            model_versions: self.model_versions.clone(),
            base_model: self.base_model,
            adapter: self.adapter.clone(),
            token_limits: self.token_limits,
            session_params: self.session_params.clone(),
            logger: self.logger.clone(),
            task_queue: self.task_queue.clone(),
            histograms: self.histograms.clone(),
            bitmap_to_mojom: self.bitmap_to_mojom.clone(),
        }
    }
}

impl OnDeviceOptions {
    /// Options with the default values of the C++ members, for the given
    /// client, queue, histograms and bitmap conversion.
    pub fn new(
        model_client: Box<dyn OnDeviceOptionsClient>,
        task_queue: TaskQueue,
        histograms: Histograms,
        bitmap_to_mojom: BitmapToMojom,
    ) -> Self {
        Self {
            model_client,
            model_versions: OnDeviceModelVersions::default(),
            base_model: OnDeviceBaseModel::Unknown,
            adapter: None,
            token_limits: TokenLimits::default(),
            session_params: SessionConfigParams::default(),
            logger: None,
            task_queue,
            histograms,
            bitmap_to_mojom,
        }
    }

    /// `ShouldUse()`: whether the on-device model may be used.
    pub fn should_use(&self) -> bool {
        self.model_client.should_use()
    }
}

/// The state of an [`OnDeviceContext`]. The pipes refer to it with a `Weak`.
struct ContextState {
    opts: OnDeviceOptions,
    feature: OnDeviceFeature,
    /// The sampling params of `opts`, which the constructor checks.
    sampling_params: SamplingParams,
    session: RefCell<Option<Remote<dyn Session>>>,
    input: RefCell<Input>,
    tokens_processed: Cell<u32>,
    priority: Cell<Priority>,
    callback: RefCell<Option<SetInputCallback>>,
    clients: ReceiverSet<dyn ContextClient>,
}

/// The target of one `Append()`: the `ContextClient` that the session reports
/// to. It knows its own id in the receiver set, as `current_receiver()` does in
/// C++.
struct AppendClient {
    owner: Weak<ContextState>,
    id: Cell<u64>,
}

impl ContextClient for AppendClient {
    fn on_complete(&self, tokens_processed: u32, execution_duration: Option<TimeDelta>) {
        if let Some(state) = self.owner.upgrade() {
            OnDeviceContext { inner: state }.on_complete(
                self.id.get(),
                tokens_processed,
                execution_duration,
            );
        }
    }
}

/// `OnDeviceContext`: a model session that is populated with the input context.
/// Context is processed incrementally. After the min context size has been
/// processed, any pending context processing will be cancelled if an
/// `clone_context()` call is made.
pub struct OnDeviceContext {
    inner: Rc<ContextState>,
}

/// The `MultimodalRequest` of a request: only its type name is used by the
/// adapter.
struct RequestType<'a>(&'a str);

impl MultimodalRequest for RequestType<'_> {
    fn get_type_name(&self) -> &str {
        self.0
    }
}

/// The result of the substitutions of a request. `None` when the substitutions
/// are not valid over the request.
struct Rendered(Option<SubstitutionResult>);

impl AdapterResult for Rendered {
    fn to_text(&self) -> String {
        self.0
            .as_ref()
            .map(SubstitutionResult::to_string_for_display)
            .unwrap_or_default()
    }
}

/// `CreateSubstitutions` over one request. The adapter passes the request
/// type only, so the view of the request is held here.
struct ViewSubstitutions<'a, M> {
    view: MultimodalMessageReadView<'a, M, AudioBuffer>,
    bitmap_to_mojom: &'a dyn Fn(&Bitmap) -> BitmapWithArbitraryBpp,
}

impl<M: MultimodalProto> CreateSubstitutions for ViewSubstitutions<'_, M> {
    type Result = Rendered;

    fn create_substitutions(
        &self,
        _request: &dyn MultimodalRequest,
        substitutions: &[chromium_proto::components::optimization_guide::proto::substitution::SubstitutedString],
    ) -> Rendered {
        Rendered(create_substitutions(
            self.view,
            substitutions,
            self.bitmap_to_mojom,
        ))
    }
}

/// `OnDeviceOptions::adapter->ConstructInputString(request, want_input_context)`:
/// the substitution result of `request`, or `None` when the adapter cannot
/// make it. The result has the input and `should_ignore_input_context`.
pub fn construct_substitution_result<M: MultimodalProto>(
    opts: &OnDeviceOptions,
    request: MultimodalMessageReadView<'_, M, AudioBuffer>,
    want_input_context: bool,
) -> Option<SubstitutionResult> {
    let adapter = opts.adapter.as_ref()?;
    let type_name = request.get_type_name();
    let substitutions = ViewSubstitutions {
        view: request,
        bitmap_to_mojom: &*opts.bitmap_to_mojom,
    };
    let rendered = adapter.construct_input_string(
        &RequestType(type_name),
        want_input_context,
        &substitutions,
    )?;
    rendered.0
}

/// The mojom `Capabilities` of a session. The mojom struct has no flag for
/// tool use, so that flag is not passed.
fn to_mojom_capabilities(capabilities: &Capabilities) -> MojomCapabilities {
    MojomCapabilities {
        image_input: capabilities.contains(&CapabilityFlags::ImageInput),
        audio_input: capabilities.contains(&CapabilityFlags::AudioInput),
        thinking: capabilities.contains(&CapabilityFlags::Thinking),
    }
}

/// `Match(const SkBitmap&, const SkBitmap&)`.
fn match_bitmap(l: &BitmapWithArbitraryBpp, r: &BitmapWithArbitraryBpp) -> bool {
    // The C++ CHECKs that both bitmaps are not null; a mojom bitmap has no null
    // state, so there is nothing to check here.
    l.image_info == r.image_info
        && l.UNUSED_row_bytes == r.UNUSED_row_bytes
        && l.pixel_data == r.pixel_data
}

/// `Match(const AudioData&, const AudioData&)`.
fn match_audio(l: &AudioData, r: &AudioData) -> bool {
    l.channel_count == r.channel_count
        && l.frame_count == r.frame_count
        && l.sample_rate == r.sample_rate
        && l.data == r.data
}

/// Whether two pieces seem to be the same input.
fn match_piece(l: &InputPiece, r: &InputPiece) -> bool {
    if std::mem::discriminant(l) != std::mem::discriminant(r) {
        return false;
    }
    match (l, r) {
        (InputPiece::Token(l), InputPiece::Token(r)) => l == r,
        (InputPiece::Text(l), InputPiece::Text(r)) => l == r,
        (InputPiece::Bitmap(l), InputPiece::Bitmap(r)) => match_bitmap(l, r),
        (InputPiece::Audio(l), InputPiece::Audio(r)) => match_audio(l, r),
        _ => false,
    }
}

/// Whether `next` is just an extension of `curr`.
fn is_prefix(curr: &Input, next: &Input) -> bool {
    if curr.pieces.len() > next.pieces.len() {
        return false;
    }
    curr.pieces
        .iter()
        .zip(next.pieces.iter())
        .all(|(curr_piece, next_piece)| match_piece(curr_piece, next_piece))
}

/// The input with only the pieces of `original` after `begin_pos`.
fn get_suffix(original: &Input, begin_pos: usize) -> Input {
    Input {
        pieces: original
            .pieces
            .get(begin_pos..)
            .unwrap_or_default()
            .to_vec(),
    }
}

impl OnDeviceContext {
    /// Constructs a context for `feature`.
    ///
    /// # Panics
    ///
    /// Panics if `opts` has no sampling params, as the C++ `CHECK` does.
    pub fn new(opts: OnDeviceOptions, feature: OnDeviceFeature) -> Self {
        let sampling_params = opts
            .session_params
            .sampling_params
            .expect("the session params have sampling params");
        let clients = ReceiverSet::default();
        let state = Rc::new(ContextState {
            opts,
            feature,
            sampling_params,
            session: RefCell::new(None),
            input: RefCell::new(Input::default()),
            tokens_processed: Cell::new(0),
            priority: Cell::new(Priority::kForeground),
            callback: RefCell::new(None),
            clients,
        });
        let weak = Rc::downgrade(&state);
        state.clients.set_disconnect_handler(move |_| {
            if let Some(state) = weak.upgrade() {
                OnDeviceContext { inner: state }.on_disconnect();
            }
        });
        Self { inner: state }
    }

    /// The options of this context.
    pub fn opts(&self) -> &OnDeviceOptions {
        &self.inner.opts
    }

    /// Whether using this context is still allowed. Check this before calling
    /// any other method.
    pub fn can_use(&self) -> bool {
        self.inner.opts.should_use()
    }

    /// `SetInput()`: constructs the input context from `request` and begins
    /// processing it. Returns false if the input cannot be made, and then the
    /// callback has already been called with `InvalidRequest`.
    pub fn set_input<M: MultimodalProto>(
        &self,
        request: MultimodalMessageReadView<'_, M, AudioBuffer>,
        callback: SetInputCallback,
    ) -> bool {
        // Replace the callback. The old one is dropped after the borrow ends,
        // since dropping a callback can run code.
        let old_callback = self.inner.callback.replace(Some(callback));
        drop(old_callback);

        let input = self.construct_input(request);
        let Some(input) = input else {
            self.run_callback(Err(OnDeviceError::InvalidRequest));
            return false;
        };

        let prefix_size = self.inner.input.borrow().pieces.len();
        let is_extension =
            self.inner.session.borrow().is_some() && is_prefix(&self.inner.input.borrow(), &input);
        if is_extension {
            // Update the existing session with just the new pieces. Some of
            // this input was already sent to the session.
            *self.inner.input.borrow_mut() = input;
            let new_len = self.inner.input.borrow().pieces.len();
            if prefix_size < new_len {
                let suffix = get_suffix(&self.inner.input.borrow(), prefix_size);
                self.append(suffix);
            } else if self.inner.clients.is_empty() && self.inner.callback.borrow().is_some() {
                let tokens = self.inner.tokens_processed.get();
                self.run_callback(Ok(tokens as usize));
            }
            return true;
        }

        // Keep the old session alive until the new session is ready. This
        // prevents the model from freeing resources that may be needed in the
        // new session.
        let old_session = self.inner.session.borrow_mut().take();
        self.inner.clients.clear();
        *self.inner.input.borrow_mut() = input;
        self.get_or_create_session();
        drop(old_session);
        true
    }

    /// `GetOrCreateSession()`: makes sure there is a session, and starts the
    /// processing of the input context on it.
    pub fn get_or_create_session(&self) {
        debug_assert!(self.inner.opts.should_use());
        if self.inner.session.borrow().is_some() {
            return;
        }
        let params = SessionParams {
            max_tokens: 0,
            capabilities: to_mojom_capabilities(&self.inner.opts.session_params.capabilities),
            top_k: self.inner.sampling_params.top_k,
            temperature: self.inner.sampling_params.temperature,
        };
        let (pending_remote, pending_receiver) =
            bindings::pipe::<dyn Session>(&self.inner.opts.task_queue);
        self.inner
            .opts
            .model_client
            .start_session(pending_receiver, params);
        let session = pending_remote.bind();
        let weak = Rc::downgrade(&self.inner);
        session.set_disconnect_handler(move || {
            if let Some(state) = weak.upgrade() {
                OnDeviceContext { inner: state }.on_disconnect();
            }
        });
        let priority = self.inner.priority.get();
        session.call(move |s: &(dyn Session + 'static)| s.set_priority(priority));
        *self.inner.session.borrow_mut() = Some(session);
        self.inner.tokens_processed.set(0);

        let input = self.inner.input.borrow().clone();
        if !input.pieces.is_empty() {
            self.append(input);
        } else if self.inner.callback.borrow().is_some() {
            self.run_callback(Ok(0));
        }
    }

    /// `CloneSession()`: clones the session to `clone`, which starts a request.
    /// The context of the request is logged in `logged_request` when it is
    /// given, and `ignore_context` is false.
    pub fn clone_session(
        &self,
        clone: PendingReceiver<dyn Session>,
        logged_request: Option<&mut OnDeviceModelServiceRequest>,
        ignore_context: bool,
    ) {
        self.get_or_create_session();
        if let Some(logged_request) = logged_request {
            if !ignore_context {
                let input = self.inner.input.borrow();
                logged_request.input_context_string = on_device_input_to_string(&input);
                // Known gap (crbug.com/406585895): This does not account for tokens in
                // outstanding Append() calls.
                logged_request.input_context_num_tokens_processed =
                    self.inner.tokens_processed.get();
            }
        }
        self.post_to_session(move |s: &(dyn Session + 'static)| Session::clone(s, clone));
    }

    /// `Clone()`: a new context that builds off the current context. All
    /// settings of the cloned object match this one.
    pub fn clone_context(&self) -> Box<OnDeviceContext> {
        let context = OnDeviceContext::new(self.inner.opts.clone(), self.inner.feature);
        *context.inner.input.borrow_mut() = self.inner.input.borrow().clone();
        // Known gap (crbug.com/406585895): This does not account for tokens in
        // outstanding Append() calls.
        context
            .inner
            .tokens_processed
            .set(self.inner.tokens_processed.get());
        let (pending_remote, pending_receiver) =
            bindings::pipe::<dyn Session>(&self.inner.opts.task_queue);
        self.clone_session(pending_receiver, None, false);
        let session = pending_remote.bind();
        let weak = Rc::downgrade(&context.inner);
        session.set_disconnect_handler(move || {
            if let Some(state) = weak.upgrade() {
                OnDeviceContext { inner: state }.on_disconnect();
            }
        });
        *context.inner.session.borrow_mut() = Some(session);
        context.set_priority(self.inner.priority.get());
        Box::new(context)
    }

    /// `SetPriority()`: sets the priority of the session.
    pub fn set_priority(&self, priority: Priority) {
        self.inner.priority.set(priority);
        self.post_to_session(move |s: &(dyn Session + 'static)| s.set_priority(priority));
    }

    /// Calls `call` on the session, if there is one.
    pub fn post_to_session(&self, call: impl FnOnce(&(dyn Session + 'static)) + 'static) {
        if let Some(session) = self.inner.session.borrow().as_ref() {
            session.call(call);
        }
    }

    /// Whether the session exists.
    pub fn has_session(&self) -> bool {
        self.inner.session.borrow().is_some()
    }

    /// The input context of this context.
    pub fn input(&self) -> Input {
        self.inner.input.borrow().clone()
    }

    /// The tokens that were processed so far.
    pub fn tokens_processed(&self) -> u32 {
        self.inner.tokens_processed.get()
    }

    /// The feature of this context.
    pub fn feature(&self) -> OnDeviceFeature {
        self.inner.feature
    }

    /// `ConstructInputString()` of the adapter: the input of `request`, or
    /// `None` when the adapter cannot make it.
    fn construct_input(
        &self,
        request: MultimodalMessageReadView<'_, impl MultimodalProto, AudioBuffer>,
    ) -> Option<Input> {
        let adapter = self.inner.opts.adapter.as_ref()?;
        let type_name = request.get_type_name();
        let substitutions = ViewSubstitutions {
            view: request,
            bitmap_to_mojom: &*self.inner.opts.bitmap_to_mojom,
        };
        let rendered =
            adapter.construct_input_string(&RequestType(type_name), true, &substitutions)?;
        rendered.0.map(|result| result.input)
    }

    /// Appends `input` to the session. The `ContextClient` of the call reports
    /// back to this context.
    fn append(&self, input: Input) {
        let max_tokens = self
            .inner
            .opts
            .token_limits
            .max_context_tokens
            .wrapping_sub(self.inner.tokens_processed.get());
        let options = AppendOptions {
            input,
            max_tokens,
            ..Default::default()
        };
        let (pending_remote, pending_receiver) =
            bindings::pipe::<dyn ContextClient>(&self.inner.opts.task_queue);
        let target = Rc::new(AppendClient {
            owner: Rc::downgrade(&self.inner),
            id: Cell::new(0),
        });
        let id = self.inner.clients.add(target.clone(), pending_receiver);
        target.id.set(id);
        self.post_to_session(move |s: &(dyn Session + 'static)| {
            s.append(options, Some(pending_remote));
        });
    }

    /// `OnDisconnect()`: the session or a receiver went away.
    fn on_disconnect(&self) {
        let session = self.inner.session.borrow_mut().take();
        drop(session);
        self.inner.clients.clear();
        self.inner.tokens_processed.set(0);
        self.run_callback(Err(OnDeviceError::GenericFailure));
    }

    /// `OnComplete()` of the `ContextClient` with `id`.
    fn on_complete(&self, id: u64, tokens_processed: u32, _execution_duration: Option<TimeDelta>) {
        self.inner.tokens_processed.set(
            self.inner
                .tokens_processed
                .get()
                .wrapping_add(tokens_processed),
        );
        self.inner.clients.remove(id);
        let name = format!(
            "OptimizationGuide.ModelExecution.OnDeviceContextTokensProcessed.{}",
            get_variant_name(self.inner.feature)
        );
        self.inner
            .opts
            .histograms
            .record(&name, i64::from(tokens_processed));
        if !self.inner.clients.is_empty() {
            return;
        }
        // Log once all pending Append() calls have completed, so that the
        // prefill is visible separately from later executions.
        let logger = self.inner.opts.logger.as_ref().and_then(Weak::upgrade);
        if let Some(logger) = logger {
            if logger.should_enable_debug_logs() {
                let input = on_device_input_to_string(&self.inner.input.borrow());
                components_optimization_guide_s1::optimization_guide_logger!(
                    LogSource::MODEL_EXECUTION,
                    Some(&logger),
                )
                .push("Processed input context of ")
                .push(self.inner.tokens_processed.get().to_string().as_str())
                .push(" tokens for ")
                .push(get_variant_name(self.inner.feature))
                .push(":\n")
                .push(input.as_str());
            }
        }
        // Known gap (crbug.com/406585895): tokens_processed_ will not include tokens
        // that were processed when this OnDeviceContext was created by calling
        // Clone(). Ideally, OnComplete would receive the size of the remaining
        // buffer instead.
        let tokens = self.inner.tokens_processed.get();
        self.run_callback(Ok(tokens as usize));
    }

    /// Runs the pending callback with `result`, if there is one. The borrow of
    /// the callback ends before it runs, since it may call back into this
    /// context.
    fn run_callback(&self, result: Result<usize, OnDeviceError>) {
        let callback = self.inner.callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(result);
        }
    }
}
