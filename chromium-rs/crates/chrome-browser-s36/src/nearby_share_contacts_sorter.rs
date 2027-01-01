// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Sorting of Nearby Share contacts. Port of
//! `chrome/browser/nearby_sharing/contacts/nearby_share_contacts_sorter.{h,cc}`.
//!
//! The C++ sorts `nearby::sharing::proto::ContactRecord` values, which no crate
//! has. The crate takes the fields that the sort reads through the trait
//! `ContactRecord`. The C++ collates with an ICU collator. No crate has one, so
//! the collator is the trait `Collator`, made by a `CollatorProvider`.

use std::cmp::Ordering;

/// One identifier of a contact (`Contact::Identifier`). The C++ oneof cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactIdentifier<'a> {
    AccountName(&'a str),
    PhoneNumber(&'a str),
    ObfuscatedGaia,
    IdentifierNotSet,
}

/// The fields of `ContactRecord` that the sort reads.
pub trait ContactRecord {
    /// `id()`: unique for each contact, and the last resort of the sort.
    fn id(&self) -> &str;
    /// `person_name()`. Empty if the person has no name.
    fn person_name(&self) -> &str;
    /// `identifiers()`, in order.
    fn identifiers(&self) -> Vec<ContactIdentifier<'_>>;
}

/// `UCollationResult` of the comparisons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollationResult {
    Equal,
    Less,
    Greater,
}

/// A locale-based string comparison (`icu::Collator`).
pub trait Collator {
    /// `CompareString16WithCollator` of the two UTF-8 strings.
    fn compare(&self, a: &str, b: &str) -> CollationResult;
}

/// Makes collators for a locale. `None` if there is none, as when the ICU
/// collator could not be created.
pub trait CollatorProvider {
    /// Returns a collator for the locale tag, such as `en-US`.
    fn collator_for_language_tag(&self, locale: &str) -> Option<Box<dyn Collator>>;
}

/// The sorting fields of a contact (`ContactSortingFields`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ContactSortingFields {
    /// Primary sorting key: person name if not empty; otherwise, email.
    person_name_or_email: Option<String>,
    /// Secondary sorting key. It is okay if email is also the primary key.
    email: Option<String>,
    /// Tertiary sorting key.
    phone_number: Option<String>,
    /// Last resort sorting key. Unique for each contact record.
    id: String,
}

fn get_contact_sorting_fields<C: ContactRecord + ?Sized>(contact: &C) -> ContactSortingFields {
    let mut fields = ContactSortingFields {
        id: contact.id().to_owned(),
        ..ContactSortingFields::default()
    };
    for identifier in contact.identifiers() {
        match identifier {
            ContactIdentifier::AccountName(account_name) => {
                if fields.email.is_none() {
                    fields.email = Some(account_name.to_owned());
                }
            }
            ContactIdentifier::PhoneNumber(phone_number) => {
                if fields.phone_number.is_none() {
                    fields.phone_number = Some(phone_number.to_owned());
                }
            }
            ContactIdentifier::ObfuscatedGaia | ContactIdentifier::IdentifierNotSet => {}
        }
    }
    fields.person_name_or_email = if contact.person_name().is_empty() {
        fields.email.clone()
    } else {
        Some(contact.person_name().to_owned())
    };
    fields
}

/// `ContactRecordComparator`: the order of two contacts.
struct ContactRecordComparator {
    collator: Option<Box<dyn Collator>>,
}

impl ContactRecordComparator {
    fn compare_contacts<C: ContactRecord + ?Sized>(&self, c1: &C, c2: &C) -> bool {
        let f1 = get_contact_sorting_fields(c1);
        let f2 = get_contact_sorting_fields(c2);

        match self.collator_compare(&f1.person_name_or_email, &f2.person_name_or_email) {
            CollationResult::Equal => {}
            CollationResult::Less => return true,
            CollationResult::Greater => return false,
        }

        match self.collator_compare(&f1.email, &f2.email) {
            CollationResult::Equal => {}
            CollationResult::Less => return true,
            CollationResult::Greater => return false,
        }

        if f1.phone_number != f2.phone_number {
            let Some(phone1) = &f1.phone_number else {
                return false;
            };
            let Some(phone2) = &f2.phone_number else {
                return true;
            };
            return phone1.as_bytes() < phone2.as_bytes();
        }

        f1.id.as_bytes() < f2.id.as_bytes()
    }

    fn collator_compare(&self, a: &Option<String>, b: &Option<String>) -> CollationResult {
        // Sort populated strings before `None`.
        let (a, b) = match (a, b) {
            (None, None) => return CollationResult::Equal,
            (_, None) => return CollationResult::Less,
            (None, _) => return CollationResult::Greater,
            (Some(a), Some(b)) => (a, b),
        };

        // Sort using a locale-based collator if available.
        if let Some(collator) = &self.collator {
            return collator.compare(a, b);
        }

        // Fall back on standard string comparison.
        match a.as_bytes().cmp(b.as_bytes()) {
            Ordering::Equal => CollationResult::Equal,
            Ordering::Less => CollationResult::Less,
            Ordering::Greater => CollationResult::Greater,
        }
    }
}

