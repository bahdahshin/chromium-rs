// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The address of a Chromoting endpoint and the channel that routes to it.

use crate::signaling_id_util::{
    normalize_signaling_id, split_signaling_id_resource, FTL_RESOURCE_PREFIX,
};

/// Domain of the corp signaling addresses. The value is
/// `kCorpSignalingDomain` in `remoting/signaling/corp_messaging_constants.cc`,
/// which is not part of this slice.
pub const CORP_SIGNALING_DOMAIN: &str = "corp.google.com";

/// The routing channel of a [`SignalingAddress`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Channel {
    #[default]
    Xmpp,
    Ftl,
    Corp,
}

/// Which IQ attribute an address is read from or written to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// The `to` attribute.
    To,
    /// The `from` attribute.
    From,
}

impl Direction {
    /// Name of the IQ attribute for this direction.
    pub fn attribute_name(self) -> &'static str {
        match self {
            Direction::From => "from",
            Direction::To => "to",
        }
    }
}

/// Represents an address of a Chromoting endpoint and its routing channel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignalingAddress {
    /// The `to` or `from` value of an IQ stanza.
    id: String,
    channel: Channel,
    is_system: bool,
}

/// Returns the channel for `address`.
fn get_channel_type(address: &str) -> Channel {
    let mut email = String::new();
    let mut resource = String::new();
    let has_resource = split_signaling_id_resource(address, Some(&mut email), Some(&mut resource));

    // Although a true XMPP JID does not require a 'user' field, every service
    // we interact with does so, so every address passed in is expected to
    // have one. The exception is that SignalingAddress is also used to store
    // an authz token for messaging. For now, a missing '@' means a CORP
    // address.
    let Some((_, domain)) = email.split_once('@') else {
        return Channel::Corp;
    };

    // Corp signaling addresses look like:
    //   <username>@corp.google.com
    //   <UUID>@<UUID_TYPE>.corp.google.com
    if ends_with_ignore_ascii_case(domain, CORP_SIGNALING_DOMAIN) {
        return Channel::Corp;
    }

    if has_resource && resource.starts_with(FTL_RESOURCE_PREFIX) {
        return Channel::Ftl;
    }
    Channel::Xmpp
}

