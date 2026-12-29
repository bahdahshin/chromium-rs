// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the session classes of `services/on_device_model/ml/on_device_model_executor.cc`:
//! `SessionImpl`, `Responder`, `AsrStreamResponder`, `ContextHolder` and
//! `BatchScorer`.
//!
//! The C++ objects are owned by a `SessionImpl` and call back into it through
//! raw pointers and weak pointers. Here the state of a session lives in
//! [`SessionFields`], shared through `Rc<RefCell<_>>`. The objects that the
//! posted tasks reach use a [`WeakPtr`], which stops working when its
//! [`WeakFactory`] is invalidated, as `base::WeakPtr` does.
//!
//! Callbacks that the C++ runs from a destructor or after a state change are
//! run only after every `RefCell` borrow is released, so that a callback may
//! call back into the session.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model as odmm;
use chromium_mojom::services::on_device_model::public::mojom::on_device_model::AsrStreamResponder as MojoAsrStreamResponder;
use services_device_s1::chrome_ml_api::{
    ChromeMLASRStreamOutput, ChromeMLASRStreamOutputFn, ChromeMLCancelFn, ChromeMLContextSavedFn,
    ChromeMLGenerateOutput, ChromeMLGenerateOutputFn, ChromeMLGenerateStatus,
};
use services_on_device_model_s1::backend_session::{
    BackendSession, ProbabilitiesCallback, ScoreTokensCallback,
};
use services_on_device_model_s4::constraint_factory::ConstraintFactory;
use services_on_device_model_s4::sequenced_task_runner::SequencedTaskRunner;
use services_on_device_model_s4::session_accessor::SessionAccessor;

use super::{calculate_tokens_per_second, get_model_response_prefix, parse_tool_calls};

#[cfg(test)]
mod tests;

/// The shared objects of the sessions of one executor: the owning sequence and
/// the UMA histograms.
pub struct SessionContext {
    /// `SequencedTaskRunner::GetCurrentDefault()` of the C++ code: the sequence
    /// that the session belongs to.
    pub owner: Rc<dyn SequencedTaskRunner>,
    /// The histograms that the C++ records with `base::UmaHistogram*`.
    pub histograms: Histograms,
}

/// `base::WeakPtr<T>`: a pointer to a value in an `Rc<RefCell<T>>`. It stops
/// working when its factory is invalidated.
pub struct WeakPtr<T> {
    target: Weak<RefCell<T>>,
    valid: Rc<Cell<bool>>,
}

impl<T> Clone for WeakPtr<T> {
    fn clone(&self) -> Self {
        WeakPtr {
            target: self.target.clone(),
            valid: Rc::clone(&self.valid),
        }
    }
}

impl<T> WeakPtr<T> {
    /// Returns the value, if the pointer is still valid and the value lives.
    pub fn upgrade(&self) -> Option<Rc<RefCell<T>>> {
        if self.valid.get() {
            self.target.upgrade()
        } else {
            None
        }
    }
}

/// `base::WeakPtrFactory<T>`. [`WeakFactory::invalidate`] makes the pointers
/// that it gave out stop working; later pointers work again, as in C++.
pub struct WeakFactory<T> {
    target: Weak<RefCell<T>>,
    valid: Rc<Cell<bool>>,
}

impl<T> WeakFactory<T> {
    pub fn new(target: Weak<RefCell<T>>) -> Self {
        WeakFactory {
            target,
            valid: Rc::new(Cell::new(true)),
        }
    }

    pub fn get(&self) -> WeakPtr<T> {
        WeakPtr {
            target: self.target.clone(),
            valid: Rc::clone(&self.valid),
        }
    }

    /// `InvalidateWeakPtrs()`.
    pub fn invalidate(&mut self) {
        self.valid.set(false);
        self.valid = Rc::new(Cell::new(true));
    }
}

/// Posts `task` to `runner`, which runs it with the value of `target` if the
/// pointer still works when the task runs. This is `BindPostTask` with a weak
/// pointer.
pub fn post_to<T: 'static>(
    runner: &dyn SequencedTaskRunner,
    target: WeakPtr<T>,
    task: impl FnOnce(Rc<RefCell<T>>) + 'static,
) {
    runner.post_task(Box::new(move || {
        if let Some(this) = target.upgrade() {
            task(this);
        }
    }));
}

/// A callback that can be taken out once, shared by the copies of a function.
type SharedOnce<T> = Rc<RefCell<Option<Box<dyn FnOnce(T)>>>>;

/// The function that a `ProbabilitiesCallback` is converted to.
type ProbabilitiesFn = Rc<dyn Fn(&[f32])>;

/// What [`Responder::take_for_cancel`] returns: the cancel function, the session
/// and the completion callback.
type CancelParts = (
    Option<ChromeMLCancelFn>,
    Option<Rc<SessionAccessor>>,
    Option<Box<dyn FnOnce()>>,
);

/// `ConvertCallbackToFn`: a function that posts the callback to `runner`, and
/// that runs the callback at most once.
pub fn convert_callback_to_fn<T: 'static>(
    callback: Box<dyn FnOnce(T)>,
    runner: Rc<dyn SequencedTaskRunner>,
) -> Rc<dyn Fn(T)> {
    let slot: SharedOnce<T> = Rc::new(RefCell::new(Some(callback)));
    Rc::new(move |value: T| {
        let callback = slot.borrow_mut().take();
        if let Some(callback) = callback {
            runner.post_task(Box::new(move || callback(value)));
        }
    })
}

/// The time since `start`, in the unit of [`TimeDelta`].
fn elapsed_delta(start: Instant) -> TimeDelta {
    duration_delta(start.elapsed())
}