/// Sorts `contacts` by the primary name or email, the email, the phone number
/// and the ID. `locale` is a language tag such as `en-US`. If the provider
/// makes no collator for it, the bytes of the strings are compared.
pub fn sort_nearby_share_contact_records<C: ContactRecord>(
    contacts: &mut [C],
    provider: &dyn CollatorProvider,
    locale: &str,
) {
    let comparator = ContactRecordComparator {
        collator: provider.collator_for_language_tag(locale),
    };
    contacts.sort_by(|c1, c2| {
        if comparator.compare_contacts(c1, c2) {
            Ordering::Less
        } else if comparator.compare_contacts(c2, c1) {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });
}

/// Same as `sort_nearby_share_contact_records`, with the locale of the
/// default ICU locale, given as `default_locale`
/// (`base::i18n::GetDefaultIcuLocale()`).
pub fn sort_nearby_share_contact_records_default_locale<C: ContactRecord>(
    contacts: &mut [C],
    provider: &dyn CollatorProvider,
    default_locale: &str,
) {
    sort_nearby_share_contact_records(contacts, provider, default_locale);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, Default, PartialEq)]
    struct Contact {
        id: String,
        person_name: String,
        identifiers: Vec<(Option<&'static str>, Option<&'static str>)>,
    }

    impl ContactRecord for Contact {
        fn id(&self) -> &str {
            &self.id
        }
        fn person_name(&self) -> &str {
            &self.person_name
        }
        fn identifiers(&self) -> Vec<ContactIdentifier<'_>> {
            self.identifiers
                .iter()
                .map(|(account, phone)| match (account, phone) {
                    (Some(account), _) => ContactIdentifier::AccountName(account),
                    (None, Some(phone)) => ContactIdentifier::PhoneNumber(phone),
                    (None, None) => ContactIdentifier::IdentifierNotSet,
                })
                .collect()
        }
    }

    fn contact(
        person_name: &str,
        id: &str,
        identifiers: &[(Option<&'static str>, Option<&'static str>)],
    ) -> Contact {
        Contact {
            id: id.to_owned(),
            person_name: person_name.to_owned(),
            identifiers: identifiers.to_vec(),
        }
    }

    /// A collator that compares the bytes, as a locale collator would do for
    /// ASCII letters of one case.
    struct ByteCollator;

    impl Collator for ByteCollator {
        fn compare(&self, a: &str, b: &str) -> CollationResult {
            match a.to_lowercase().cmp(&b.to_lowercase()) {
                Ordering::Equal => CollationResult::Equal,
                Ordering::Less => CollationResult::Less,
                Ordering::Greater => CollationResult::Greater,
            }
        }
    }

    /// Makes `ByteCollator` for every locale, or none.
    struct Provider {
        has_collator: bool,
    }

    impl CollatorProvider for Provider {
        fn collator_for_language_tag(&self, _locale: &str) -> Option<Box<dyn Collator>> {
            self.has_collator
                .then(|| Box::new(ByteCollator) as Box<dyn Collator>)
        }
    }

    fn names(contacts: &[Contact]) -> Vec<String> {
        contacts
            .iter()
            .map(|c| format!("{}|{}", c.person_name, c.id))
            .collect()
    }

    #[test]
    fn fields_take_the_first_email_and_phone() {
        let c = contact(
            "",
            "7",
            &[
                (Some("a@x"), None),
                (Some("b@x"), None),
                (None, Some("111")),
                (None, Some("222")),
                (None, None),
            ],
        );
        let fields = get_contact_sorting_fields(&c);
        assert_eq!(fields.email.as_deref(), Some("a@x"));
        assert_eq!(fields.phone_number.as_deref(), Some("111"));
        assert_eq!(fields.person_name_or_email.as_deref(), Some("a@x"));
        assert_eq!(fields.id, "7");
    }

    #[test]
    fn sorts_by_name_then_email_then_phone_then_id() {
        let mut contacts = vec![
            contact("", "3", &[(None, Some("222"))]),
            contact("David", "2", &[(Some("z@x"), Some("111"))]),
            contact("David", "1", &[(Some("z@x"), Some("111"))]),
            contact("David", "4", &[(Some("z@x"), Some("222"))]),
            contact("", "5", &[(None, Some("111"))]),
            contact("Alice", "6", &[(Some("y@x"), None)]),
            contact("Alice", "7", &[(Some("x@x"), None)]),
            contact("", "8", &[]),
        ];
        sort_nearby_share_contact_records(
            &mut contacts,
            &Provider {
                has_collator: false,
            },
            "en-US",
        );
        assert_eq!(
            names(&contacts),
            vec!["Alice|7", "Alice|6", "David|1", "David|2", "David|4", "|5", "|3", "|8",]
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn collator_decides_the_order_when_present() {
        let mut contacts = vec![
            contact("b", "1", &[]),
            contact("A", "2", &[]),
            contact("a", "3", &[]),
        ];
        sort_nearby_share_contact_records(&mut contacts, &Provider { has_collator: true }, "en-US");
        // The byte collator compares "A" and "a" as equal, so the phone and ID
        // decide: both have no phone, so the IDs do.
        assert_eq!(names(&contacts), ["A|2", "a|3", "b|1"]);
    }

    #[test]
    fn default_locale_uses_the_given_locale() {
        let mut contacts = vec![contact("Z", "1", &[]), contact("a", "2", &[])];
        sort_nearby_share_contact_records_default_locale(
            &mut contacts,
            &Provider {
                has_collator: false,
            },
            "sv-SE",
        );
        assert_eq!(names(&contacts), ["Z|1", "a|2"]);
    }
}
