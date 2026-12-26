// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/remote_actor/remote_actor_credential_sharing_service.h`:
//! `password_manager::RemoteActorCredentialSharingService`.

use chromium_base::time::TimeDelta;
use chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

use crate::password_proto_utils::get_client_tag;

/// `RemoteActorCredentialSharingService::ShareParameters`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShareParameters {
    /// The obfuscated GAIA ID of the user sharing the credential.
    pub obfuscated_gaia_id: String,
    /// The string form of the target site's origin (e.g. "https://github.com")
    /// for which the credential is valid.
    pub web_origin: String,
    /// The fully populated sync specifics data for the password.
    pub password_data: PasswordSpecificsData,
    /// The duration for which the shared credential remains valid.
    pub time_to_live: TimeDelta,
    /// The task ID of the remote actor requesting the credential.
    pub task_id: String,
    /// The actor's OAuth client ID. Empty means the default
    /// `RemoteActorType::kGemini` client ID of `GetRemoteActorConfig`.
    pub actor_oauth_client_id: String,
    /// The task ID namespace. Must be positive when set. `None` means the default
    /// `RemoteActorType::kGemini` namespace of `GetRemoteActorConfig`.
    pub task_namespace_id: Option<i32>,
}

impl ShareParameters {
    /// `password_client_tag_hash()`: the client tag hash that identifies the
    /// credential, from its specifics data. The hash is base64 text, so it is
    /// returned as a `String`.
    ///
    /// The C++ method takes no argument. Here the hash primitives are passed in,
    /// because the C++ hash uses the obsolete primitives of the embedder.
    pub fn password_client_tag_hash(&self, primitives: &dyn ObsoletePrimitives) -> String {
        let client_tag = get_client_tag(&self.password_data);
        let hash =
            ClientTagHash::from_unhashed(primitives, DataType::Passwords, client_tag.as_bytes());
        String::from_utf8_lossy(hash.value()).into_owned()
    }
}

/// `SharePasswordCallback`: gets whether the share succeeded.
pub type SharePasswordCallback = Box<dyn FnOnce(bool)>;

/// Shares passwords with remote actors. The implementation is a `KeyedService`.
pub trait RemoteActorCredentialSharingService: KeyedService {
    /// Shares a password by uploading it to Passbox, and then granting permission
    /// in Actor Permission Service.
    fn share_password(&mut self, params: &ShareParameters, callback: SharePasswordCallback);
}
