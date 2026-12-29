// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/update_session_config_request.{h,cc}`.
//!
//! [`UpdateSessionConfigRequest`] is a `UrlFetchRequestBase` subclass in C++.
//! Here it owns the base, and the base's hooks are a private
//! [`UpdateSessionConfigHooks`]. The hooks hold the request only by a `Weak`,
//! so a reply that arrives after the request was dropped does nothing, as the
//! C++ `WeakPtr` does.

use std::cell::RefCell;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::boca_constants::{
    CAPTIONS_CONFIG, CONTENT_TYPE_APPLICATION_JSON, ON_TASK_CONFIG, SESSION_CONFIG,
    STUDENT_GROUP_IDS, UPDATE_SESSION_CONFIG_URL_TEMPLATE,
    UPDATE_SESSION_CONFIG_URL_TEMPLATE_WITH_UPDATE_MASK,
};
use chromeos_ash_s20::session_parser::{
    parse_caption_config_json_from_proto, parse_on_task_config_json_from_proto,
};
use chromeos_ash_s30::url_template::replace_string_placeholders;
use chromium_base::value::{Dict, List, Value};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_proto::chromeos::ash::components::boca::proto::roster::UserIdentity;
use chromium_proto::chromeos::ash::components::boca::proto::session::{
    CaptionsConfig, OnTaskConfig,
};
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::{
    HttpRequestMethod, RequestSender, UrlFetchRequestBase, UrlFetchRequestHooks,
};
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

/// `UpdateSessionConfigCallback`: gets `true` on success, or the error code.
pub type UpdateSessionConfigCallback = Box<dyn FnOnce(Result<bool, ApiErrorCode>)>;

/// The fields of the request that the hooks and the request both use.
struct UpdateSessionConfigState {
    teacher: UserIdentity,
    session_id: String,
    group_ids: Vec<String>,
    on_task_config: Option<OnTaskConfig>,
    captions_config: Option<CaptionsConfig>,
    /// `url_base_`. It can be replaced for tests.
    url_base: String,
    /// `callback_`. It is taken when it runs, so it runs once.
    callback: Option<UpdateSessionConfigCallback>,
}

/// The hooks of the base request.
struct UpdateSessionConfigHooks {
    state: RefCell<UpdateSessionConfigState>,
    /// The request, set once the base has been made.
    request: RefCell<Weak<UrlFetchRequestBase>>,
}

