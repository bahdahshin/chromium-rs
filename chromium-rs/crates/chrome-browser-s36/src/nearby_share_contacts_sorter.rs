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

    /// One identifier of a test contact.
    #[derive(Clone, Copy, Debug)]
    enum Identifier {
        Account(&'static str),
        Phone(&'static str),
        NotSet,
    }

    /// A contact of the C++ test. `index` is its position in `contacts()`
    /// there, so that the sorted order can be checked by position.
    #[derive(Clone, Debug)]
    struct Contact {
        index: usize,
        id: &'static str,
        person_name: &'static str,
        identifiers: Vec<Identifier>,
    }

    impl ContactRecord for Contact {
        fn id(&self) -> &str {
            self.id
        }
        fn person_name(&self) -> &str {
            self.person_name
        }
        fn identifiers(&self) -> Vec<ContactIdentifier<'_>> {
            self.identifiers
                .iter()
                .map(|identifier| match *identifier {
                    Identifier::Account(account) => ContactIdentifier::AccountName(account),
                    Identifier::Phone(phone) => ContactIdentifier::PhoneNumber(phone),
                    Identifier::NotSet => ContactIdentifier::IdentifierNotSet,
                })
                .collect()
        }
    }

    /// The contacts of `contacts()` in `nearby_share_contacts_sorter_unittest.cc`.
    fn contacts() -> Vec<Contact> {
        use Identifier::{Account, Phone};
        let contact = |index: usize,
                       person_name: &'static str,
                       id: &'static str,
                       identifiers: Vec<Identifier>| Contact {
            index,
            id,
            person_name,
            identifiers,
        };
        vec![
            contact(0, "Claire", "", vec![]),
            contact(1, "Alice", "", vec![Account("y@gmail.com")]),
            contact(2, "Alice", "", vec![Account("x@gmail.com")]),
            contact(3, "", "", vec![Account("bob@gmail.com")]),
            contact(4, "", "", vec![Phone("222-222-2222")]),
            contact(5, "", "", vec![Phone("111-111-1111")]),
            contact(
                6,
                "David",
                "",
                vec![Account("z@gmail.com"), Phone("222-222-2222")],
            ),
            contact(
                7,
                "David",
                "2",
                vec![Account("z@gmail.com"), Phone("111-111-1111")],
            ),
            contact(
                8,
                "David",
                "1",
                vec![Account("z@gmail.com"), Phone("111-111-1111")],
            ),
            contact(9, "中村光", "", vec![]),
            contact(10, "王皓", "", vec![]),
            contact(11, "中村俊輔", "", vec![]),
            contact(12, "丁立人", "", vec![]),
            contact(13, "Á", "", vec![]),
            contact(14, "Ñ", "", vec![]),
            contact(15, "å", "5", vec![]),
            contact(16, "Å", "3", vec![]),
            contact(17, "åz", "4", vec![]),
            contact(18, "Opus", "", vec![]),
        ]
    }

    /// Stands in for the ICU collator of one locale. `order` lists the strings
    /// of the test in the order that ICU gives them in that locale, as the
    /// comments of `nearby_share_contacts_sorter_unittest.cc` show. A string
    /// that is not listed fails the test. The e-mail addresses are only
    /// compared with each other.
    struct RankCollator {
        order: &'static [&'static str],
    }

    impl Collator for RankCollator {
        fn compare(&self, a: &str, b: &str) -> CollationResult {
            let rank = |s: &str| {
                self.order
                    .iter()
                    .position(|listed| *listed == s)
                    .unwrap_or_else(|| panic!("{s:?} is not in the collation order of the test"))
            };
            match rank(a).cmp(&rank(b)) {
                Ordering::Equal => CollationResult::Equal,
                Ordering::Less => CollationResult::Less,
                Ordering::Greater => CollationResult::Greater,
            }
        }
    }

    /// Makes a `RankCollator` for `locale` only. Other locales have no collator.
    struct LocaleProvider {
        locale: &'static str,
        order: &'static [&'static str],
    }

    impl CollatorProvider for LocaleProvider {
        fn collator_for_language_tag(&self, locale: &str) -> Option<Box<dyn Collator>> {
            (locale == self.locale)
                .then(|| Box::new(RankCollator { order: self.order }) as Box<dyn Collator>)
        }
    }

    /// Order of the strings of the test in `en-US`.
    const US_ORDER: &[&str] = &[
        "Á",
        "å",
        "Å",
        "Alice",
        "åz",
        "bob@gmail.com",
        "Claire",
        "David",
        "Ñ",
        "Opus",
        "丁立人",
        "中村俊輔",
        "中村光",
        "王皓",
        "x@gmail.com",
        "y@gmail.com",
        "z@gmail.com",
    ];

    /// Order of the strings of the test in `sv-SE`: `å`, `Å` and `åz` come after
    /// `Z`, as in the Swedish alphabet.
    const SWEDEN_ORDER: &[&str] = &[
        "Á",
        "Alice",
        "bob@gmail.com",
        "Claire",
        "David",
        "Ñ",
        "Opus",
        "å",
        "Å",
        "åz",
        "丁立人",
        "中村俊輔",
        "中村光",
        "王皓",
        "x@gmail.com",
        "y@gmail.com",
        "z@gmail.com",
    ];

    /// Order of the strings of the test in `zh-CN`.
    const CHINA_ORDER: &[&str] = &[
        "丁立人",
        "王皓",
        "中村光",
        "中村俊輔",
        "Á",
        "å",
        "Å",
        "Alice",
        "åz",
        "bob@gmail.com",
        "Claire",
        "David",
        "Ñ",
        "Opus",
        "x@gmail.com",
        "y@gmail.com",
        "z@gmail.com",
    ];

    /// Sorts `contacts()` in several orders and checks the indexes of the
    /// result against `expected`.
    fn verify_sort(expected: &[usize], locale: &'static str, order: &'static [&'static str]) {
        let provider = LocaleProvider { locale, order };
        let base = contacts();
        let mut unsorted_orders = vec![base.iter().rev().cloned().collect::<Vec<_>>()];
        for shift in 0..base.len() {
            let mut rotated = base.clone();
            rotated.rotate_left(shift);
            unsorted_orders.push(rotated);
        }
        for mut unsorted in unsorted_orders {
            sort_nearby_share_contact_records(&mut unsorted, &provider, locale);
            let got: Vec<usize> = unsorted.iter().map(|contact| contact.index).collect();
            assert_eq!(expected, got.as_slice());
        }
    }

    #[test]
    fn us() {
        // Expected ordering, from the C++ test:
        //  Á, å (ID 5), Å (ID 3), Alice x, Alice y, åz (ID 4), bob, Claire,
        //  David (ID 1), David (ID 2), David 222, Ñ, Opus, 丁立人, 中村俊輔,
        //  中村光, 王皓, then the phone numbers 111 and 222.
        verify_sort(
            &[
                13, 15, 16, 2, 1, 17, 3, 0, 8, 7, 6, 14, 18, 12, 11, 9, 10, 5, 4,
            ],
            "en-US",
            US_ORDER,
        );
    }

    #[test]
    fn sweden() {
        verify_sort(
            &[
                13, 2, 1, 3, 0, 8, 7, 6, 14, 18, 15, 16, 17, 12, 11, 9, 10, 5, 4,
            ],
            "sv-SE",
            SWEDEN_ORDER,
        );
    }

    #[test]
    fn china() {
        verify_sort(
            &[
                12, 10, 9, 11, 13, 15, 16, 2, 1, 17, 3, 0, 8, 7, 6, 14, 18, 5, 4,
            ],
            "zh-CN",
            CHINA_ORDER,
        );
    }

    #[test]
    fn fields_take_the_first_email_and_phone() {
        let c = Contact {
            index: 0,
            id: "7",
            person_name: "",
            identifiers: vec![
                Identifier::Account("a@x"),
                Identifier::Account("b@x"),
                Identifier::Phone("111"),
                Identifier::Phone("222"),
                Identifier::NotSet,
            ],
        };
        let fields = get_contact_sorting_fields(&c);
        assert_eq!(fields.email.as_deref(), Some("a@x"));
        assert_eq!(fields.phone_number.as_deref(), Some("111"));
        assert_eq!(fields.person_name_or_email.as_deref(), Some("a@x"));
        assert_eq!(fields.id, "7");
    }

    #[test]
    fn without_a_collator_the_bytes_decide() {
        let provider = LocaleProvider {
            locale: "en-US",
            order: US_ORDER,
        };
        // `sv-SE` has no collator in this provider, so "Z" sorts before "a".
        let mut contacts = vec![
            Contact {
                index: 0,
                id: "1",
                person_name: "a",
                identifiers: vec![],
            },
            Contact {
                index: 1,
                id: "2",
                person_name: "Z",
                identifiers: vec![],
            },
        ];
        sort_nearby_share_contact_records(&mut contacts, &provider, "sv-SE");
        let got: Vec<usize> = contacts.iter().map(|contact| contact.index).collect();
        assert_eq!(vec![1, 0], got);
    }
}
