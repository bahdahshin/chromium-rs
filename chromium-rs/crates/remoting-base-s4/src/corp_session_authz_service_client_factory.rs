// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/corp_session_authz_service_client_factory.h` and
//! `remoting/base/corp_session_authz_service_client_factory.cc`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use gpu_command_buffer_s6::oauth_token_getter_proxy::OAuthTokenGetterProxy;
use remoting_base_s1::authentication_method::AuthenticationMethod;
use remoting_base_s1::oauth_token_getter::OAuthTokenGetter;
use remoting_base_s3::session_authz_service_client::SessionAuthzServiceClient;
use remoting_base_s3::session_authz_service_client_factory::SessionAuthzServiceClientFactory;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

use crate::corp_session_authz_service_client::CorpSessionAuthzServiceClient;

/// A [`SessionAuthzServiceClientFactory`] that creates Corp SessionAuthz service
/// clients.
pub struct CorpSessionAuthzServiceClientFactory {
    url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    oauth_token_getter: Weak<RefCell<dyn OAuthTokenGetter>>,
    oauth_token_getter_task_runner: TaskQueue,
    support_id: String,
}

impl CorpSessionAuthzServiceClientFactory {
    /// `support_id` is the 7-digit support ID. It is empty when the connection
    /// is a remote access.
    ///
    /// `task_queue` is the sequence of the clients this factory creates. The C++
    /// takes it from `SequencedTaskRunner::GetCurrentDefault()`, and the owner
    /// runs it here.
    ///
    /// The C++ `CHECK`s that `url_loader_factory` is not null. The argument here
    /// is never null.
    pub fn new(
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        oauth_token_getter: Weak<RefCell<dyn OAuthTokenGetter>>,
        support_id: &str,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            url_loader_factory,
            oauth_token_getter,
            oauth_token_getter_task_runner: task_queue,
            support_id: support_id.to_string(),
        }
    }
}

impl SessionAuthzServiceClientFactory for CorpSessionAuthzServiceClientFactory {
    fn create(&self) -> Box<dyn SessionAuthzServiceClient> {
        let proxy = Rc::new(RefCell::new(OAuthTokenGetterProxy::new(
            self.oauth_token_getter.clone(),
            self.oauth_token_getter_task_runner.clone(),
        )));
        Box::new(CorpSessionAuthzServiceClient::new(
            self.url_loader_factory.clone(),
            proxy,
            &self.support_id,
            self.oauth_token_getter_task_runner.clone(),
        ))
    }

    fn method(&self) -> AuthenticationMethod {
        AuthenticationMethod::CorpSessionAuthzSpake2Curve25519
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    use crate::protobuf_http_client::tests::{FakeNetwork, FakeTokenGetter, TestEnvironment};
    use remoting_base_s1::oauth_token_getter::TokenStatus;
    use remoting_base_s1::oauth_token_info::OAuthTokenInfo;
    use services_network_s7::simple_url_loader::SimpleURLLoader;

    /// `CreatesClientUsingProvidedTokenGetterForRemoteAccess`. The C++ test checks
    /// that the request has the path of the Corp endpoint only in the internal
    /// build (`REMOTING_INTERNAL`). The endpoint is internal-only and empty here,
    /// so this port checks the rest: the client is sent with the token.
    #[test]
    fn creates_client_using_provided_token_getter_for_remote_access() {
        let network = Rc::new(FakeNetwork::default());
        let token = Rc::new(RefCell::new(FakeTokenGetter::new(
            TokenStatus::Success,
            OAuthTokenInfo::new("fake_access_token"),
        )));
        let token_dyn: Rc<RefCell<dyn OAuthTokenGetter>> = token.clone();
        let queue = TaskQueue::default();
        let factory = CorpSessionAuthzServiceClientFactory::new(
            network.clone(),
            Rc::downgrade(&token_dyn),
            "",
            queue.clone(),
        );
        assert_eq!(
            factory.method(),
            AuthenticationMethod::CorpSessionAuthzSpake2Curve25519
        );

        // The requests of the client run on the queue of the factory, as the C++
        // client runs on the current sequence.
        SimpleURLLoader::set_environment(Rc::new(TestEnvironment {
            queue: queue.clone(),
        }));
        let mut client = factory.create();
        client.generate_host_token(Box::new(|_, _| {}));
        queue.run_until_idle();

        assert_eq!(network.num_pending(), 1);
        assert_eq!(
            network.header_value(0, "Authorization"),
            Some(b"Bearer fake_access_token".to_vec())
        );
    }

    /// `DropsRequestsAfterTokenGetterDestroyed`.
    #[test]
    fn drops_requests_after_token_getter_destroyed() {
        let network = Rc::new(FakeNetwork::default());
        let token = Rc::new(RefCell::new(FakeTokenGetter::new(
            TokenStatus::Success,
            OAuthTokenInfo::new("fake_access_token"),
        )));
        let token_dyn: Rc<RefCell<dyn OAuthTokenGetter>> = token.clone();
        let queue = TaskQueue::default();
        let factory = CorpSessionAuthzServiceClientFactory::new(
            network.clone(),
            Rc::downgrade(&token_dyn),
            "",
            queue.clone(),
        );
        let mut client = factory.create();
        drop(token);
        drop(token_dyn);

        let called = Rc::new(Cell::new(false));
        let called_by_callback = called.clone();
        client.generate_host_token(Box::new(move |_, _| called_by_callback.set(true)));
        queue.run_until_idle();

        assert!(!called.get());
        assert_eq!(network.num_pending(), 0);
    }
}
