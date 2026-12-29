// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/tachyon_registrar.{h,cc}`:
//! signs the client into the Tachyon messaging service and keeps the token.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s12::tachyon_response::TachyonResponse;
use chromeos_ash_s2::request_data_wrapper::RequestDataWrapper;
use chromeos_ash_s2::tachyon_authed_client::TachyonAuthedClient;
use chromeos_ash_s2::tachyon_constants::{SIGNIN_GAIA_URL, TACHYON_APP_NAME};
use chromeos_ash_s6::tachyon_utils::get_request_header_template;
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon::{
    RegisterData, SignInGaiaRequest, SignInGaiaResponse,
};
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon_common::DeviceId;
use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon_enums::DeviceIdType_Type;
use chromium_proto::wire::Message;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};

/// `kMaxRetries`.
const MAX_RETRIES: i32 = 3;

/// The `uma_name` of the request (`request_data->uma_name`).
const UMA_NAME: &str = "SigninGaia";

/// The traffic annotation of the registration request (`kTrafficAnnotation`).
pub const TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
    StringLiteralToHash::new("ash_babelorca_tachyon_registrar"),
    r#"
        semantics {
          sender: "School Tools"
          description: "Sign into Google instant messaging service so that "
                        "captions be sent and received during a School "
                        "Tools session."
          trigger: "User enables sending or recieivng captions during a School "
                    "Tools session"
          data: "User oauth token for using the instant messaging service."
          user_data {
            type: ACCESS_TOKEN
          }
          destination: GOOGLE_OWNED_SERVICE
          internal {
            contacts {
              email: "cros-edu-eng@google.com"
            }
          }
          last_reviewed: "2024-10-15"
        }
        policy {
          cookies_allowed: NO
          setting: "This request cannot be stopped in settings, but will not "
                    "be sent if the user does not enable session captions in "
                    "School Tools."
          policy_exception_justification: "Not implemented."
        })"#,
);

/// The client that sends the authenticated requests. It is shared with the
/// other users of the client, which is why it is not owned here.
pub type SharedAuthedClient = Rc<RefCell<dyn TachyonAuthedClient<TachyonResponse>>>;

/// The state that the response callback reaches through a `Weak`, as the C++
/// `WeakPtr` does.
struct RegistrarState {
    /// `tachyon_token_`: the token of the registration response. Its bytes are
    /// kept as they came, since the token is binary data. `None` if the
    /// registration did not start, is in progress or failed.
    tachyon_token: Option<Vec<u8>>,
}

/// `ash::babelorca::TachyonRegistrar`.
pub struct TachyonRegistrar {
    authed_client: SharedAuthedClient,
    state: Rc<RefCell<RegistrarState>>,
}

impl TachyonRegistrar {
    /// `TachyonRegistrar(TachyonAuthedClient* authed_client)`.
    pub fn new(authed_client: SharedAuthedClient) -> Self {
        Self {
            authed_client,
            state: Rc::new(RefCell::new(RegistrarState {
                tachyon_token: None,
            })),
        }
    }

    /// `Register()`: sends the registration of `client_uuid`. `success_cb` gets
    /// whether the registration worked.
    pub fn register(&self, client_uuid: &str, success_cb: Box<dyn FnOnce(bool)>) {
        let signin_request = SignInGaiaRequest {
            app: TACHYON_APP_NAME.to_owned(),
            header: Some(get_request_header_template()),
            register_data: Some(RegisterData {
                device_id: Some(DeviceId {
                    r#type: DeviceIdType_Type::CLIENT_UUID,
                    id: client_uuid.to_owned(),
                    unknown_fields: Vec::new(),
                }),
                unknown_fields: Vec::new(),
            }),
            ..Default::default()
        };
        let weak = Rc::downgrade(&self.state);
        let response_callback: Box<dyn FnOnce(TachyonResponse)> =
            Box::new(move |response| on_response(&weak, success_cb, response));
        let mut request_data = Box::new(RequestDataWrapper::new(
            TRAFFIC_ANNOTATION,
            SIGNIN_GAIA_URL,
            MAX_RETRIES,
            response_callback,
        ));
        request_data.uma_name = Some(UMA_NAME.to_owned());
        self.authed_client
            .borrow_mut()
            .start_authed_request(request_data, Box::new(signin_request));
    }

