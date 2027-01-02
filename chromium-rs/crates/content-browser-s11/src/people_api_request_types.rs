// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/people/people_api_request_types.h` and `.cc`.

use chromium_base::value::{Dict, List, Value};

/// `google_apis::people::EmailAddress`: a person's email address.
///
/// The API may silently reject values if the `value` field is not set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmailAddress {
    /// The email address.
    pub value: String,
    /// The type of the email address. The type can be custom or one of the
    /// predefined values of [`EmailAddress::HOME_TYPE`] and the others.
    pub r#type: String,
}

impl EmailAddress {
    /// Predefined value for `type`.
    pub const HOME_TYPE: &'static str = "home";
    /// Predefined value for `type`.
    pub const WORK_TYPE: &'static str = "work";
    /// Predefined value for `type`.
    pub const OTHER_TYPE: &'static str = "other";

    /// `EmailAddress::ToDict() &&`. Consumes the struct.
    pub fn to_dict(self) -> Dict {
        let mut dict = Dict::new();
        if !self.value.is_empty() {
            dict.insert("value".to_string(), Value::String(self.value));
        }
        if !self.r#type.is_empty() {
            dict.insert("type".to_string(), Value::String(self.r#type));
        }
        dict
    }
}

/// `google_apis::people::Name`: a person's name. If the name is a mononym,
/// the family name is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Name {
    /// The family name.
    pub family_name: String,
    /// The given name.
    pub given_name: String,
}

impl Name {
    /// `Name::ToDict() &&`. Consumes the struct.
    pub fn to_dict(self) -> Dict {
        let mut dict = Dict::new();
        if !self.family_name.is_empty() {
            dict.insert("familyName".to_string(), Value::String(self.family_name));
        }
        if !self.given_name.is_empty() {
            dict.insert("givenName".to_string(), Value::String(self.given_name));
        }
        dict
    }
}

/// `google_apis::people::PhoneNumber`: a person's phone number.
///
/// The API may silently reject values if the `value` field is not set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PhoneNumber {
    /// The phone number.
    pub value: String,
    /// The type of the phone number. The type can be custom or one of the
    /// predefined values of the constants of [`PhoneNumber`].
    pub r#type: String,
}

impl PhoneNumber {
    /// Predefined value for `type`.
    pub const HOME_TYPE: &'static str = "home";
    /// Predefined value for `type`.
    pub const WORK_TYPE: &'static str = "work";
    /// Predefined value for `type`.
    pub const MOBILE_TYPE: &'static str = "mobile";
    /// Predefined value for `type`.
    pub const HOME_FAX_TYPE: &'static str = "homeFax";
    /// Predefined value for `type`.
    pub const WORK_FAX_TYPE: &'static str = "workFax";
    /// Predefined value for `type`.
    pub const OTHER_FAX_TYPE: &'static str = "otherFax";
    /// Predefined value for `type`.
    pub const PAGER_TYPE: &'static str = "pager";
    /// Predefined value for `type`.
    pub const WORK_MOBILE_TYPE: &'static str = "workMobile";
    /// Predefined value for `type`.
    pub const WORK_PAGER_TYPE: &'static str = "workPager";
    /// Predefined value for `type`.
    pub const MAIN_TYPE: &'static str = "main";
    /// Predefined value for `type`.
    pub const GOOGLE_VOICE_TYPE: &'static str = "googleVoice";
    /// Predefined value for `type`.
    pub const OTHER_TYPE: &'static str = "other";

    /// `PhoneNumber::ToDict() &&`. Consumes the struct.
    pub fn to_dict(self) -> Dict {
        let mut dict = Dict::new();
        if !self.value.is_empty() {
            dict.insert("value".to_string(), Value::String(self.value));
        }
        if !self.r#type.is_empty() {
            dict.insert("type".to_string(), Value::String(self.r#type));
        }
        dict
    }
}

/// `google_apis::people::Contact`: a contact-based Person sent to mutation
/// endpoints. The singleton fields (name) are not repeated.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contact {
    /// The person's email addresses.
    pub email_addresses: Vec<EmailAddress>,
    /// The person's name. It is serialised into an array under `names`, and
    /// not serialised if it is empty.
    pub name: Name,
    /// The person's phone numbers.
    pub phone_numbers: Vec<PhoneNumber>,
}