/// A [`Duration`] as a [`TimeDelta`]. A value that does not fit is clamped.
fn duration_delta(duration: Duration) -> TimeDelta {
    TimeDelta::from_micros(i64::try_from(duration.as_micros()).unwrap_or(i64::MAX))
}

/// The state of a `SessionImpl`. The sessions that share it are the posted
/// tasks of its objects.
pub struct SessionFields {
    ctx: Rc<SessionContext>,
    /// `max_tokens_`.
    max_tokens: u32,
    /// `adaptation_id_`.
    adaptation_id: Option<u32>,
    /// The constraint factory of the executor, which `Generate` and `Hint` use.
    constraint_factory: Rc<RefCell<ConstraintFactory>>,
    /// `model_response_prefix_`.
    model_response_prefix: Option<String>,
    /// `declared_tool_names_`.
    declared_tool_names: HashSet<String>,
    /// `pending_tool_calls_`: call ID to tool name.
    pending_tool_calls: HashMap<String, String>,
    /// `batch_scorers_`. Rust drops fields in declaration order, so these are
    /// declared in the order in which the C++ members are destroyed: batch
    /// scorers, contexts, ASR responder, responder, then the session, which
    /// the cancel of the others needs.
    batch_scorers: Vec<Rc<RefCell<BatchScorer>>>,
    /// `context_holders_`.
    context_holders: Vec<Rc<RefCell<ContextHolder>>>,
    /// `asr_responder_`.
    asr_responder: Option<Rc<RefCell<AsrStreamResponder>>>,
    /// `responder_`.
    responder: Option<Rc<RefCell<Responder>>>,
    /// `session_`, dropped after the objects above.
    session: Rc<SessionAccessor>,
}

/// `ml::SessionImpl`: a session of a loaded model.
pub struct SessionImpl {
    fields: Rc<RefCell<SessionFields>>,
}

impl SessionImpl {
    /// Creates a session over `session`. `adaptation_id` is the adaptation
    /// that the session was created with, if any.
    pub fn new(
        session: SessionAccessor,
        max_tokens: u32,
        adaptation_id: Option<u32>,
        constraint_factory: Rc<RefCell<ConstraintFactory>>,
        ctx: Rc<SessionContext>,
    ) -> Self {
        SessionImpl {
            fields: Rc::new(RefCell::new(SessionFields {
                ctx,
                session: Rc::new(session),
                max_tokens,
                adaptation_id,
                constraint_factory,
                model_response_prefix: None,
                declared_tool_names: HashSet::new(),
                pending_tool_calls: HashMap::new(),
                responder: None,
                asr_responder: None,
                context_holders: Vec::new(),
                batch_scorers: Vec::new(),
            })),
        }
    }

    /// Tells the session that the client of its `Generate` call disconnected.
    /// This is the disconnect handler of the C++ `Responder`: it cancels the
    /// generation. The trait of [`BackendSession`] has no such handler, so the
    /// caller reports the disconnect.
    pub fn responder_disconnected(&mut self) {
        let responder = self.fields.borrow().responder.clone();
        if let Some(responder) = responder {
            Responder::cancel(&responder);
        }
    }

    /// `SessionImpl::ReplaceSession`, called by a `Responder` on completion.
    fn replace_session(fields: &RefCell<SessionFields>, new_session: Rc<SessionAccessor>) {
        let old = std::mem::replace(&mut fields.borrow_mut().session, new_session);
        drop(old);
    }
}

/// `SessionImpl::CloneAccessor`.
fn clone_accessor(fields: &RefCell<SessionFields>) -> SessionAccessor {
    let session = Rc::clone(&fields.borrow().session);
    session.clone_accessor()
}

/// `SessionImpl::RemoveContext`.
fn remove_context(fields: &RefCell<SessionFields>, key: usize) {
    let removed = {
        let mut f = fields.borrow_mut();
        let position = f
            .context_holders
            .iter()
            .position(|holder| Rc::as_ptr(holder) as usize == key);
        position.map(|index| f.context_holders.remove(index))
    };
    drop(removed);
}

/// `SessionImpl::RemoveBatchScorer`.
fn remove_batch_scorer(fields: &RefCell<SessionFields>, key: usize) {
    let removed = {
        let mut f = fields.borrow_mut();
        let position = f
            .batch_scorers
            .iter()
            .position(|scorer| Rc::as_ptr(scorer) as usize == key);
        position.map(|index| f.batch_scorers.remove(index))
    };
    drop(removed);
}

impl BackendSession for SessionImpl {
    fn append(
        &mut self,
        options: odmm::AppendOptions,
        client: Box<dyn odmm::ContextClient>,
        bad_message_callback: Box<dyn FnOnce(&str)>,
        on_complete: Box<dyn FnOnce()>,
    ) {
        append_impl(
            &self.fields,
            options,
            client,
            bad_message_callback,
            on_complete,
        );
    }

    fn generate(
        &mut self,
        input: odmm::GenerateOptions,
        response: Box<dyn odmm::StreamingResponder>,
        on_complete: Box<dyn FnOnce()>,
    ) {
        generate_impl(&self.fields, input, response, on_complete);
    }

    fn size_in_tokens(
        &mut self,
        input: odmm::Input,
        bad_message_callback: Box<dyn FnOnce(&str)>,
        callback: Box<dyn FnOnce(u32)>,
    ) {
        let (session, owner) = {
            let f = self.fields.borrow();
            (Rc::clone(&f.session), Rc::clone(&f.ctx.owner))
        };
        let callback = convert_callback_to_fn(callback, owner);
        // The C++ callback takes an `int`, and the `uint32_t` callback converts
        // it, as the C++ implicit conversion does.
        session.size_in_tokens(
            input,
            bad_message_callback,
            Rc::new(move |count: i32| callback(count as u32)),
        );
    }

