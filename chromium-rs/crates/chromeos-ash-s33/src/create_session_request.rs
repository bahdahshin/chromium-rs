// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/create_session_request.{h,cc}`.
//!
//! [`CreateSessionRequest`] is a `UrlFetchRequestBase` subclass in C++. Here it
//! owns the base, and the base's hooks are a private [`CreateSessionHooks`].
//! The hooks hold the request only by a `Weak`, so a reply that arrives after
//! the request was dropped does nothing, as the C++ `WeakPtr` does.

use std::cell::RefCell;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::boca_constants::{
    ACCESS_CODE_GROUP_NAME, CAPTIONS_CONFIG, CONTENT_TYPE_APPLICATION_JSON,
    CREATE_SESSION_URL_TEMPLATE, DURATION, EMAIL, FULL_NAME, GAIA_ID, JOIN_CODE, JOIN_CODE_ENABLED,
    MAIN_STUDENT_GROUP_NAME, ON_TASK_CONFIG, ROSTER, SECONDS, SESSION_STATE, STUDENT_GROUPS_CONFIG,
    TEACHER,
};
use chromeos_ash_s20::session_parser::{
    get_session_proto_from_json, parse_caption_config_json_from_proto,
    parse_on_task_config_json_from_proto, parse_roster_json_from_proto,
};
use chromeos_ash_s30::url_template::replace_string_placeholders;
use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_proto::chromeos::ash::components::boca::proto::roster::{Roster, UserIdentity};
use chromium_proto::chromeos::ash::components::boca::proto::session::{
    CaptionsConfig, OnTaskConfig, Session, Session_SessionState,
};
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::{
    parse_json, HttpRequestMethod, RequestSender, UrlFetchRequestBase, UrlFetchRequestHooks,
};
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

/// `CreateSessionCallback`: gets the created session, or the error code with
/// the message of the server.
pub type CreateSessionCallback = Box<dyn FnOnce(Result<Box<Session>, (ApiErrorCode, String)>)>;

/// The fields of the request that the hooks and the request both use.
struct CreateSessionState {
    teacher: UserIdentity,
    duration: TimeDelta,
    session_state: Session_SessionState,
    roster: Option<Roster>,
    on_task_config: Option<OnTaskConfig>,
    captions_config: Option<CaptionsConfig>,
    /// `url_base_`. It can be replaced for tests.
    url_base: String,
    /// `callback_`. It is taken when it runs, so it runs once.
    callback: Option<CreateSessionCallback>,
}

/// `ParseErrorMsg`: the message at `error.message` of the body, or empty.
fn parse_error_msg(response_body: &[u8]) -> String {
    let Some(root) = parse_json(response_body) else {
        return String::new();
    };
    if root.as_dict().is_none() {
        return String::new();
    }
    root.find_path("error.message")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// The hooks of the base request.
struct CreateSessionHooks {
    /// The `WeakPtr` factory of the C++ class, for the replies.
    this: Weak<CreateSessionHooks>,
    /// The task queue of the sender, where the replies run.
    origin_task_runner: TaskQueue,
    /// The feature state that the JSON parser reads, passed in place of the
    /// global one of C++.
    features: FeatureList,
    state: RefCell<CreateSessionState>,
    /// The request, set once the base has been made.
    request: RefCell<Weak<UrlFetchRequestBase>>,
}

impl CreateSessionHooks {
    /// Runs the callback with `result`, taking it out first so that the
    /// callback runs with no borrow held.
    ///
    /// # Panics
    ///
    /// Panics if the callback has already run (`CHECK`).
    fn run_callback(&self, result: Result<Box<Session>, (ApiErrorCode, String)>) {
        let callback = self.state.borrow_mut().callback.take();
        match callback {
            Some(callback) => callback(result),
            None => panic!("callback_ is null"),
        }
    }

    /// `OnDataParsed`: reports the parsed session, then completes the request.
    fn on_data_parsed(&self, session: Option<Box<Session>>) {
        match session {
            None => self.run_callback(Err((ApiErrorCode::PARSE_ERROR, String::new()))),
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

    /// `RunCallbackOnPrematureFailureWithMessage`: the error code with the
    /// message of the body.
    fn run_callback_on_premature_failure_with_message(
        &self,
        error: ApiErrorCode,
        response_body: &[u8],
    ) {
        self.run_callback(Err((error, parse_error_msg(response_body))));
    }
}

impl UrlFetchRequestHooks for CreateSessionHooks {
    /// `GetURL`: the sessions URL of the teacher, resolved against the base
    /// URL.
    fn get_url(&self) -> GURL {
        let state = self.state.borrow();
        let relative_url =
            replace_string_placeholders(CREATE_SESSION_URL_TEMPLATE, &[&state.teacher.gaia_id]);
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
        HttpRequestMethod::Post
    }

    /// `GetContentData`: the session metadata, the join code, the roster and
    /// the student configs, as JSON. The main and the access code groups get
    /// the same config.
    fn get_content_data(
        &self,
        upload_content_type: &mut Vec<u8>,
        upload_content: &mut Vec<u8>,
    ) -> bool {
        *upload_content_type = CONTENT_TYPE_APPLICATION_JSON.as_bytes().to_vec();
        let state = self.state.borrow();

        let mut root = Dict::new();

        let mut teacher = Dict::new();
        teacher.insert(
            GAIA_ID.to_string(),
            Value::from(state.teacher.gaia_id.as_str()),
        );
        teacher.insert(
            FULL_NAME.to_string(),
            Value::from(state.teacher.full_name.as_str()),
        );
        teacher.insert(EMAIL.to_string(), Value::from(state.teacher.email.as_str()));
        root.insert(TEACHER.to_string(), Value::Dict(teacher));

        let mut duration = Dict::new();
        // `static_cast<int>(duration_.InSeconds())`.
        duration.insert(
            SECONDS.to_string(),
            Value::Int(state.duration.in_secs() as i32),
        );
        root.insert(DURATION.to_string(), Value::Dict(duration));

        root.insert(SESSION_STATE.to_string(), Value::Int(state.session_state.0));

        // Enable access code.
        let mut join_code = Dict::new();
        join_code.insert(JOIN_CODE_ENABLED.to_string(), Value::Bool(true));
        root.insert(JOIN_CODE.to_string(), Value::Dict(join_code));

        // Roster info.
        if let Some(roster) = state.roster.as_ref() {
            let mut roster_dict = Dict::new();
            parse_roster_json_from_proto(Some(roster), &mut roster_dict);
            root.insert(ROSTER.to_string(), Value::Dict(roster_dict));
        }

        let mut student_config = Dict::new();

        // On task config.
        if let Some(on_task_config) = state.on_task_config.as_ref() {
            let mut on_task_dict = Dict::new();
            parse_on_task_config_json_from_proto(Some(on_task_config), &mut on_task_dict);
            student_config.insert(ON_TASK_CONFIG.to_string(), Value::Dict(on_task_dict));
        }

        // Caption config.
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

        *upload_content = Value::Dict(root).to_json().into_bytes();
        true
    }

    /// `ProcessURLFetchResults`. A success is parsed on the blocking task
    /// queue, and the result is handled on the sender's task queue. Any other
    /// error is reported with the message of the body.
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
                self.run_callback_on_premature_failure_with_message(error, &response_body);
                base.on_process_url_fetch_results_complete();
            }
        }
    }

    /// `RunCallbackOnPrematureFailure`: the error code, with an empty message.
    fn run_callback_on_premature_failure(&self, _base: &UrlFetchRequestBase, code: ApiErrorCode) {
        self.run_callback(Err((code, String::new())));
    }
}