impl Contact {
    /// `Contact::ToDict() &&`. Consumes the struct.
    pub fn to_dict(self) -> Dict {
        let mut dict = Dict::new();
        if !self.email_addresses.is_empty() {
            let emails: List = self
                .email_addresses
                .into_iter()
                .map(|email| Value::Dict(email.to_dict()))
                .collect();
            dict.insert("emailAddresses".to_string(), Value::List(emails));
        }
        let name_dict = self.name.to_dict();
        if !name_dict.is_empty() {
            dict.insert(
                "names".to_string(),
                Value::List(vec![Value::Dict(name_dict)]),
            );
        }
        if !self.phone_numbers.is_empty() {
            let phones: List = self
                .phone_numbers
                .into_iter()
                .map(|phone| Value::Dict(phone.to_dict()))
                .collect();
            dict.insert("phoneNumbers".to_string(), Value::List(phones));
        }
        dict
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::JsonOptions;

    /// `base::test::IsJson`: the dictionary that the JSON text describes,
    /// trailing commas allowed.
    fn json(text: &str) -> Dict {
        let options = JsonOptions {
            trailing_commas: true,
            ..JsonOptions::default()
        };
        match Value::from_json_with(text, options) {
            Some(Value::Dict(dict)) => dict,
            other => panic!("not a dictionary: {other:?}"),
        }
    }

    fn email(value: &str, r#type: &str) -> EmailAddress {
        EmailAddress {
            value: value.to_string(),
            r#type: r#type.to_string(),
        }
    }

    fn phone(value: &str, r#type: &str) -> PhoneNumber {
        PhoneNumber {
            value: value.to_string(),
            r#type: r#type.to_string(),
        }
    }

    #[test]
    fn email_with_no_fields_to_dict() {
        assert_eq!(EmailAddress::default().to_dict(), json("{}"));
    }

    #[test]
    fn email_with_only_value_to_dict() {
        let email = EmailAddress {
            value: "afrancois@example.com".to_string(),
            ..EmailAddress::default()
        };
        assert_eq!(
            email.to_dict(),
            json(
                r#"{
                "value": "afrancois@example.com",
              }"#
            )
        );
    }