    fn score(&mut self, text: &str, callback: Box<dyn FnOnce(f32)>) {
        let (session, owner) = {
            let f = self.fields.borrow();
            (Rc::clone(&f.session), Rc::clone(&f.ctx.owner))
        };
        session.score(text.to_owned(), convert_callback_to_fn(callback, owner));
    }

    fn score_tokens(&mut self, texts: Vec<String>, callback: ScoreTokensCallback) {
        assert!(!texts.is_empty(), "ScoreTokens needs at least one text");
        let owner = Rc::clone(&self.fields.borrow().ctx.owner);
        let weak_fields = Rc::downgrade(&self.fields);
        let on_done: Box<dyn FnOnce(usize)> = Box::new(move |key| {
            if let Some(fields) = weak_fields.upgrade() {
                remove_batch_scorer(&fields, key);
            }
        });
        let scorer = BatchScorer::new(Rc::downgrade(&self.fields), texts, on_done, callback, owner);
        self.fields
            .borrow_mut()
            .batch_scorers
            .push(Rc::clone(&scorer));
        BatchScorer::start(&scorer);
    }

    fn get_probabilities_blocking(&mut self, input: &str, callback: ProbabilitiesCallback) {
        let (session, owner) = {
            let f = self.fields.borrow();
            (Rc::clone(&f.session), Rc::clone(&f.ctx.owner))
        };
        // The callback gets a copy of the probabilities, as the C++ BindOnce
        // does when it binds a `const std::vector<float>&`.
        let slot: Rc<RefCell<Option<ProbabilitiesCallback>>> =
            Rc::new(RefCell::new(Some(callback)));
        let get_prob_fn: ProbabilitiesFn = Rc::new(move |probabilities: &[f32]| {
            let callback = slot.borrow_mut().take();
            if let Some(callback) = callback {
                let copy = probabilities.to_vec();
                owner.post_task(Box::new(move || callback(&copy)));
            }
        });
        session.get_probabilities_blocking(input.to_owned(), get_prob_fn);
    }

    fn clone_session(&mut self) -> Box<dyn BackendSession> {
        let (session, max_tokens, adaptation_id, constraint_factory, ctx, declared, pending) = {
            let f = self.fields.borrow();
            (
                Rc::clone(&f.session),
                f.max_tokens,
                f.adaptation_id,
                Rc::clone(&f.constraint_factory),
                Rc::clone(&f.ctx),
                f.declared_tool_names.clone(),
                f.pending_tool_calls.clone(),
            )
        };
        let clone = SessionImpl::new(
            session.clone_accessor(),
            max_tokens,
            adaptation_id,
            constraint_factory,
            ctx,
        );
        {
            let mut f = clone.fields.borrow_mut();
            f.declared_tool_names = declared;
            f.pending_tool_calls = pending;
        }
        Box::new(clone)
    }

    fn asr_stream(
        &mut self,
        options: odmm::AsrStreamOptions,
        responder: Box<dyn MojoAsrStreamResponder>,
    ) {
        // `asr_responder_.reset()` runs first, as in the C++ code.
        let old = self.fields.borrow_mut().asr_responder.take();
        drop(old);
        let (owner, session) = {
            let f = self.fields.borrow();
            (Rc::clone(&f.ctx.owner), Rc::clone(&f.session))
        };
        let cloned = Rc::new(session.clone_accessor());
        let asr = AsrStreamResponder::new(responder, Rc::clone(&cloned), Rc::clone(&owner));
        self.fields.borrow_mut().asr_responder = Some(Rc::clone(&asr));
        let output_fn = asr.borrow().create_output_fn();
        let weak = asr.borrow().factory.get();
        cloned.create_asr_stream(
            options,
            output_fn,
            Box::new(move |error: Option<odmm::AsrError>| {
                if let Some(asr) = weak.upgrade() {
                    AsrStreamResponder::on_create_done(&asr, error);
                }
            }),
            owner,
        );
    }

    fn asr_add_audio_chunk(&mut self, data: odmm::AudioData) {
        let asr = self.fields.borrow().asr_responder.clone();
        if let Some(asr) = asr {
            AsrStreamResponder::add_audio_chunk(&asr, data);
        }
    }

    fn asr_end_stream(&mut self) {
        let asr = self.fields.borrow().asr_responder.clone();
        if let Some(asr) = asr {
            AsrStreamResponder::end_stream(&asr);
        }
    }

    fn hint(&mut self, options: odmm::HintOptions) {
        let (session, factory) = {
            let f = self.fields.borrow();
            (Rc::clone(&f.session), Rc::clone(&f.constraint_factory))
        };
        session.hint(options, factory);
    }
}