/// Case-insensitive ASCII version of `str::ends_with`, as `base::EndsWith`
/// with `INSENSITIVE_ASCII`.
fn ends_with_ignore_ascii_case(text: &str, suffix: &str) -> bool {
    let text = text.as_bytes();
    let suffix = suffix.as_bytes();
    text.len() >= suffix.len() && text[text.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
}

impl SignalingAddress {
    /// Creates a SignalingAddress from `address`, which is either a valid FTL
    /// ID or an XMPP JID. The C++ constructor DCHECKs that `address` is not
    /// empty. Here an empty input gives an empty CORP address, as a release
    /// build does.
    pub fn from_id(address: &str) -> Self {
        let channel = get_channel_type(address);
        let id = match channel {
            Channel::Xmpp | Channel::Ftl => normalize_signaling_id(address),
            Channel::Corp => address.to_string(),
        };
        Self {
            id,
            channel,
            is_system: false,
        }
    }

    /// Creates a SignalingAddress that represents an FTL endpoint. The FTL
    /// address is not related to the FTL server or client. It only lets the
    /// existing Jingle session logic work with the new messaging service.
    pub fn create_ftl_signaling_address(username: &str, registration_id: &str) -> Self {
        Self::from_id(&format!(
            "{username}/{FTL_RESOURCE_PREFIX}{registration_id}"
        ))
    }

    /// Creates an FTL address for a system sender. Its `id` is used as is.
    pub fn create_ftl_system_address(id: &str) -> Self {
        Self {
            id: id.to_string(),
            channel: Channel::Ftl,
            is_system: true,
        }
    }

    /// Parses the value of the `from` or `to` attribute of an IQ stanza. A
    /// missing attribute must be passed as the empty string. Returns an empty
    /// address for an empty value.
    ///
    /// The C++ function `SignalingAddress::Parse()` reads the attribute from
    /// an XML element. That XML part is not in this crate. The caller reads
    /// the attribute named by [`Direction::attribute_name`].
    pub fn parse(attribute_value: &str) -> Self {
        if attribute_value.is_empty() {
            return Self::default();
        }
        Self::from_id(attribute_value)
    }

    /// Returns the attribute name and value that the C++ `SetInMessage()`
    /// would set on the IQ stanza for this address and `direction`. The
    /// caller writes them. The C++ code DCHECKs that the address is not
    /// empty. Here an empty address gives an empty value, as a release build
    /// does.
    pub fn attribute_for_message(&self, direction: Direction) -> (&'static str, &str) {
        (direction.attribute_name(), &self.id)
    }

    /// Returns `(email, registration_id)` if this is a valid FTL address. The
    /// C++ `GetFtlInfo()` writes its outputs and returns true in that case.
    /// Here `None` is returned, and nothing is written.
    ///
    /// An FTL address whose ID has no resource, or whose resource is shorter
    /// than the FTL prefix, returns `None`. See "Differences" in the crate
    /// documentation.
    pub fn get_ftl_info(&self) -> Option<(String, String)> {
        if self.channel != Channel::Ftl {
            return None;
        }
        let mut email = String::new();
        let mut resource = String::new();
        if !split_signaling_id_resource(&self.id, Some(&mut email), Some(&mut resource)) {
            return None;
        }
        let registration_id = resource.get(FTL_RESOURCE_PREFIX.len()..)?;
        Some((email, registration_id.to_string()))
    }

    /// Returns the sender email of a valid FTL address. The email is not
    /// returned for any other address.
    pub fn get_ftl_sender_email(&self) -> Option<String> {
        self.get_ftl_info().map(|(email, _)| email)
    }

    pub fn channel(&self) -> Channel {
        self.channel
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn is_system(&self) -> bool {
        self.is_system
    }

    pub fn is_empty(&self) -> bool {
        self.id.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KLCS_ADDRESS: &str =
        "user@domain.com/chromoting_lcs_KkMKIDB5NldsZndLalZZamZWVTZlYmhPT1RBa2p2TUl\
GX0lvEKT-HRhwIhB1V3QxYVkwdUptWlc3bnIxKVYHxmgZQ7i7";
    const FTL_REGISTRATION_ID: &str = "f6b43f10-566e-11e9-8647-d663bd873d93";
    const FTL_ADDRESS: &str = "user@domain.com/chromoting_ftl_f6b43f10-566e-11e9-8647-d663bd873d93";

    #[test]
    fn parses_address() {
        // The C++ test parses the `from` and `to` attributes of a whole IQ
        // stanza. Here the attribute values are passed directly.
        let from = SignalingAddress::parse("user@domain.com/chromoting_ftl_sender");
        assert!(!from.is_empty());
        assert_eq!(from.id(), "user@domain.com/chromoting_ftl_sender");
        assert_eq!(from.channel(), Channel::Ftl);

        let to = SignalingAddress::parse("remoting@bot.talk.google.com");
        assert!(!to.is_empty());
        assert_eq!(to.id(), "remoting@bot.talk.google.com");
        assert_eq!(to.channel(), Channel::Xmpp);
    }

    #[test]
    fn parse_empty_signaling_id() {
        // The `from` attribute is present but empty.
        let from = SignalingAddress::parse("");
        assert!(from.is_empty());
    }

    #[test]
    fn parse_missing_signaling_id() {
        // The `from` attribute is missing. Its value is read as "".
        let from = SignalingAddress::parse("");
        assert!(from.is_empty());
    }

    #[test]
    fn set_in_message_to_xmpp() {
        let addr = SignalingAddress::from_id("user@domain.com/chromoting12345");
        assert_eq!(
            addr.attribute_for_message(Direction::To),
            ("to", "user@domain.com/chromoting12345")
        );
    }

    #[test]
    fn set_in_message_to_ftl() {
        let addr = SignalingAddress::from_id(FTL_ADDRESS);
        assert_eq!(
            addr.attribute_for_message(Direction::To),
            ("to", FTL_ADDRESS)
        );
    }

    #[test]
    fn set_in_message_from_xmpp() {
        let addr = SignalingAddress::from_id("user@domain.com/resource");
        assert_eq!(
            addr.attribute_for_message(Direction::From),
            ("from", "user@domain.com/resource")
        );
    }

    #[test]
    fn set_in_message_from_ftl() {
        let addr = SignalingAddress::from_id(FTL_ADDRESS);
        assert_eq!(
            addr.attribute_for_message(Direction::From),
            ("from", FTL_ADDRESS)
        );
    }

    #[test]
    fn creates_ftl_signaling_address() {
        let addr =
            SignalingAddress::create_ftl_signaling_address("user@domain.com", FTL_REGISTRATION_ID);
        assert_eq!(addr.id(), FTL_ADDRESS);

        assert_eq!(
            addr.get_ftl_info(),
            Some((
                "user@domain.com".to_string(),
                FTL_REGISTRATION_ID.to_string()
            ))
        );
    }

    #[test]
    fn get_ftl_info_not_ftl_info() {
        let addr = SignalingAddress::from_id(KLCS_ADDRESS);
        assert_eq!(addr.get_ftl_info(), None);
    }

    #[test]
    fn corp_address() {
        let token = "this_is_a_corp_token_without_at_or_slash";
        let addr = SignalingAddress::from_id(token);
        assert_eq!(addr.channel(), Channel::Corp);
        assert_eq!(addr.id(), token);

        let user_with_resource = "user@corp.google.com/some-uuid-resource";
        let addr1 = SignalingAddress::from_id(user_with_resource);
        assert_eq!(addr1.channel(), Channel::Corp);
        assert_eq!(addr1.id(), user_with_resource);

        let service_without_resource = "some-uuid@type.corp.google.com";
        let addr2 = SignalingAddress::from_id(service_without_resource);
        assert_eq!(addr2.channel(), Channel::Corp);
        assert_eq!(addr2.id(), service_without_resource);

        let service_with_resource = "some-uuid@type.corp.google.com/some-resource";
        let addr3 = SignalingAddress::from_id(service_with_resource);
        assert_eq!(addr3.channel(), Channel::Corp);
        assert_eq!(addr3.id(), service_with_resource);
    }

    #[test]
    fn jid_without_resource_is_xmpp() {
        let jid = "user@domain.com";
        let addr = SignalingAddress::from_id(jid);
        assert_eq!(addr.channel(), Channel::Xmpp);
        assert_eq!(addr.id(), jid);
    }

    #[test]
    fn creates_ftl_system_address() {
        let system_sender_id = "chromoting-backend-service";
        let addr = SignalingAddress::create_ftl_system_address(system_sender_id);
        assert_eq!(addr.channel(), Channel::Ftl);
        assert!(addr.is_system());
        assert_eq!(addr.id(), system_sender_id);
    }

    #[test]
    fn corp_domain_match_ignores_case() {
        let addr = SignalingAddress::from_id("user@CORP.Google.COM");
        assert_eq!(addr.channel(), Channel::Corp);
    }

    #[test]
    fn system_ftl_address_without_resource_is_not_ftl_info() {
        // Returns None here. See "Differences" in the crate documentation.
        let addr = SignalingAddress::create_ftl_system_address("chromoting-backend-service");
        assert_eq!(addr.get_ftl_info(), None);
        assert_eq!(addr.get_ftl_sender_email(), None);
    }
}