    #[test]
    fn email_with_multiple_fields_to_dict() {
        assert_eq!(
            email("afrancois@example.com", "home").to_dict(),
            json(
                r#"{
                "value": "afrancois@example.com",
                "type": "home",
              }"#
            )
        );
    }

    #[test]
    fn name_with_no_fields_to_dict() {
        assert_eq!(Name::default().to_dict(), json("{}"));
    }

    #[test]
    fn name_with_family_name_to_dict() {
        let name = Name {
            family_name: "Francois".to_string(),
            ..Name::default()
        };
        assert_eq!(
            name.to_dict(),
            json(
                r#"{
                "familyName": "Francois",
              }"#
            )
        );
    }

    #[test]
    fn name_with_given_name_to_dict() {
        let name = Name {
            given_name: "Andre".to_string(),
            ..Name::default()
        };
        assert_eq!(
            name.to_dict(),
            json(
                r#"{
                "givenName": "Andre",
              }"#
            )
        );
    }

    #[test]
    fn name_with_multiple_fields_to_dict() {
        let name = Name {
            family_name: "Francois".to_string(),
            given_name: "Andre".to_string(),
        };
        assert_eq!(
            name.to_dict(),
            json(
                r#"{
                "familyName": "Francois",
                "givenName": "Andre",
              }"#
            )
        );
    }

    #[test]
    fn phone_with_no_fields_to_dict() {
        assert_eq!(PhoneNumber::default().to_dict(), json("{}"));
    }

    #[test]
    fn phone_with_only_value_to_dict() {
        let phone = PhoneNumber {
            value: "+61400000000".to_string(),
            ..PhoneNumber::default()
        };
        assert_eq!(
            phone.to_dict(),
            json(
                r#"{
                "value": "+61400000000",
              }"#
            )
        );
    }

    #[test]
    fn phone_with_multiple_fields_to_dict() {
        assert_eq!(
            phone("+61400000000", "mobile").to_dict(),
            json(
                r#"{
                "value": "+61400000000",
                "type": "mobile",
              }"#
            )
        );
    }

    #[test]
    fn contact_with_no_fields_to_dict() {
        assert_eq!(Contact::default().to_dict(), json("{}"));
    }

    #[test]
    fn contact_with_one_email_to_dict() {
        let contact = Contact {
            email_addresses: vec![email("afrancois@example.com", "")],
            ..Contact::default()
        };
        assert_eq!(
            contact.to_dict(),
            json(
                r#"{
                "emailAddresses": [
                  {
                    "value": "afrancois@example.com",
                  },
                ],
              }"#
            )
        );
    }

    #[test]
    fn contact_with_multiple_emails_to_dict() {
        let contact = Contact {
            email_addresses: vec![
                email("afrancois@example.com", "home"),
                email("afrancois@work.example.com", "work"),
            ],
            ..Contact::default()
        };
        assert_eq!(
            contact.to_dict(),
            json(
                r#"{
                "emailAddresses": [
                  {
                    "value": "afrancois@example.com",
                    "type": "home",
                  },
                  {
                    "value": "afrancois@work.example.com",
                    "type": "work",
                  },
                ],
              }"#
            )
        );
    }

    #[test]
    fn contact_with_name_to_dict() {
        let contact = Contact {
            name: Name {
                family_name: "Francois".to_string(),
                given_name: "Andre".to_string(),
            },
            ..Contact::default()
        };
        assert_eq!(
            contact.to_dict(),
            json(
                r#"{
                "names": [
                  {
                    "familyName": "Francois",
                    "givenName": "Andre",
                  },
                ],
              }"#
            )
        );
    }

    #[test]
    fn contact_with_one_phone_to_dict() {
        let contact = Contact {
            phone_numbers: vec![phone("+61400000000", "")],
            ..Contact::default()
        };
        assert_eq!(
            contact.to_dict(),
            json(
                r#"{
                "phoneNumbers": [
                  {
                    "value": "+61400000000",
                  },
                ],
              }"#
            )
        );
    }

    #[test]
    fn contact_with_multiple_phones_to_dict() {
        let contact = Contact {
            phone_numbers: vec![
                phone("+61400000000", "mobile"),
                phone("+61390000000", "home"),
            ],
            ..Contact::default()
        };
        assert_eq!(
            contact.to_dict(),
            json(
                r#"{
                "phoneNumbers": [
                  {
                    "value": "+61400000000",
                    "type": "mobile",
                  },
                  {
                    "value": "+61390000000",
                    "type": "home",
                  },
                ],
              }"#
            )
        );
    }

    #[test]
    fn contact_with_multiple_fields_to_dict() {
        let contact = Contact {
            email_addresses: vec![
                email("afrancois@example.com", "home"),
                email("afrancois@work.example.com", "work"),
            ],
            name: Name {
                family_name: "Francois".to_string(),
                given_name: "Andre".to_string(),
            },
            phone_numbers: vec![
                phone("+61400000000", "mobile"),
                phone("+61390000000", "home"),
            ],
        };
        assert_eq!(
            contact.to_dict(),
            json(
                r#"{
                "emailAddresses": [
                  {
                    "value": "afrancois@example.com",
                    "type": "home",
                  },
                  {
                    "value": "afrancois@work.example.com",
                    "type": "work",
                  },
                ],
                "names": [
                  {
                    "familyName": "Francois",
                    "givenName": "Andre",
                  },
                ],
                "phoneNumbers": [
                  {
                    "value": "+61400000000",
                    "type": "mobile",
                  },
                  {
                    "value": "+61390000000",
                    "type": "home",
                  },
                ],
              }"#
            )
        );
    }
}