/// `SessionImpl::Append`.
fn append_impl(
    fields: &Rc<RefCell<SessionFields>>,
    mut options: odmm::AppendOptions,
    client: Box<dyn odmm::ContextClient>,
    bad_message_callback: Box<dyn FnOnce(&str)>,
    on_complete: Box<dyn FnOnce()>,
) {
    let prefix = get_model_response_prefix(&options.input.pieces);
    // While tool responses are pending, each appended tool response must match
    // one pending (call_id, name) entry. Nothing is committed until the append
    // completes.
    let mut declared_names: Vec<String> = Vec::new();
    let mut matched_call_ids: HashSet<String> = HashSet::new();
    let mut rejected = false;
    {
        let f = fields.borrow();
        for piece in &options.input.pieces {
            match piece {
                odmm::InputPiece::ToolDeclaration(declaration) => {
                    if !declaration.name.is_empty() {
                        declared_names.push(declaration.name.clone());
                    }
                }
                odmm::InputPiece::ToolResponse(response) if !f.pending_tool_calls.is_empty() => {
                    let matches = match f.pending_tool_calls.get(&response.call_id) {
                        Some(name) => {
                            *name == response.name
                                && matched_call_ids.insert(response.call_id.clone())
                        }
                        None => false,
                    };
                    if !matches {
                        rejected = true;
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    if rejected {
        // Close the client without calling OnComplete(), since the browser
        // forwards caller-supplied metadata.
        drop(client);
        on_complete();
        return;
    }

    let weak_fields = Rc::downgrade(fields);
    let on_context_saved: Box<dyn FnOnce()> = Box::new(move || {
        if let Some(fields) = weak_fields.upgrade() {
            let mut f = fields.borrow_mut();
            f.model_response_prefix = prefix;
            for name in declared_names {
                f.declared_tool_names.insert(name);
            }
            for call_id in matched_call_ids {
                let removed = f.pending_tool_calls.remove(&call_id);
                assert!(removed.is_some(), "a matched tool call is pending");
            }
        }
    });
    let weak_disconnect = Rc::downgrade(fields);
    let on_disconnect: Box<dyn FnOnce(usize)> = Box::new(move |key| {
        if let Some(fields) = weak_disconnect.upgrade() {
            remove_context(&fields, key);
        }
    });
    let (ctx, max_tokens, session) = {
        let f = fields.borrow();
        (Rc::clone(&f.ctx), f.max_tokens, Rc::clone(&f.session))
    };
    let holder = ContextHolder::new(
        Some(client),
        on_disconnect,
        Some(on_context_saved),
        Some(on_complete),
        ctx.histograms.clone(),
        Rc::clone(&ctx.owner),
    );
    if options.max_tokens == 0 || options.max_tokens > max_tokens {
        options.max_tokens = max_tokens;
    }
    let context_saved_fn: ChromeMLContextSavedFn = holder.borrow().create_context_saved_fn();
    let append_failed = holder.borrow().create_append_failed_callback();
    let cancel = session.append(
        options,
        bad_message_callback,
        context_saved_fn,
        append_failed,
    );
    holder.borrow_mut().cancel = Some(cancel);
    fields.borrow_mut().context_holders.push(holder);
}

/// `SessionImpl::Generate`.
fn generate_impl(
    fields: &Rc<RefCell<SessionFields>>,
    options: odmm::GenerateOptions,
    response: Box<dyn odmm::StreamingResponder>,
    on_complete: Box<dyn FnOnce()>,
) {
    // Generation is rejected while tool responses are still expected. The
    // responder is dropped, which tells the client.
    if !fields.borrow().pending_tool_calls.is_empty() {
        // `on_complete` runs before the response pipe is dropped, as the C++
        // parameter is destroyed when the call returns.
        on_complete();
        drop(response);
        return;
    }
    let (ctx, session, constraint_factory, prefix) = {
        let f = fields.borrow();
        (
            Rc::clone(&f.ctx),
            Rc::clone(&f.session),
            Rc::clone(&f.constraint_factory),
            f.model_response_prefix.clone(),
        )
    };
    let cloned = Rc::new(session.clone_accessor());
    let add_output = options.add_output_tokens_to_context;
    let responder = Responder::new(
        Rc::downgrade(fields),
        ctx,
        response,
        on_complete,
        Rc::clone(&cloned),
        add_output,
    );
    // The previous responder is dropped after the borrow ends: its cancel runs
    // its completion callback.
    let old = fields.borrow_mut().responder.replace(Rc::clone(&responder));
    drop(old);
    let output_fn = responder.borrow().create_output_fn();
    let cancel = cloned.generate(options, constraint_factory, prefix, output_fn);
    responder.borrow_mut().cancel = Some(cancel);
}

/// Handles sending and cancelling the responses of a `Generate` call. Created
/// and destroyed on the owning sequence. The output callback returned by
/// [`Responder::create_output_fn`] runs on the model thread and posts its work
/// back to the owning sequence.
pub struct Responder {
    factory: WeakFactory<Responder>,
    owning: Weak<RefCell<SessionFields>>,
    ctx: Rc<SessionContext>,
    timer: Instant,
    last_reported: Duration,
    first_token_time: Option<Instant>,
    num_output_tokens: i32,
    /// Shared, so that a call to the client runs without a borrow of this object.
    responder: Option<Rc<dyn odmm::StreamingResponder>>,
    session: Option<Rc<SessionAccessor>>,
    cancel: Option<ChromeMLCancelFn>,
    on_complete: Option<Box<dyn FnOnce()>>,
    /// Tool calls (call ID to name) that this generation emitted.
    emitted_tool_calls: HashMap<String, String>,
    add_output_tokens_to_context: bool,
}

impl Responder {
    /// `Responder::perfetto_id`: the track of the trace events. The events
    /// themselves are not ported, but the identifier is the one the C++ builds.
    pub fn perfetto_id(&self) -> usize {
        self as *const Responder as usize
    }

    fn new(
        owning: Weak<RefCell<SessionFields>>,
        ctx: Rc<SessionContext>,
        responder: Box<dyn odmm::StreamingResponder>,
        on_complete: Box<dyn FnOnce()>,
        session: Rc<SessionAccessor>,
        add_output_tokens_to_context: bool,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(Responder {
                factory: WeakFactory::new(weak.clone()),
                owning,
                ctx,
                timer: Instant::now(),
                last_reported: Duration::ZERO,
                first_token_time: None,
                num_output_tokens: 0,
                responder: Some(Rc::from(responder)),
                session: Some(session),
                cancel: None,
                on_complete: Some(on_complete),
                emitted_tool_calls: HashMap::new(),
                add_output_tokens_to_context,
            })
        })
    }

    /// `Responder::CreateOutputFn`. The returned function runs on the model
    /// thread, and posts the output to the owning sequence.
    fn create_output_fn(&self) -> ChromeMLGenerateOutputFn {
        let target = self.factory.get();
        let owner = Rc::clone(&self.ctx.owner);
        Rc::new(move |output: Option<&ChromeMLGenerateOutput>| {
            // The C++ output is never null: a null output is ignored here.
            let Some(output) = output else {
                return;
            };
            match output.status {
                ChromeMLGenerateStatus::InProgress => {
                    let text = output.text.clone();
                    let thought = output.thought.clone();
                    let mut tool_calls = Vec::new();
                    if !output.tool_calls.is_empty() {
                        match parse_tool_calls(output) {
                            Some(parsed) => tool_calls = parsed,
                            None => {
                                post_to(owner.as_ref(), target.clone(), |this| {
                                    Responder::on_error(&this, odmm::GenerateError::kUnknown);
                                });
                                return;
                            }
                        }
                    }
                    if text.is_none() && thought.is_none() && tool_calls.is_empty() {
                        // A non-text token, such as the second token of a tool
                        // call, still records the time to the first token.
                        post_to(owner.as_ref(), target.clone(), |this| {
                            Responder::record_first_token(&this);
                        });
                        return;
                    }
                    post_to(owner.as_ref(), target.clone(), move |this| {
                        Responder::on_chunk(&this, text, thought, tool_calls);
                    });
                }
                ChromeMLGenerateStatus::Complete => {
                    debug_assert!(output.text.is_none());
                    let tokens_decoded = output.tokens_decoded;
                    post_to(owner.as_ref(), target.clone(), move |this| {
                        Responder::on_complete(&this, tokens_decoded);
                    });
                }
                ChromeMLGenerateStatus::InvalidConstraint => {
                    debug_assert!(output.text.is_none());
                    post_to(owner.as_ref(), target.clone(), |this| {
                        Responder::on_error(&this, odmm::GenerateError::kInvalidConstraint);
                    });
                }
                ChromeMLGenerateStatus::ContextWindowExceeded => {
                    debug_assert!(output.text.is_none());
                    post_to(owner.as_ref(), target.clone(), |this| {
                        Responder::on_error(&this, odmm::GenerateError::kContextWindowExceeded);
                    });
                }
            }
        })
    }

    /// `Responder::Cancel` without the borrow: returns what must run after the
    /// borrow ends, in the order of the C++ code.
    fn take_for_cancel(&mut self) -> CancelParts {
        // Drop the queued output tasks so that they cannot run after the cancel.
        self.factory.invalidate();
        (
            self.cancel.take(),
            self.session.take(),
            self.on_complete.take(),
        )
    }

    /// `Responder::Cancel`.
    fn cancel(this: &Rc<RefCell<Self>>) {
        let (cancel, session, on_complete) = this.borrow_mut().take_for_cancel();
        // The cancel must run before the session is dropped, or the session
        // waits for the decode task to finish.
        if let Some(cancel) = cancel {
            cancel();
        }
        drop(session);
        if let Some(on_complete) = on_complete {
            on_complete();
        }
    }

    /// `Responder::RecordFirstToken`.
    fn record_first_token(this: &Rc<RefCell<Self>>) {
        let mut r = this.borrow_mut();
        if r.first_token_time.is_none() {
            r.first_token_time = Some(Instant::now());
        }
    }

    /// `Responder::TakeElapsedSinceLastReport`.
    fn take_elapsed_since_last_report(&mut self) -> TimeDelta {
        let elapsed = self.timer.elapsed();
        let delta = elapsed.saturating_sub(self.last_reported);
        self.last_reported = elapsed;
        duration_delta(delta)
    }

    /// `Responder::OnError`.
    fn on_error(this: &Rc<RefCell<Self>>, _error: odmm::GenerateError) {
        let responder = this.borrow_mut().responder.take();
        assert!(responder.is_some(), "OnError needs a live responder");
        // The C++ resets the pipe with the error as its reason. The
        // StreamingResponder trait has no reason, so the pipe is only dropped.
        drop(responder);
        Responder::cancel(this);
    }

    /// `Responder::OnChunk`: validates and forwards an in-progress output chunk
    /// with any combination of text, thought and tool calls.
    fn on_chunk(
        this: &Rc<RefCell<Self>>,
        text: Option<String>,
        thought: Option<String>,
        tool_calls: Vec<odmm::ToolCall>,
    ) {
        assert!(
            this.borrow().responder.is_some(),
            "OnChunk needs a responder"
        );
        assert!(this.borrow().session.is_some(), "OnChunk needs a session");
        // The client may cancel the generation during a call below. The factory
        // is then invalidated, and the rest of the chunk is not sent.
        let target = this.borrow().factory.get();
        let owning = this.borrow().owning.upgrade();
        // Validate the tool calls before any text or thought, so that an
        // invalid chunk does not forward partial output.
        if !tool_calls.is_empty() {
            let mut batch_call_ids: HashSet<&str> = HashSet::new();
            for call in &tool_calls {
                let declared = owning
                    .as_ref()
                    .map(|fields| fields.borrow().declared_tool_names.contains(&call.name))
                    .unwrap_or(false);
                assert!(declared, "a tool call names a declared tool");
                let duplicate = this.borrow().emitted_tool_calls.contains_key(&call.call_id)
                    || !batch_call_ids.insert(call.call_id.as_str());
                if duplicate {
                    eprintln!("Invalid tool call: duplicate call_id '{}'.", call.call_id);
                    Responder::on_error(this, odmm::GenerateError::kUnknown);
                    return;
                }
            }
            for call in &tool_calls {
                let previous = this
                    .borrow_mut()
                    .emitted_tool_calls
                    .insert(call.call_id.clone(), call.name.clone());
                assert!(previous.is_none(), "a tool call ID is emitted once");
            }
        }
        if text.is_some() || thought.is_some() {
            let mut chunk = odmm::ResponseChunk {
                text: String::new(),
                safety_info: None,
                thought: None,
                execution_duration: None,
            };
            if let Some(text) = &text {
                Responder::record_first_token(this);
                let mut r = this.borrow_mut();
                r.num_output_tokens += 1;
                chunk.text = text.clone();
            }
            if let Some(thought) = thought {
                chunk.thought = Some(thought);
            }
            chunk.execution_duration = Some(this.borrow_mut().take_elapsed_since_last_report());
            // The borrow ends before the call: the client may call back into
            // the session, and cancelling borrows this object.
            let responder = this.borrow().responder.clone();
            if let Some(responder) = responder {
                responder.on_response(chunk);
            }
            if target.upgrade().is_none() {
                return;
            }
        }
        if !tool_calls.is_empty() {
            Responder::record_first_token(this);
            let responder = this.borrow().responder.clone();
            if let Some(responder) = responder {
                responder.on_tool_calls(tool_calls);
            }
        }
    }

    /// `Responder::OnComplete`.
    fn on_complete(this: &Rc<RefCell<Self>>, tokens_decoded: i32) {
        assert!(
            this.borrow().responder.is_some(),
            "OnComplete needs a responder"
        );
        let (session, add_output, emitted, owning, num_output_tokens, first_token) = {
            let mut r = this.borrow_mut();
            (
                r.session.take(),
                r.add_output_tokens_to_context,
                std::mem::take(&mut r.emitted_tool_calls),
                r.owning.upgrade(),
                r.num_output_tokens,
                r.first_token_time,
            )
        };
        assert!(session.is_some(), "OnComplete needs a session");
        if add_output {
            // The session holds the original context plus the output tokens, so
            // it replaces the session of the owning SessionImpl.
            if let (Some(fields), Some(session)) = (owning.as_ref(), session) {
                SessionImpl::replace_session(fields, session);
            }
        } else {
            // Free the session now, to release its resources.
            drop(session);
        }
        if !emitted.is_empty() {
            if let Some(fields) = owning.as_ref() {
                let mut f = fields.borrow_mut();
                assert!(f.pending_tool_calls.is_empty(), "no tool calls are pending");
                f.pending_tool_calls = emitted;
            }
        }

        let output_token_count = if tokens_decoded >= 0 {
            tokens_decoded
        } else {
            num_output_tokens + 1
        };
        let histograms = this.borrow().ctx.histograms.clone();
        histograms.record(
            "OnDeviceModel.TokenCount.Output",
            i64::from(output_token_count),
        );
        if let Some(first) = first_token {
            if output_token_count > 1 {
                // Time starts at the first token, so the count is one less.
                histograms.record(
                    "OnDeviceModel.TokensPerSecond.Output",
                    i64::from(calculate_tokens_per_second(
                        output_token_count - 1,
                        elapsed_delta(first),
                    )),
                );
            }
        }

        let summary = odmm::ResponseSummary {
            safety_info: None,
            output_token_count: output_token_count as u32,
            execution_duration: Some(this.borrow_mut().take_elapsed_since_last_report()),
        };
        let responder = this.borrow().responder.clone();
        if let Some(responder) = responder {
            responder.on_complete(summary);
        }
        let on_complete = this.borrow_mut().on_complete.take();
        if let Some(on_complete) = on_complete {
            on_complete();
        }
    }
}

impl Drop for Responder {
    /// `~Responder`: cancels the generation.
    fn drop(&mut self) {
        let (cancel, session, on_complete) = self.take_for_cancel();
        if let Some(cancel) = cancel {
            cancel();
        }
        drop(session);
        if let Some(on_complete) = on_complete {
            on_complete();
        }
    }
}

/// Handles sending and cancelling ASR streams.
pub struct AsrStreamResponder {
    factory: WeakFactory<AsrStreamResponder>,
    /// Shared, so that a call to the client runs without a borrow of this object.
    responder: Option<Rc<dyn MojoAsrStreamResponder>>,
    session: Option<Rc<SessionAccessor>>,
    owner: Rc<dyn SequencedTaskRunner>,
}

impl AsrStreamResponder {
    fn new(
        responder: Box<dyn MojoAsrStreamResponder>,
        session: Rc<SessionAccessor>,
        owner: Rc<dyn SequencedTaskRunner>,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(AsrStreamResponder {
                factory: WeakFactory::new(weak.clone()),
                responder: Some(Rc::<dyn MojoAsrStreamResponder>::from(responder)),
                session: Some(session),
                owner,
            })
        })
    }

    /// `AsrStreamResponder::AddAudioChunk`.
    fn add_audio_chunk(this: &Rc<RefCell<Self>>, data: odmm::AudioData) {
        let session = this.borrow().session.clone();
        if let Some(session) = session {
            session.asr_add_audio_chunk(data);
        }
    }

    /// `AsrStreamResponder::EndStream`.
    fn end_stream(this: &Rc<RefCell<Self>>) {
        let session = {
            let mut r = this.borrow_mut();
            if r.session.is_none() || r.responder.is_none() {
                None
            } else {
                r.session.take()
            }
        };
        match session {
            None => AsrStreamResponder::cancel(this),
            Some(session) => {
                // The borrow ends before the call: the session may run the
                // completion callback at once, and that borrows this object.
                let (target, owner) = {
                    let r = this.borrow();
                    (r.factory.get(), Rc::clone(&r.owner))
                };
                session.end_asr_stream(
                    Box::new(move || {
                        if let Some(this) = target.upgrade() {
                            AsrStreamResponder::on_stream_ended(&this);
                        }
                    }),
                    owner,
                );
            }
        }
    }

    /// `AsrStreamResponder::CreateOutputFn`.
    fn create_output_fn(&self) -> ChromeMLASRStreamOutputFn {
        let target = self.factory.get();
        let owner = Rc::clone(&self.owner);
        Rc::new(move |output: &ChromeMLASRStreamOutput| {
            let result: Vec<odmm::SpeechRecognitionResult> = output
                .iter()
                .map(|t| odmm::SpeechRecognitionResult {
                    transcript: t.transcript.clone(),
                    is_final: t.is_final,
                    audio_start_time: Some(TimeDelta::from_micros(t.from_timestamp_micros)),
                    audio_end_time: Some(TimeDelta::from_micros(t.to_timestamp_micros)),
                })
                .collect();
            post_to(owner.as_ref(), target.clone(), move |this| {
                AsrStreamResponder::on_output(&this, result);
            });
        })
    }

    /// `AsrStreamResponder::Cancel`: drops the session.
    fn cancel(this: &Rc<RefCell<Self>>) {
        let session = this.borrow_mut().session.take();
        drop(session);
    }

    /// `AsrStreamResponder::OnCreateDone`.
    fn on_create_done(this: &Rc<RefCell<Self>>, error: Option<odmm::AsrError>) {
        if error.is_some() {
            AsrStreamResponder::cancel(this);
            // The pipe is reset with the error code in C++. The trait has no
            // reason, so the pipe is only dropped.
            let responder = this.borrow_mut().responder.take();
            drop(responder);
        }
    }

    /// `AsrStreamResponder::OnStreamEnded`.
    fn on_stream_ended(this: &Rc<RefCell<Self>>) {
        let responder = this.borrow_mut().responder.take();
        if let Some(responder) = responder {
            responder.on_complete();
        }
    }

    /// `AsrStreamResponder::OnOutput`.
    fn on_output(this: &Rc<RefCell<Self>>, output: Vec<odmm::SpeechRecognitionResult>) {
        // The borrow ends before the call: the client may call back into the
        // stream.
        let responder = this.borrow().responder.clone();
        if let Some(responder) = responder {
            responder.on_response(output);
        }
    }
}

/// Handles calling the `ContextClient` on completion, and cancelling the
/// context request.
pub struct ContextHolder {
    factory: WeakFactory<ContextHolder>,
    timer: Instant,
    /// Shared, so that a call to the client runs without a borrow of this object.
    client: Option<Rc<dyn odmm::ContextClient>>,
    on_disconnect: Option<Box<dyn FnOnce(usize)>>,
    on_context_saved: Option<Box<dyn FnOnce()>>,
    cancel: Option<ChromeMLCancelFn>,
    on_complete: Option<Box<dyn FnOnce()>>,
    histograms: Histograms,
    owner: Rc<dyn SequencedTaskRunner>,
}

impl ContextHolder {
    /// `ContextHolder::perfetto_id`: the track identifier, as for [`Responder`].
    pub fn perfetto_id(&self) -> usize {
        self as *const ContextHolder as usize
    }

    fn new(
        client: Option<Box<dyn odmm::ContextClient>>,
        on_disconnect: Box<dyn FnOnce(usize)>,
        on_context_saved: Option<Box<dyn FnOnce()>>,
        on_complete: Option<Box<dyn FnOnce()>>,
        histograms: Histograms,
        owner: Rc<dyn SequencedTaskRunner>,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(ContextHolder {
                factory: WeakFactory::new(weak.clone()),
                timer: Instant::now(),
                client: client.map(Rc::<dyn odmm::ContextClient>::from),
                on_disconnect: Some(on_disconnect),
                on_context_saved,
                cancel: None,
                on_complete,
                histograms,
                owner,
            })
        })
    }

    /// `ContextHolder::CreateContextSavedFn`.
    fn create_context_saved_fn(&self) -> ChromeMLContextSavedFn {
        let target = self.factory.get();
        let owner = Rc::clone(&self.owner);
        Rc::new(move |tokens_processed: i32| {
            post_to(owner.as_ref(), target.clone(), move |this| {
                ContextHolder::handle_complete(&this, tokens_processed);
            });
        })
    }

    /// `ContextHolder::CreateAppendFailedCallback`. The callback may run on any
    /// sequence, and posts its work to the owning sequence.
    fn create_append_failed_callback(&self) -> Box<dyn FnOnce()> {
        let target = self.factory.get();
        let owner = Rc::clone(&self.owner);
        Box::new(move || {
            post_to(owner.as_ref(), target, |this| {
                ContextHolder::handle_append_failed(&this);
            });
        })
    }

    /// `ContextHolder::OnComplete`.
    fn handle_complete(this: &Rc<RefCell<Self>>, tokens_processed: i32) {
        let elapsed = {
            let h = this.borrow();
            elapsed_delta(h.timer)
        };
        if tokens_processed > 0 {
            let histograms = this.borrow().histograms.clone();
            histograms.record(
                "OnDeviceModel.TokenCount.Context",
                i64::from(tokens_processed),
            );
            histograms.record(
                "OnDeviceModel.TokensPerSecond.Context",
                i64::from(calculate_tokens_per_second(tokens_processed, elapsed)),
            );
        }
        let on_context_saved = this.borrow_mut().on_context_saved.take();
        if let Some(on_context_saved) = on_context_saved {
            on_context_saved();
        }
        // The C++ passes an int to a uint32 field, which wraps. The borrow ends
        // before the call: the client may call back into the session.
        let client = this.borrow().client.clone();
        if let Some(client) = client {
            client.on_complete(tokens_processed as u32, Some(elapsed));
        }
        let on_complete = this.borrow_mut().on_complete.take();
        if let Some(on_complete) = on_complete {
            on_complete();
        }
        ContextHolder::disconnect(this);
    }

    /// `ContextHolder::OnAppendFailed`: closes the pipe without calling
    /// `OnComplete`, so that the client does not treat the input as appended.
    fn handle_append_failed(this: &Rc<RefCell<Self>>) {
        let client = this.borrow_mut().client.take();
        drop(client);
        let on_complete = this.borrow_mut().on_complete.take();
        if let Some(on_complete) = on_complete {
            on_complete();
        }
        ContextHolder::disconnect(this);
    }

    /// `ContextHolder::OnDisconnect`: runs the disconnect callback once. The
    /// session may delete this object while the callback runs.
    fn disconnect(this: &Rc<RefCell<Self>>) {
        let on_disconnect = this.borrow_mut().on_disconnect.take();
        if let Some(on_disconnect) = on_disconnect {
            on_disconnect(Rc::as_ptr(this) as usize);
        }
    }
}

