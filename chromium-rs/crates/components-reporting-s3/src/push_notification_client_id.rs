// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/push_notification/push_notification_client_id.{h,cc}`.

/// `push_notification::ClientId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientId {
    Test,
}

/// `kTestClientId`.
pub const K_TEST_CLIENT_ID: &str = "test";

/// `GetClientIdStr`: the text of `id`, if it has one.
pub fn get_client_id_str(id: ClientId) -> Option<String> {
    match id {
        ClientId::Test => Some(K_TEST_CLIENT_ID.to_owned()),
    }
}

/// `GetClientIdFromStr`: the client that has the text `id_string`.
pub fn get_client_id_from_str(id_string: &str) -> Option<ClientId> {
    if id_string == K_TEST_CLIENT_ID {
        return Some(ClientId::Test);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_test_client() {
        let text = get_client_id_str(ClientId::Test);
        assert_eq!(text.as_deref(), Some("test"));
        assert_eq!(get_client_id_from_str("test"), Some(ClientId::Test));
        assert_eq!(get_client_id_from_str("other"), None);
    }
}
