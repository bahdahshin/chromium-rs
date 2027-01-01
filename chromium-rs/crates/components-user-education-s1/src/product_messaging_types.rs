// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/product_messaging/product_messaging_types.{h,cc}`.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt;
use std::rc::Rc;

pub use ui_base_s3::unique_identifier::UniqueIdentifier;

/// `user_education::internal`.
pub mod internal {
    ui_base_s3::unique_identifier_type!(
        /// Opaque ID for required messages. Do not use directly.
        pub ProductMessageUniqueId
    );

    /// `kProductMessageUniqueIdSuffix`.
    pub const PRODUCT_MESSAGE_UNIQUE_ID_SUFFIX: &str = "UniqueId";
}

/// `ProductMessageType`: all known product message types, in general order of
/// priority from lowest to highest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProductMessageType {
    /// This value is only for filtering and must be first on the list.
    #[default]
    None,
    LowPriorityForTesting,
    AnchoredMessage,
    LowPriorityIph,
    HighPriorityIph,
    LegalOrComplianceNotice,
    HighPriorityForTesting,
}

impl ProductMessageType {
    /// `ProductMessageType::kMinValue`.
    pub const MIN_VALUE: Self = Self::None;
    /// `ProductMessageType::kMaxValue`.
    pub const MAX_VALUE: Self = Self::HighPriorityForTesting;
}

/// `ProductMessageTypeSet`.
pub type ProductMessageTypeSet = BTreeSet<ProductMessageType>;

/// `ProductMessageKey`: uniquely identifies a message and defines its type.
/// Declare keys with [`declare_product_message_key!`](crate::declare_product_message_key).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ProductMessageKey {
    id: internal::ProductMessageUniqueId,
    message_type: ProductMessageType,
}

impl ProductMessageKey {
    /// `consteval ProductMessageKey(id, type)`.
    pub const fn new(
        id: internal::ProductMessageUniqueId,
        message_type: ProductMessageType,
    ) -> Self {
        Self { id, message_type }
    }

    /// `explicit operator bool`: whether the identifier is set.
    pub fn is_set(&self) -> bool {
        self.id.is_set()
    }

    /// `ProductMessageKey::id()`.
    pub fn id(&self) -> internal::ProductMessageUniqueId {
        self.id
    }

    /// `ProductMessageKey::type()`.
    pub fn message_type(&self) -> ProductMessageType {
        self.message_type
    }

    /// `ProductMessageKey::GetName()`: the name of the identifier without its
    /// `UniqueId` suffix, or an empty string for a null key.
    ///
    /// # Panics
    ///
    /// Panics if the identifier's name does not end with the suffix, as the
    /// `CHECK` in C++ does. Declared identifiers always have the suffix.
    pub fn get_name(&self) -> String {
        let name = self.id.get_name();
        if name.is_empty() {
            return name;
        }
        let Some(stripped) = name.strip_suffix(internal::PRODUCT_MESSAGE_UNIQUE_ID_SUFFIX) else {
            panic!("product message identifier {name} does not end with the UniqueId suffix");
        };
        stripped.to_string()
    }
}

impl PartialOrd for ProductMessageKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ProductMessageKey {
    /// `ProductMessageKey::operator<`: orders by identifier. Two keys with the
    /// same identifier must have the same type (a `DCHECK` in C++).
    fn cmp(&self, other: &Self) -> Ordering {
        debug_assert!(
            self.id != other.id || self.message_type == other.message_type,
            "Found two product message keys with same id but different types."
        );
        self.id.cmp(&other.id)
    }
}

impl fmt::Display for ProductMessageKey {
    /// `ProductMessageKey::ToString()`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let type_name = match self.message_type {
            ProductMessageType::None => "[none]",
            ProductMessageType::LowPriorityForTesting => "LowPriorityForTesting",
            ProductMessageType::AnchoredMessage => "AnchoredMessage",
            ProductMessageType::LowPriorityIph => "LowPriorityIph",
            ProductMessageType::HighPriorityIph => "HighPriorityIph",
            ProductMessageType::LegalOrComplianceNotice => "LegalOrComplianceNotice",
            ProductMessageType::HighPriorityForTesting => "HighPriorityForTesting",
        };
        write!(
            f,
            "ProductMessageKey{{ type: {} id: {} }}",
            type_name,
            self.id.get_name()
        )
    }
}