impl Drop for ContextHolder {
    /// `~ContextHolder`: cancels the request, then runs the completion callback.
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
        if let Some(on_complete) = self.on_complete.take() {
            on_complete();
        }
    }
}

/// Runs a callback when it is dropped, unless it is disarmed. The C++ code
/// uses a `ScopedClosureRunner` for this.
struct ScopeGuard {
    on_drop: Option<Box<dyn FnOnce()>>,
}

impl ScopeGuard {
    fn disarm(&mut self) {
        self.on_drop = None;
    }
}

impl Drop for ScopeGuard {
    fn drop(&mut self) {
        if let Some(on_drop) = self.on_drop.take() {
            on_drop();
        }
    }
}

/// Scores a batch of candidate texts one after another, on temporary clones of
/// a session's accessor, without changing the context of the session.
pub struct BatchScorer {
    factory: WeakFactory<BatchScorer>,
    session: Weak<RefCell<SessionFields>>,
    active_clone: Option<Rc<SessionAccessor>>,
    texts: Vec<String>,
    scores: Vec<f32>,
    on_done: Option<Box<dyn FnOnce(usize)>>,
    callback: Option<ScoreTokensCallback>,
    owner: Rc<dyn SequencedTaskRunner>,
}

impl BatchScorer {
    fn new(
        session: Weak<RefCell<SessionFields>>,
        texts: Vec<String>,
        on_done: Box<dyn FnOnce(usize)>,
        callback: ScoreTokensCallback,
        owner: Rc<dyn SequencedTaskRunner>,
    ) -> Rc<RefCell<Self>> {
        let capacity = texts.len();
        Rc::new_cyclic(|weak| {
            RefCell::new(BatchScorer {
                factory: WeakFactory::new(weak.clone()),
                session,
                active_clone: None,
                texts,
                scores: Vec::with_capacity(capacity),
                on_done: Some(on_done),
                callback: Some(callback),
                owner,
            })
        })
    }

