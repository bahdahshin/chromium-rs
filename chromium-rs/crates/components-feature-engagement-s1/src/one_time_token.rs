// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `OneTimeToken`, from `components/one_time_tokens/core/browser/one_time_token.h`
//! and `.cc`.
//!
//! The value and the sender address are bytes, not text: the C++ `std::string`
//! can hold any bytes, and these come from SMS and email.

use chromium_base::time::{Time, TimeTicks};

use crate::one_time_token_type::OneTimeTokenType;

/// `OneTimeToken`: a one-time token, such as a code from an SMS or an email.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OneTimeToken {
    token_type: OneTimeTokenType,
    value: Vec<u8>,
    on_device_arrival_time: TimeTicks,
    // The sender of the OTP email. Only set for Gmail OTPs.
    sender_address: Option<Vec<u8>>,
    // The time the OTP email was received on the server. Only set for Gmail
    // OTPs. It is server time, so only compare it with other values of this
    // field, and do not use it to measure time on the device.
    email_received_timestamp: Option<Time>,
}

impl OneTimeToken {
    /// The shortest length of a potential OTP.
    pub const MIN_OTP_LENGTH: usize = 4;
    /// The longest length of a potential OTP.
    pub const MAX_OTP_LENGTH: usize = 6;

    /// `OneTimeToken::IsPotentialOtp()`: whether `value` has the form of an OTP,
    /// which is only ASCII digits, with a length from [`Self::MIN_OTP_LENGTH`] to
    /// [`Self::MAX_OTP_LENGTH`]. The length counts UTF-16 code units, as in C++.
    pub fn is_potential_otp(value: &[u16]) -> bool {
        (Self::MIN_OTP_LENGTH..=Self::MAX_OTP_LENGTH).contains(&value.len())
            && value
                .iter()
                .all(|&c| (u16::from(b'0')..=u16::from(b'9')).contains(&c))
    }

    /// `OneTimeToken::OneTimeToken()`.
    ///
    /// # Panics
    ///
    /// Panics if a sender address is given for a token that is not a Gmail token,
    /// or if one is missing for a Gmail token, or if an email timestamp is given
    /// for a token that is not a Gmail token. These are CHECKs in the C++ code.
    pub fn new(
        token_type: OneTimeTokenType,
        value: Vec<u8>,
        on_device_arrival_time: TimeTicks,
        sender_address: Option<Vec<u8>>,
        email_received_timestamp: Option<Time>,
    ) -> Self {
        // The sender address should be set if and only if the OTP is an email OTP.
        assert!(sender_address.is_some() == (token_type == OneTimeTokenType::Gmail));
        // The email received timestamp should only be set if the OTP is an email OTP.
        assert!(email_received_timestamp.is_none() || token_type == OneTimeTokenType::Gmail);
        Self {
            token_type,
            value,
            on_device_arrival_time,
            sender_address,
            email_received_timestamp,
        }
    }

    /// `OneTimeToken::type()`.
    pub fn type_(&self) -> OneTimeTokenType {
        self.token_type
    }

    /// `OneTimeToken::value()`.
    pub fn value(&self) -> &[u8] {
        &self.value
    }

    /// `OneTimeToken::on_device_arrival_time()`.
    pub fn on_device_arrival_time(&self) -> TimeTicks {
        self.on_device_arrival_time
    }

    /// `OneTimeToken::sender_address()`. `None` unless the token is a Gmail token.
    pub fn sender_address(&self) -> Option<&[u8]> {
        self.sender_address.as_deref()
    }

    /// `OneTimeToken::email_received_timestamp()`. `None` unless the token is a
    /// Gmail token.
    pub fn email_received_timestamp(&self) -> Option<Time> {
        self.email_received_timestamp
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn sms_otp_constructor() {
        // base::TimeTicks::Now() is replaced by a fixed value.
        let now = TimeTicks::default() + TimeDelta::from_secs(100);
        let token = OneTimeToken::new(OneTimeTokenType::SmsOtp, b"value".to_vec(), now, None, None);
        assert_eq!(token.type_(), OneTimeTokenType::SmsOtp);
        assert_eq!(token.value(), b"value");
        assert_eq!(token.on_device_arrival_time(), now);
        assert_eq!(token.sender_address(), None);
        assert_eq!(token.email_received_timestamp(), None);
    }

    #[test]
    fn gmail_otp_constructor() {
        // base::TimeTicks::Now() and base::Time::Now() are replaced by fixed values.
        let now_ticks = TimeTicks::default() + TimeDelta::from_secs(100);
        let now_time = Time::UNIX_EPOCH + TimeDelta::from_secs(1_700_000_000);
        let token = OneTimeToken::new(
            OneTimeTokenType::Gmail,
            b"value".to_vec(),
            now_ticks,
            Some(b"no_reply@example.com".to_vec()),
            Some(now_time),
        );
        assert_eq!(token.type_(), OneTimeTokenType::Gmail);
        assert_eq!(token.value(), b"value");
        assert_eq!(token.on_device_arrival_time(), now_ticks);
        assert_eq!(token.sender_address(), Some(&b"no_reply@example.com"[..]));
        assert_eq!(token.email_received_timestamp(), Some(now_time));
    }

    #[test]
    #[should_panic]
    fn sms_otp_with_sender_address_panics() {
        let now = TimeTicks::default();
        let _ = OneTimeToken::new(
            OneTimeTokenType::SmsOtp,
            Vec::new(),
            now,
            Some(Vec::new()),
            None,
        );
    }

    #[test]
    #[should_panic]
    fn gmail_otp_without_sender_address_panics() {
        let now = TimeTicks::default();
        let _ = OneTimeToken::new(OneTimeTokenType::Gmail, Vec::new(), now, None, None);
    }

    #[test]
    #[should_panic]
    fn sms_otp_with_email_timestamp_panics() {
        let now = TimeTicks::default();
        let _ = OneTimeToken::new(
            OneTimeTokenType::SmsOtp,
            Vec::new(),
            now,
            None,
            Some(Time::UNIX_EPOCH),
        );
    }

    #[test]
    fn is_potential_otp() {
        assert!(OneTimeToken::is_potential_otp(&utf16("1234")));
        assert!(OneTimeToken::is_potential_otp(&utf16("12345")));
        assert!(OneTimeToken::is_potential_otp(&utf16("123456")));
        assert!(!OneTimeToken::is_potential_otp(&utf16("")));
        assert!(!OneTimeToken::is_potential_otp(&utf16("1")));
        assert!(!OneTimeToken::is_potential_otp(&utf16("12")));
        assert!(!OneTimeToken::is_potential_otp(&utf16("123")));
        assert!(!OneTimeToken::is_potential_otp(&utf16("1234567")));
        assert!(!OneTimeToken::is_potential_otp(&utf16("abcde")));
        assert!(!OneTimeToken::is_potential_otp(&utf16("1234a")));
    }
}
