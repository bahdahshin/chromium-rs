// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/update_session_request.{h,cc}`.
//!
//! [`UpdateSessionRequest`] is a `UrlFetchRequestBase` subclass in C++. Here it
//! owns the base, and the base's hooks are a private [`UpdateSessionHooks`].
//! The hooks hold the request only by a `Weak`, so a reply that arrives after
//! the request was dropped does nothing, as the C++ `WeakPtr` does.

use std::cell::RefCell;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::boca_constants::{
    ACCESS_CODE_GROUP_NAME, CAPTIONS_CONFIG, CONTENT_TYPE_APPLICATION_JSON, DURATION, GAIA_ID,
    MAIN_STUDENT_GROUP_NAME, ON_TASK_CONFIG, SECONDS, SESSION_ID, SESSION_STATE,
    STUDENT_GROUPS_CONFIG, TEACHER, UPDATE_SESSION_URL_TEMPLATE,
};
use chromeos_ash_s20::session_parser::{
    get_session_proto_from_json, parse_caption_config_json_from_proto,
    parse_on_task_config_json_from_proto,
};
use chromeos_ash_s30::url_template::replace_string_placeholders;
use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_proto::chromeos::ash::components::boca::proto::roster::UserIdentity;
use chromium_proto::chromeos::ash::components::boca::proto::session::{
    CaptionsConfig, OnTaskConfig, Session, Session_SessionState,
};
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::{
    HttpRequestMethod, RequestSender, UrlFetchRequestBase, UrlFetchRequestHooks,
};
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

/// `UpdateSessionCallback`: gets the updated session, or the error code.
pub type UpdateSessionCallback = Box<dyn FnOnce(Result<Box<Session>, ApiErrorCode>)>;

/// The fields of the request that the hooks and the request both use.
struct UpdateSessionState {
    teacher: UserIdentity,
    session_id: String,
    /// `duration_`: only the fields that are set are sent.
    duration: Option<TimeDelta>,
    session_state: Option<Session_SessionState>,
    on_task_config: Option<OnTaskConfig>,
    captions_config: Option<CaptionsConfig>,
    /// `url_base_`. It can be replaced for tests.
    url_base: String,
    /// `callback_`. It is taken when it runs, so it runs once.
    callback: Option<UpdateSessionCallback>,
}

/// The hooks of the base request.
struct UpdateSessionHooks {
    /// The `WeakPtr` factory of the C++ class, for the replies.
    this: Weak<UpdateSessionHooks>,
    /// The task queue of the sender, where the replies run.
    origin_task_runner: TaskQueue,
    /// The feature state that the JSON parser reads, passed in place of the
    /// global one of C++.
    features: FeatureList,
    state: RefCell<UpdateSessionState>,
    /// The request, set once the base has been made.
    request: RefCell<Weak<UrlFetchRequestBase>>,
}

impl UpdateSessionHooks {
    /// Runs the callback with `result`, taking it out first so that the
    /// callback runs with no borrow held.
    ///
    /// # Panics
    ///
    /// Panics if the callback has already run (`CHECK`).
    fn run_callback(&self, result: Result<Box<Session>, ApiErrorCode>) {
        let callback = self.state.borrow_mut().callback.take();
        match callback {
            Some(callback) => callback(result),
            None => panic!("callback_ is null"),
        }
    }

    /// `OnDataParsed`: reports the parsed session, then completes the request.
    fn on_data_parsed(&self, session: Option<Box<Session>>) {
        match session {
            None => self.run_callback(Err(ApiErrorCode::PARSE_ERROR)),
            Some(session) => self.run_callback(Ok(session)),
        }
        self.complete();
    }

    /// `OnProcessURLFetchResultsComplete` of the base request, when it still
    /// lives.
    fn complete(&self) {
        let request = self.request.borrow().upgrade();
        if let Some(request) = request {
            request.on_process_url_fetch_results_complete();
        }
    }
}

impl UrlFetchRequestHooks for UpdateSessionHooks {
    /// `GetURL`: the session URL with the update mask of the fields that are
    /// set, resolved against the base URL.
    fn get_url(&self) -> GURL {
        let state = self.state.borrow();
        let mut update_masks: Vec<&str> = Vec::new();
        if state.session_state.is_some() {
            update_masks.push(SESSION_STATE);
        }
        if state.duration.is_some() {
            update_masks.push(DURATION);
        }
        if state.on_task_config.is_some() || state.captions_config.is_some() {
            update_masks.push(STUDENT_GROUPS_CONFIG);
        }
        let mask = update_masks.join(",");
        let relative_url = replace_string_placeholders(
            UPDATE_SESSION_URL_TEMPLATE,
            &[&state.teacher.gaia_id, &state.session_id, &mask],
        );
        gurl(&state.url_base).resolve(&Url::default(), relative_url.as_bytes())
    }

