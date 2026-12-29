// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/sensitive_token_store.{h,cc}`.

use chromium_base::token::{SystemRandom, UnguessableToken};
use components_password_manager_s2::browser::actor_login::actor_login_types::{
    Credential, CredentialType,
};
use std::collections::VecDeque;
use std::fmt;
use url_s3::origin::Origin;

/// `actor_login::CredentialPayload`.
#[derive(Clone)]
pub struct CredentialPayload {
    pub kind: Kind,
    pub credential: Credential,
    pub should_store_permission: bool,
}

/// `CredentialPayload::Kind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Username,
    Password,
    Federated,
}

/// `SensitiveTokenStore::Token`: `base::StrongAlias<TokenTag, std::string>`.
/// The default token is the empty string.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Token(String);

impl Token {
    /// Wraps the text of a token.
    pub fn new(value: impl Into<String>) -> Self {
        Token(value.into())
    }

    /// The text of the token.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `Token::empty()`.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `std::string::starts_with`.
    pub fn starts_with(&self, prefix: &str) -> bool {
        self.0.starts_with(prefix)
    }
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// `SensitiveTokenStore::Payload`: `std::variant<CredentialPayload>`. Other
/// payload types can be added as variants.
#[derive(Clone)]
pub enum Payload {
    Credential(CredentialPayload),
}

/// `SensitiveTokenStore::TokenData`.
#[derive(Clone)]
pub struct TokenData {
    pub payload: Payload,
    /// The origin for which the token was issued (matches
    /// `credential.request_origin` for `CredentialPayload`).
    pub origin: Origin,
}

/// `SensitiveTokenStore::PasswordTokens`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordTokens {
    /// Empty if the credential has no username.
    pub username_token: Token,
    pub password_token: Token,
}

/// `SensitiveTokenStore::FederatedToken`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FederatedToken {
    pub token: Token,
}

/// `SensitiveTokenStore::CredentialToken`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CredentialToken {
    Password(PasswordTokens),
    Federated(FederatedToken),
}

/// `actor_login::SensitiveTokenStore`.
#[derive(Default)]
pub struct SensitiveTokenStore {
    /// Oldest entry first. The C++ holds this in a `base::circular_deque`.
    tokens: VecDeque<(Token, TokenData)>,
}

impl SensitiveTokenStore {
    /// `SensitiveTokenStore::kMaxTokens`.
    pub const MAX_TOKENS: usize = 256;

    /// `SensitiveTokenStore::SensitiveTokenStore()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Mints opaque tokens for `credential` bound to
    /// `credential.request_origin`, storing each token as its own entry:
    /// - For `CredentialType::Password`: a `cred_usr_` username token (empty if
    ///   the username is empty) and a `cred_pwd_` password token.
    /// - For `CredentialType::Federated`: a `cred_fed_` token.
    ///
    /// If the store is at `MAX_TOKENS`, the oldest entry is evicted (FIFO).
    pub fn issue_credential_tokens(
        &mut self,
        credential: &Credential,
        should_store_permission: bool,
    ) -> CredentialToken {
        match credential.credential_type {
            CredentialType::Federated => {
                let token = self.issue_token(
                    "cred_fed_",
                    Payload::Credential(CredentialPayload {
                        kind: Kind::Federated,
                        credential: credential.clone(),
                        should_store_permission,
                    }),
                    credential.request_origin.clone(),
                );
                CredentialToken::Federated(FederatedToken { token })
            }
            CredentialType::Password => {
                let mut issued = PasswordTokens::default();
                if !credential.username.is_empty() {
                    issued.username_token = self.issue_token(
                        "cred_usr_",
                        Payload::Credential(CredentialPayload {
                            kind: Kind::Username,
                            credential: credential.clone(),
                            should_store_permission,
                        }),
                        credential.request_origin.clone(),
                    );
                }
                issued.password_token = self.issue_token(
                    "cred_pwd_",
                    Payload::Credential(CredentialPayload {
                        kind: Kind::Password,
                        credential: credential.clone(),
                        should_store_permission,
                    }),
                    credential.request_origin.clone(),
                );
                CredentialToken::Password(issued)
            }
        }
    }

    /// Returns a copy of the data for `token` without removing it (allowing
    /// multi-step flows and retries), or `None` if not found.
    pub fn resolve_token(&self, token: &Token) -> Option<TokenData> {
        self.tokens
            .iter()
            .find(|(stored, _)| stored == token)
            .map(|(_, data)| data.clone())
    }