/// `DECLARE_PRODUCT_MESSAGE_KEY(name, type)` with `DEFINE_PRODUCT_MESSAGE_KEY`
/// in one step. `$id` is the identifier (`fooUniqueId` in C++), `$literal` is
/// its name, and `$key` is the key that is used by the code.
#[macro_export]
macro_rules! declare_product_message_key {
    ($vis:vis $id:ident, $key:ident, $literal:literal, $message_type:expr) => {
        ::ui_base_s3::unique_identifier_value!(
            $vis $crate::product_messaging_types::internal::ProductMessageUniqueId,
            $id,
            $literal
        );
        $vis const $key: $crate::product_messaging_types::ProductMessageKey =
            $crate::product_messaging_types::ProductMessageKey::new($id, $message_type);
    };
}

/// `ProductMessageStatus`: the status of a message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProductMessageStatus {
    /// The message is not in the system. It has not been requested, it was
    /// blocked, or it was made eligible or shown and then released.
    #[default]
    None,
    /// The message is waiting for eligibility.
    Waiting,
    /// The message has permission to show, but has not yet been shown.
    Ready,
    /// The message is showing, as per `ProductMessagingHandle::SetShown()`.
    Showing,
}

impl ProductMessageStatus {
    /// `ProductMessageStatus::kMinValue`.
    pub const MIN_VALUE: Self = Self::None;
    /// `ProductMessageStatus::kMaxValue`.
    pub const MAX_VALUE: Self = Self::Showing;
}

/// `ProductMessageStatusSet`.
pub type ProductMessageStatusSet = BTreeSet<ProductMessageStatus>;

/// `ProductMessageStatusCallback`: a repeating callback, as a shared closure.
pub type ProductMessageStatusCallback = Rc<dyn Fn(ProductMessageKey, ProductMessageStatus)>;

#[cfg(test)]
mod tests {
    use super::*;

    crate::declare_product_message_key!(
        TEST_ANCHORED_UNIQUE_ID,
        TEST_ANCHORED,
        "TestAnchoredUniqueId",
        ProductMessageType::AnchoredMessage
    );

    crate::declare_product_message_key!(
        TEST_HIGH_UNIQUE_ID,
        TEST_HIGH,
        "TestHighUniqueId",
        ProductMessageType::HighPriorityIph
    );

    #[test]
    fn type_order_and_bounds() {
        assert_eq!(ProductMessageType::MIN_VALUE, ProductMessageType::None);
        assert_eq!(
            ProductMessageType::MAX_VALUE,
            ProductMessageType::HighPriorityForTesting
        );
        assert!(ProductMessageType::LowPriorityIph < ProductMessageType::HighPriorityIph);
        assert_eq!(ProductMessageStatus::MIN_VALUE, ProductMessageStatus::None);
        assert_eq!(
            ProductMessageStatus::MAX_VALUE,
            ProductMessageStatus::Showing
        );
    }

    #[test]
    fn default_key_is_null_with_no_type() {
        let key = ProductMessageKey::default();
        assert!(!key.is_set());
        assert_eq!(key.message_type(), ProductMessageType::None);
        assert_eq!(key.get_name(), "");
        assert_eq!(key.to_string(), "ProductMessageKey{ type: [none] id:  }");
    }

    #[test]
    fn declared_key_has_name_and_type() {
        assert!(TEST_ANCHORED.is_set());
        assert_eq!(TEST_ANCHORED.get_name(), "TestAnchored");
        assert_eq!(
            TEST_ANCHORED.message_type(),
            ProductMessageType::AnchoredMessage
        );
        assert_eq!(
            TEST_ANCHORED.to_string(),
            "ProductMessageKey{ type: AnchoredMessage id: TestAnchoredUniqueId }"
        );
    }

    #[test]
    fn keys_order_by_identifier() {
        let mut keys = BTreeSet::new();
        keys.insert(TEST_HIGH);
        keys.insert(TEST_ANCHORED);
        keys.insert(TEST_ANCHORED);
        assert_eq!(keys.len(), 2);
        assert_ne!(TEST_ANCHORED, TEST_HIGH);
        assert_eq!(TEST_ANCHORED.cmp(&TEST_ANCHORED), Ordering::Equal);
    }

    #[test]
    fn name_without_suffix_is_a_violated_check() {
        static NO_SUFFIX: ui_base_s3::unique_identifier::UniqueIdentifierProvider =
            ui_base_s3::unique_identifier::UniqueIdentifierProvider {
                name: "NoSuffixHere",
            };
        let id = internal::ProductMessageUniqueId::new(&NO_SUFFIX);
        let key = ProductMessageKey::new(id, ProductMessageType::LowPriorityIph);
        let result = std::panic::catch_unwind(|| key.get_name());
        assert!(result.is_err());
    }
}