    /// `MapReasonToError`: the code is kept.
    fn map_reason_to_error(&self, code: ApiErrorCode, _reason: &str) -> ApiErrorCode {
        code
    }

    /// `IsSuccessfulErrorCode`: only HTTP 200 is a success.
    fn is_successful_error_code(&self, error: ApiErrorCode) -> bool {
        error == ApiErrorCode::HTTP_SUCCESS
    }

    /// `GetRequestType`.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Patch
    }

    /// `GetContentData`: the session id and the teacher always, then the
    /// fields that are set. The student groups config is always patched in
    /// full.
    fn get_content_data(
        &self,
        upload_content_type: &mut Vec<u8>,
        upload_content: &mut Vec<u8>,
    ) -> bool {
        *upload_content_type = CONTENT_TYPE_APPLICATION_JSON.as_bytes().to_vec();
        let state = self.state.borrow();

        let mut root = Dict::new();
        // Mandatory data for all update requests.
        root.insert(
            SESSION_ID.to_string(),
            Value::from(state.session_id.as_str()),
        );
        let mut teacher = Dict::new();
        teacher.insert(
            GAIA_ID.to_string(),
            Value::from(state.teacher.gaia_id.as_str()),
        );
        root.insert(TEACHER.to_string(), Value::Dict(teacher));

        if let Some(duration) = state.duration {
            let mut duration_dict = Dict::new();
            // `static_cast<int>(duration_->InSeconds())`.
            duration_dict.insert(SECONDS.to_string(), Value::Int(duration.in_secs() as i32));
            root.insert(DURATION.to_string(), Value::Dict(duration_dict));
        }

        if let Some(session_state) = state.session_state {
            root.insert(SESSION_STATE.to_string(), Value::Int(session_state.0));
        }

        if state.on_task_config.is_some() || state.captions_config.is_some() {
            let mut student_config = Dict::new();
            if let Some(on_task_config) = state.on_task_config.as_ref() {
                let mut on_task_dict = Dict::new();
                parse_on_task_config_json_from_proto(Some(on_task_config), &mut on_task_dict);
                student_config.insert(ON_TASK_CONFIG.to_string(), Value::Dict(on_task_dict));
            }
            if let Some(captions_config) = state.captions_config.as_ref() {
                let mut caption_dict = Dict::new();
                parse_caption_config_json_from_proto(Some(captions_config), &mut caption_dict);
                student_config.insert(CAPTIONS_CONFIG.to_string(), Value::Dict(caption_dict));
            }
            // The session config is duplicated for the access code student. The
            // The C++ comment says this should move to the server.
            let mut group_student_config = Dict::new();
            group_student_config.insert(
                MAIN_STUDENT_GROUP_NAME.to_string(),
                Value::Dict(student_config.clone()),
            );
            group_student_config.insert(
                ACCESS_CODE_GROUP_NAME.to_string(),
                Value::Dict(student_config),
            );
            root.insert(
                STUDENT_GROUPS_CONFIG.to_string(),
                Value::Dict(group_student_config),
            );
        }

        *upload_content = Value::Dict(root).to_json().into_bytes();
        true
    }

    /// `ProcessURLFetchResults`. A success is parsed on the blocking task
    /// queue, and the result is handled on the sender's task queue. Any other
    /// error is reported at once.
    fn process_url_fetch_results(
        &self,
        base: &UrlFetchRequestBase,
        _response_head: Option<&URLResponseHead>,
        _response_file: PathBuf,
        response_body: Vec<u8>,
    ) {
        let error = base.get_error_code();
        match error {
            ApiErrorCode::HTTP_SUCCESS => {
                let weak_hooks = self.this.clone();
                let origin_task_runner = self.origin_task_runner.clone();
                let features = self.features.clone();
                base.blocking_task_runner().post(move || {
                    // `GetSessionProtoFromJson(body, /*is_producer=*/true)`.
                    let parsed = get_session_proto_from_json(&response_body, true, &features);
                    origin_task_runner.post(move || {
                        if let Some(hooks) = weak_hooks.upgrade() {
                            hooks.on_data_parsed(parsed);
                        }
                    });
                });
            }
            _ => {
                self.run_callback(Err(error));
                base.on_process_url_fetch_results_complete();
            }
        }
    }

    /// `RunCallbackOnPrematureFailure`.
    fn run_callback_on_premature_failure(&self, _base: &UrlFetchRequestBase, code: ApiErrorCode) {
        self.run_callback(Err(code));
    }
}