    /// `SensitiveTokenStore::IssueToken`.
    fn issue_token(&mut self, token_prefix: &str, payload: Payload, origin: Origin) -> Token {
        if self.tokens.len() >= Self::MAX_TOKENS {
            self.tokens.pop_front();
        }
        let token = Token::new(format!(
            "{}{}",
            token_prefix,
            UnguessableToken::create(&SystemRandom)
        ));
        self.tokens
            .push_back((token.clone(), TokenData { payload, origin }));
        token
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::{gurl, Url};

    fn example_origin() -> Origin {
        Origin::create(&Url::default(), &gurl("https://example.com"))
    }

    fn make_credential(credential_type: CredentialType, username: &str) -> Credential {
        Credential {
            credential_type,
            username: username.to_string(),
            request_origin: example_origin(),
            ..Credential::default()
        }
    }

    fn payload_of(data: &TokenData) -> &CredentialPayload {
        match &data.payload {
            Payload::Credential(payload) => payload,
        }
    }

    #[test]
    fn issue_and_resolve_password_tokens() {
        let mut store = SensitiveTokenStore::new();
        let origin = example_origin();
        let CredentialToken::Password(tokens) = store
            .issue_credential_tokens(&make_credential(CredentialType::Password, "alice"), true)
        else {
            panic!("expected password tokens");
        };
        assert!(tokens.username_token.starts_with("cred_usr_"));
        assert!(tokens.password_token.starts_with("cred_pwd_"));

        let username_data = store
            .resolve_token(&tokens.username_token)
            .expect("username token");
        assert_eq!(username_data.origin, origin);
        let username_payload = payload_of(&username_data);
        assert_eq!(username_payload.kind, Kind::Username);
        assert_eq!(username_payload.credential.username, "alice");
        assert!(username_payload.should_store_permission);

        let password_data = store
            .resolve_token(&tokens.password_token)
            .expect("password token");
        assert_eq!(password_data.origin, origin);
        let password_payload = payload_of(&password_data);
        assert_eq!(password_payload.kind, Kind::Password);
        assert_eq!(password_payload.credential.username, "alice");
        assert!(password_payload.should_store_permission);

        // ResolveToken does not consume the token, allowing retries.
        assert!(store.resolve_token(&tokens.password_token).is_some());
    }

    #[test]
    fn issue_password_tokens_empty_username() {
        let mut store = SensitiveTokenStore::new();
        let CredentialToken::Password(tokens) =
            store.issue_credential_tokens(&make_credential(CredentialType::Password, ""), false)
        else {
            panic!("expected password tokens");
        };
        assert!(tokens.username_token.is_empty());
        assert!(tokens.password_token.starts_with("cred_pwd_"));
    }

    #[test]
    fn issue_and_resolve_federated_token() {
        let mut store = SensitiveTokenStore::new();
        let origin = example_origin();
        let CredentialToken::Federated(federated) = store.issue_credential_tokens(
            &make_credential(CredentialType::Federated, "alice@gmail.com"),
            false,
        ) else {
            panic!("expected federated token");
        };
        assert!(federated.token.starts_with("cred_fed_"));
        let data = store
            .resolve_token(&federated.token)
            .expect("federated token");
        assert_eq!(data.origin, origin);
        let payload = payload_of(&data);
        assert_eq!(payload.kind, Kind::Federated);
        assert_eq!(payload.credential.username, "alice@gmail.com");
    }

    #[test]
    fn rejects_empty_and_unknown_tokens() {
        let store = SensitiveTokenStore::new();
        assert!(store.resolve_token(&Token::new("")).is_none());
        assert!(store.resolve_token(&Token::new("unknown")).is_none());
    }

    #[test]
    fn evicts_oldest_token_at_max_tokens() {
        let mut store = SensitiveTokenStore::new();
        let mut tokens = Vec::new();
        for _ in 0..SensitiveTokenStore::MAX_TOKENS {
            let CredentialToken::Password(issued) = store
                .issue_credential_tokens(&make_credential(CredentialType::Password, ""), false)
            else {
                panic!("expected password tokens");
            };
            tokens.push(issued.password_token);
        }
        // Resolving the oldest token before overflow must not prevent FIFO eviction.
        assert!(store.resolve_token(&tokens[0]).is_some());

        let CredentialToken::Password(overflow) =
            store.issue_credential_tokens(&make_credential(CredentialType::Password, ""), false)
        else {
            panic!("expected password tokens");
        };
        tokens.push(overflow.password_token);

        assert!(store.resolve_token(&tokens[0]).is_none());
        assert!(store
            .resolve_token(tokens.last().expect("last token"))
            .is_some());
        let remaining = tokens
            .iter()
            .filter(|token| store.resolve_token(token).is_some())
            .count();
        assert_eq!(remaining, SensitiveTokenStore::MAX_TOKENS);
    }
}
