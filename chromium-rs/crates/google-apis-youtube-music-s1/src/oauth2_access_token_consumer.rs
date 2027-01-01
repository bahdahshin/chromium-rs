// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gaia/oauth2_access_token_consumer.h` and its `.cc`.
//!
//! `OAuth2AccessTokenConsumer::TokenResponse` is [`TokenResponse`], and its
//! nested `Builder` is [`TokenResponseBuilder`]. The consumer is a trait. Its
//! two callbacks have the empty default bodies of the C++ virtual methods.

use chromium_base::time::Time;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

/// `OAuth2AccessTokenConsumer::TokenResponse`: the information in an OAuth2
/// access token.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenResponse {
    /// The OAuth2 access token.
    pub access_token: String,
    /// The OAuth2 refresh token. May be empty.
    pub refresh_token: String,
    /// The date until which `access_token` can be used. It has a built-in
    /// safety margin, so it can be used as it is.
    pub expiration_time: Time,
    /// Extra information about the services that the user is registered for.
    pub id_token: String,
}

impl TokenResponse {
    fn new(
        access_token: &str,
        refresh_token: &str,
        expiration_time: &Time,
        id_token: &str,
    ) -> Self {
        Self {
            access_token: access_token.to_owned(),
            refresh_token: refresh_token.to_owned(),
            expiration_time: *expiration_time,
            id_token: id_token.to_owned(),
        }
    }
}

/// `TokenResponse::Builder`: builds a `TokenResponse` with named steps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenResponseBuilder {
    access_token: String,
    refresh_token: String,
    expiration_time: Time,
    id_token: String,
}

impl TokenResponseBuilder {
    /// `Builder()`: every field is empty, and the time is null.
    pub fn new() -> Self {
        Self::default()
    }

    /// `WithAccessToken`.
    pub fn with_access_token(&mut self, token: &str) -> &mut Self {
        token.clone_into(&mut self.access_token);
        self
    }

    /// `WithRefreshToken`.
    pub fn with_refresh_token(&mut self, token: &str) -> &mut Self {
        token.clone_into(&mut self.refresh_token);
        self
    }

    /// `WithExpirationTime`.
    pub fn with_expiration_time(&mut self, time: &Time) -> &mut Self {
        self.expiration_time = *time;
        self
    }

    /// `WithIdToken`.
    pub fn with_id_token(&mut self, token: &str) -> &mut Self {
        token.clone_into(&mut self.id_token);
        self
    }

    /// `build()`: the response with the values that were set.
    pub fn build(&self) -> TokenResponse {
        TokenResponse::new(
            &self.access_token,
            &self.refresh_token,
            &self.expiration_time,
            &self.id_token,
        )
    }
}

/// `OAuth2AccessTokenConsumer`: receives the result of a token request.
pub trait OAuth2AccessTokenConsumer {
    /// Called with the token when the request succeeds.
    fn on_get_token_success(&mut self, _token_response: &TokenResponse) {}

    /// Called with the error when the request fails.
    fn on_get_token_failure(&mut self, _error: &GoogleServiceAuthError) {}

    /// The name of the consumer. Used for logging only.
    fn get_consumer_name(&self) -> String;
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    struct Consumer {
        name: &'static str,
        successes: Vec<TokenResponse>,
    }

    impl OAuth2AccessTokenConsumer for Consumer {
        fn on_get_token_success(&mut self, token_response: &TokenResponse) {
            self.successes.push(token_response.clone());
        }

        fn get_consumer_name(&self) -> String {
            self.name.to_owned()
        }
    }

    #[test]
    fn builder_sets_every_field() {
        let time = Time::from_origin(TimeDelta::from_micros(1_000));
        let response = TokenResponseBuilder::new()
            .with_access_token("access")
            .with_refresh_token("refresh")
            .with_expiration_time(&time)
            .with_id_token("id")
            .build();
        assert_eq!("access", response.access_token);
        assert_eq!("refresh", response.refresh_token);
        assert_eq!(time, response.expiration_time);
        assert_eq!("id", response.id_token);
    }

    #[test]
    fn default_response_is_empty() {
        let response = TokenResponse::default();
        assert!(response.access_token.is_empty());
        assert!(response.refresh_token.is_empty());
        assert!(response.expiration_time.is_null());
        assert!(response.id_token.is_empty());
        assert_eq!(response, TokenResponseBuilder::new().build());
    }

    #[test]
    fn consumer_receives_success_and_has_a_name() {
        let mut consumer = Consumer {
            name: "test",
            successes: Vec::new(),
        };
        let response = TokenResponseBuilder::new()
            .with_access_token("token")
            .build();
        consumer.on_get_token_success(&response);
        assert_eq!(1, consumer.successes.len());
        assert_eq!("test", consumer.get_consumer_name());
    }
}