/// `CreateSessionRequest`: asks the School Tools server to create a session
/// for a teacher. It derefs to the [`UrlFetchRequestBase`], which has the
/// methods of the C++ base class.
pub struct CreateSessionRequest {
    base: Rc<UrlFetchRequestBase>,
    /// Keeps the hooks alive as long as the request.
    hooks: Rc<CreateSessionHooks>,
}

impl CreateSessionRequest {
    /// The constructor. `url_base` is the School Tools base URL, `teacher` the
    /// teacher, `features` the feature state that parses the reply, and
    /// `callback` gets the result.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        sender: Rc<dyn RequestSender>,
        url_base: String,
        teacher: UserIdentity,
        duration: TimeDelta,
        session_state: Session_SessionState,
        callback: CreateSessionCallback,
        features: FeatureList,
    ) -> Self {
        let origin_task_runner = sender.task_runner();
        let hooks = Rc::new_cyclic(|this| CreateSessionHooks {
            this: this.clone(),
            origin_task_runner,
            features,
            state: RefCell::new(CreateSessionState {
                teacher,
                duration,
                session_state,
                roster: None,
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

    /// `duration()`.
    pub fn duration(&self) -> TimeDelta {
        self.hooks.state.borrow().duration
    }

    /// `session_state()`.
    pub fn session_state(&self) -> Session_SessionState {
        self.hooks.state.borrow().session_state
    }

    /// `roster()`: a copy of the roster that was set, if any.
    pub fn roster(&self) -> Option<Roster> {
        self.hooks.state.borrow().roster.clone()
    }

    /// `on_task_config()`: a copy of the config that was set, if any.
    pub fn on_task_config(&self) -> Option<OnTaskConfig> {
        self.hooks.state.borrow().on_task_config.clone()
    }

    /// `captions_config()`: a copy of the config that was set, if any.
    pub fn captions_config(&self) -> Option<CaptionsConfig> {
        self.hooks.state.borrow().captions_config.clone()
    }

    /// `OverrideURLForTesting`: replaces the base URL.
    pub fn override_url_for_testing(&self, url: String) {
        self.hooks.state.borrow_mut().url_base = url;
    }

    /// `set_roster`: replaces the roster. `None` removes it.
    pub fn set_roster(&self, roster: Option<Roster>) {
        self.hooks.state.borrow_mut().roster = roster;
    }

    /// `set_on_task_config`: replaces the config. `None` removes it.
    pub fn set_on_task_config(&self, on_task_config: Option<OnTaskConfig>) {
        self.hooks.state.borrow_mut().on_task_config = on_task_config;
    }

    /// `set_captions_config`: replaces the config. `None` removes it.
    pub fn set_captions_config(&self, captions_config: Option<CaptionsConfig>) {
        self.hooks.state.borrow_mut().captions_config = captions_config;
    }

    /// `callback()`: takes the callback out of the request. Returns `None`
    /// when it was already taken.
    pub fn callback(&self) -> Option<CreateSessionCallback> {
        self.hooks.state.borrow_mut().callback.take()
    }
}

impl Deref for CreateSessionRequest {
    type Target = UrlFetchRequestBase;

    fn deref(&self) -> &UrlFetchRequestBase {
        &self.base
    }
}