    /// `GetTachyonToken()`: the token from the registration response, or `None`.
    pub fn get_tachyon_token(&self) -> Option<Vec<u8>> {
        self.state.borrow().tachyon_token.clone()
    }

    /// `ResetToken()`.
    pub fn reset_token(&self) {
        self.state.borrow_mut().tachyon_token = None;
    }
}

/// `TachyonRegistrar::OnResponse()`. A callback whose registrar is gone does
/// nothing, as a `WeakPtr` callback does.
fn on_response(
    state: &Weak<RefCell<RegistrarState>>,
    success_cb: Box<dyn FnOnce(bool)>,
    response: TachyonResponse,
) {
    let Some(state) = state.upgrade() else {
        return;
    };
    if !response.ok() {
        success_cb(false);
        return;
    }
    let Ok(signin_response) = SignInGaiaResponse::decode(response.response_body()) else {
        // LOG(ERROR) "Unable to parse Tachyon response".
        success_cb(false);
        return;
    };
    let payload = signin_response.auth_token.unwrap_or_default().payload;
    state.borrow_mut().tachyon_token = Some(payload);
    success_cb(true);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s12::tachyon_response::Status;
    use chromeos_ash_s2::tachyon_authed_client::MessageLite;
    use chromium_proto::chromeos::ash::components::boca::babelorca::proto::tachyon_common::AuthToken;
    use std::cell::Cell;

    const CLIENT_UUID: &str = "client-uuid";
    const TACHYON_TOKEN: &[u8] = b"tachyon-token";

    /// `FakeTachyonAuthedClient`: keeps the response callback of the last request,
    /// so that the test runs it.
    #[derive(Default)]
    struct FakeAuthedClient {
        response_cb: Option<Box<dyn FnOnce(TachyonResponse)>>,
    }

    impl TachyonAuthedClient<TachyonResponse> for FakeAuthedClient {
        fn start_authed_request(
            &mut self,
            request_data: Box<RequestDataWrapper<TachyonResponse>>,
            _request_proto: Box<dyn MessageLite>,
        ) {
            self.response_cb = Some(request_data.response_cb);
        }

        fn start_authed_request_string(
            &mut self,
            request_data: Box<RequestDataWrapper<TachyonResponse>>,
            _request_string: Vec<u8>,
        ) {
            self.response_cb = Some(request_data.response_cb);
        }
    }

    /// `ExecuteResponseCallback()`. The client is not borrowed while the callback
    /// runs, since the callback may start another request.
    fn execute_response(fake: &Rc<RefCell<FakeAuthedClient>>, response: TachyonResponse) {
        let cb = fake.borrow_mut().response_cb.take();
        if let Some(cb) = cb {
            cb(response);
        }
    }

    #[test]
    fn successful_registration() {
        let fake = Rc::new(RefCell::new(FakeAuthedClient::default()));
        let shared: SharedAuthedClient = fake.clone();
        let registrar = TachyonRegistrar::new(shared);
        let result = Rc::new(Cell::new(None));
        let result_cb = Rc::clone(&result);
        registrar.register(CLIENT_UUID, Box::new(move |ok| result_cb.set(Some(ok))));
        let signin_response = SignInGaiaResponse {
            auth_token: Some(AuthToken {
                payload: TACHYON_TOKEN.to_vec(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let body = signin_response.encode();
        execute_response(
            &fake,
            TachyonResponse::from_net_result(0, Some(200), Some(body)),
        );
        assert_eq!(result.get(), Some(true));
        assert_eq!(registrar.get_tachyon_token(), Some(TACHYON_TOKEN.to_vec()));
        registrar.reset_token();
        assert_eq!(registrar.get_tachyon_token(), None);
    }

    #[test]
    fn failed_registration() {
        let fake = Rc::new(RefCell::new(FakeAuthedClient::default()));
        let shared: SharedAuthedClient = fake.clone();
        let registrar = TachyonRegistrar::new(shared);
        let result = Rc::new(Cell::new(None));
        let result_cb = Rc::clone(&result);
        registrar.register(CLIENT_UUID, Box::new(move |ok| result_cb.set(Some(ok))));
        execute_response(&fake, TachyonResponse::from_status(Status::HttpError));
        assert_eq!(result.get(), Some(false));
        assert_eq!(registrar.get_tachyon_token(), None);
    }
}