/// `UpdateSessionRequest`: asks the School Tools server to update a session.
/// It derefs to the [`UrlFetchRequestBase`], which has the methods of the C++
/// base class.
pub struct UpdateSessionRequest {
    base: Rc<UrlFetchRequestBase>,
    /// Keeps the hooks alive as long as the request.
    hooks: Rc<UpdateSessionHooks>,
}

impl UpdateSessionRequest {
    /// The constructor. `url_base` is the School Tools base URL, `teacher` the
    /// teacher, `session_id` the session to update, `features` the feature
    /// state that parses the reply, and `callback` gets the result.
    pub fn new(
        sender: Rc<dyn RequestSender>,
        url_base: String,
        teacher: UserIdentity,
        session_id: String,
        callback: UpdateSessionCallback,
        features: FeatureList,
    ) -> Self {
        let origin_task_runner = sender.task_runner();
        let hooks = Rc::new_cyclic(|this| UpdateSessionHooks {
            this: this.clone(),
            origin_task_runner,
            features,
            state: RefCell::new(UpdateSessionState {
                teacher,
                session_id,
                duration: None,
                session_state: None,
                on_task_config: None,
                captions_config: None,
                url_base,
                callback: Some(callback),
            }),
            request: RefCell::new(Weak::new()),
        });
        let base = Rc::new(UrlFetchRequestBase::new(sender, hooks.clone(), None, None));
        *hooks.request.borrow_mut() = Rc::downgrade(&base);
        Self { base, hooks }
    }

    /// `teacher()`. C++ returns a reference, which is a copy here.
    pub fn teacher(&self) -> UserIdentity {
        self.hooks.state.borrow().teacher.clone()
    }

    /// `duration()`: the duration that is set, if any.
    pub fn duration(&self) -> Option<TimeDelta> {
        self.hooks.state.borrow().duration
    }

    /// `session_state()`: the state that is set, if any.
    pub fn session_state(&self) -> Option<Session_SessionState> {
        self.hooks.state.borrow().session_state
    }

    /// `on_task_config()`: a copy of the config that was set, if any.
    pub fn on_task_config(&self) -> Option<OnTaskConfig> {
        self.hooks.state.borrow().on_task_config.clone()
    }

    /// `captions_config()`: a copy of the config that was set, if any.
    pub fn captions_config(&self) -> Option<CaptionsConfig> {
        self.hooks.state.borrow().captions_config.clone()
    }

    /// `set_duration`. `None` removes the duration from the update.
    pub fn set_duration(&self, duration: Option<TimeDelta>) {
        self.hooks.state.borrow_mut().duration = duration;
    }

    /// `set_session_state`. `None` removes the state from the update.
    pub fn set_session_state(&self, session_state: Option<Session_SessionState>) {
        self.hooks.state.borrow_mut().session_state = session_state;
    }

    /// `set_on_task_config`. `None` removes the config from the update.
    pub fn set_on_task_config(&self, on_task_config: Option<OnTaskConfig>) {
        self.hooks.state.borrow_mut().on_task_config = on_task_config;
    }

    /// `set_captions_config`. `None` removes the config from the update.
    pub fn set_captions_config(&self, captions_config: Option<CaptionsConfig>) {
        self.hooks.state.borrow_mut().captions_config = captions_config;
    }

    /// `OverrideURLForTesting`: replaces the base URL.
    pub fn override_url_for_testing(&self, url: String) {
        self.hooks.state.borrow_mut().url_base = url;
    }

    /// `callback()`: takes the callback out of the request. Returns `None`
    /// when it was already taken.
    pub fn callback(&self) -> Option<UpdateSessionCallback> {
        self.hooks.state.borrow_mut().callback.take()
    }
}

impl Deref for UpdateSessionRequest {
    type Target = UrlFetchRequestBase;

    fn deref(&self) -> &UrlFetchRequestBase {
        &self.base
    }
}