impl UpdateSessionConfigHooks {
    /// Runs the callback with `result`, taking it out first so that the
    /// callback runs with no borrow held.
    ///
    /// # Panics
    ///
    /// Panics if the callback has already run (`CHECK`).
    fn run_callback(&self, result: Result<bool, ApiErrorCode>) {
        let callback = self.state.borrow_mut().callback.take();
        match callback {
            Some(callback) => callback(result),
            None => panic!("callback_ is null"),
        }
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

impl UrlFetchRequestHooks for UpdateSessionConfigHooks {
    /// `GetURL`: the config URL, with the update mask of the one config that
    /// is set. With no config the URL is empty.
    fn get_url(&self) -> GURL {
        let state = self.state.borrow();
        let has_on_task = state.on_task_config.is_some();
        let has_captions = state.captions_config.is_some();
        if has_on_task && has_captions {
            let relative_url = replace_string_placeholders(
                UPDATE_SESSION_CONFIG_URL_TEMPLATE,
                &[&state.teacher.gaia_id, &state.session_id],
            );
            return gurl(&state.url_base).resolve(&Url::default(), relative_url.as_bytes());
        }
        let field_mask = if has_on_task {
            ON_TASK_CONFIG
        } else if has_captions {
            CAPTIONS_CONFIG
        } else {
            return GURL::default();
        };
        let relative_url = replace_string_placeholders(
            UPDATE_SESSION_CONFIG_URL_TEMPLATE_WITH_UPDATE_MASK,
            &[&state.teacher.gaia_id, &state.session_id, field_mask],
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

    /// `GetContentData`: the student config that is set, and the group ids,
    /// as JSON. With no config the body is an empty object.
    fn get_content_data(
        &self,
        upload_content_type: &mut Vec<u8>,
        upload_content: &mut Vec<u8>,
    ) -> bool {
        *upload_content_type = CONTENT_TYPE_APPLICATION_JSON.as_bytes().to_vec();
        let state = self.state.borrow();
        let mut root = Dict::new();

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
            let group_ids: List = state
                .group_ids
                .iter()
                .map(|id| Value::from(id.as_str()))
                .collect();
            root.insert(SESSION_CONFIG.to_string(), Value::Dict(student_config));
            root.insert(STUDENT_GROUP_IDS.to_string(), Value::List(group_ids));
        }

        *upload_content = Value::Dict(root).to_json().into_bytes();
        true
    }

    /// `ProcessURLFetchResults`. A success completes at once, with `true`.
    /// Any other error is reported as it is.
    fn process_url_fetch_results(
        &self,
        base: &UrlFetchRequestBase,
        _response_head: Option<&URLResponseHead>,
        _response_file: PathBuf,
        _response_body: Vec<u8>,
    ) {
        let error = base.get_error_code();
        match error {
            ApiErrorCode::HTTP_SUCCESS => {
                // `OnDataParsed`: the body is not read.
                self.run_callback(Ok(true));
                self.complete();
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

/// `UpdateSessionConfigRequest`: asks the School Tools server to update the
/// configs of a session. It derefs to the [`UrlFetchRequestBase`], which has
/// the methods of the C++ base class.
pub struct UpdateSessionConfigRequest {
    base: Rc<UrlFetchRequestBase>,
    /// Keeps the hooks alive as long as the request.
    hooks: Rc<UpdateSessionConfigHooks>,
}

impl UpdateSessionConfigRequest {
    /// The constructor. `url_base` is the School Tools base URL, `teacher` the
    /// teacher, `session_id` the session, and `callback` gets the result.
    pub fn new(
        sender: Rc<dyn RequestSender>,
        url_base: String,
        teacher: UserIdentity,
        session_id: String,
        callback: UpdateSessionConfigCallback,
    ) -> Self {
        let hooks = Rc::new(UpdateSessionConfigHooks {
            state: RefCell::new(UpdateSessionConfigState {
                teacher,
                session_id,
                group_ids: Vec::new(),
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

    /// `on_task_config()`: a copy of the config that was set, if any.
    pub fn on_task_config(&self) -> Option<OnTaskConfig> {
        self.hooks.state.borrow().on_task_config.clone()
    }

    /// `captions_config()`: a copy of the config that was set, if any.
    pub fn captions_config(&self) -> Option<CaptionsConfig> {
        self.hooks.state.borrow().captions_config.clone()
    }

    /// `group_ids()`: a copy of the group ids.
    pub fn group_ids(&self) -> Vec<String> {
        self.hooks.state.borrow().group_ids.clone()
    }

    /// `set_on_task_config`.
    pub fn set_on_task_config(&self, on_task_config: OnTaskConfig) {
        self.hooks.state.borrow_mut().on_task_config = Some(on_task_config);
    }

    /// `set_captions_config`.
    pub fn set_captions_config(&self, captions_config: CaptionsConfig) {
        self.hooks.state.borrow_mut().captions_config = Some(captions_config);
    }

    /// `set_group_ids`.
    pub fn set_group_ids(&self, group_ids: Vec<String>) {
        self.hooks.state.borrow_mut().group_ids = group_ids;
    }

    /// `OverrideURLForTesting`: replaces the base URL.
    pub fn override_url_for_testing(&self, url: String) {
        self.hooks.state.borrow_mut().url_base = url;
    }

    /// `callback()`: takes the callback out of the request. Returns `None`
    /// when it was already taken.
    pub fn callback(&self) -> Option<UpdateSessionConfigCallback> {
        self.hooks.state.borrow_mut().callback.take()
    }
}

impl Deref for UpdateSessionConfigRequest {
    type Target = UrlFetchRequestBase;

    fn deref(&self) -> &UrlFetchRequestBase {
        &self.base
    }
}