    fn start(this: &Rc<RefCell<Self>>) {
        BatchScorer::score_next_token(this);
    }

    /// Runs `on_done`, which removes the scorer from its session. The scorer
    /// may be deleted by it, so the caller keeps its own reference.
    fn finish_done(this: &Rc<RefCell<Self>>) {
        let on_done = this.borrow_mut().on_done.take();
        if let Some(on_done) = on_done {
            on_done(Rc::as_ptr(this) as usize);
        }
    }

    fn score_next_token(this: &Rc<RefCell<Self>>) {
        let (index, count) = {
            let s = this.borrow();
            (s.scores.len(), s.texts.len())
        };
        if index == count {
            let (callback, scores) = {
                let mut s = this.borrow_mut();
                (s.callback.take(), std::mem::take(&mut s.scores))
            };
            BatchScorer::finish_done(this);
            if let Some(callback) = callback {
                callback(Some(&scores));
            }
            return;
        }
        let session = this.borrow().session.upgrade();
        let Some(session) = session else {
            // The session is gone, so no candidate can be scored.
            BatchScorer::finish_none(this);
            return;
        };
        let clone = Rc::new(clone_accessor(&session));
        this.borrow_mut().active_clone = Some(Rc::clone(&clone));

        let (text, owner, target) = {
            let s = this.borrow();
            (s.texts[index].clone(), Rc::clone(&s.owner), s.factory.get())
        };
        // If the score callback is dropped without running, the batch resolves
        // with `None` instead of stalling the model queue.
        let guard_owner = Rc::clone(&owner);
        let guard_target = target.clone();
        let mut guard = ScopeGuard {
            on_drop: Some(Box::new(move || {
                guard_owner.post_task(Box::new(move || {
                    if let Some(this) = guard_target.upgrade() {
                        BatchScorer::on_score_callback_dropped(&this);
                    }
                }));
            })),
        };
        let on_scored_target = target;
        let inner: Box<dyn FnOnce(f32)> = Box::new(move |score: f32| {
            guard.disarm();
            if let Some(this) = on_scored_target.upgrade() {
                BatchScorer::on_token_scored(&this, score);
            }
        });
        let score_fn = convert_callback_to_fn(inner, owner);
        clone.score(text, score_fn);
    }

    /// Resolves the batch with `None` after the session was lost.
    fn finish_none(this: &Rc<RefCell<Self>>) {
        let callback = this.borrow_mut().callback.take();
        BatchScorer::finish_done(this);
        if let Some(callback) = callback {
            callback(None);
        }
    }

    fn on_score_callback_dropped(this: &Rc<RefCell<Self>>) {
        let clone = this.borrow_mut().active_clone.take();
        drop(clone);
        BatchScorer::finish_none(this);
    }

    fn on_token_scored(this: &Rc<RefCell<Self>>, score: f32) {
        // Destroy the active clone before cloning the next candidate, so that
        // at most one temporary clone is alive.
        let clone = this.borrow_mut().active_clone.take();
        drop(clone);
        this.borrow_mut().scores.push(score);
        BatchScorer::score_next_token(this);
    }
}
