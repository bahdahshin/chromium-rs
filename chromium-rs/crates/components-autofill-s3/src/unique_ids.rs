// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/unique_ids.h` and `.cc`.
//!
//! The identifiers of forms, fields and frames. A global id is the renderer id
//! of an element together with the token of the frame it is in.
//!
//! The C++ `base::UnguessableToken` can be empty. Here [`TokenType`] keeps an
//! `Option`: `None` is the empty token, which prints as all zeros, like the
//! C++ `ToString()` of an empty token.

use std::fmt;
use std::hash::Hash;
use std::marker::PhantomData;

use chromium_base::token::{SystemRandom, Token, UnguessableToken};

use crate::logging::log_buffer::LogBuffer;

/// Shared implementation of the frame tokens and [`FillId`]: a token that may
/// be empty. `M` only tells the types apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TokenType<M> {
    value: Option<UnguessableToken>,
    marker: PhantomData<M>,
}

impl<M> TokenType<M> {
    /// The empty token, `TokenType()` in C++.
    pub const fn empty() -> Self {
        Self {
            value: None,
            marker: PhantomData,
        }
    }

    /// Wraps a token that is not empty.
    pub fn from_unguessable(token: UnguessableToken) -> Self {
        Self {
            value: Some(token),
            marker: PhantomData,
        }
    }

    /// `is_empty()`.
    pub fn is_empty(&self) -> bool {
        self.value.is_none()
    }

    /// The token, or `None` if this token is empty.
    pub fn value(&self) -> Option<UnguessableToken> {
        self.value
    }

    /// `ToString()`: the token as 32 hexadecimal digits. An empty token gives
    /// all zeros.
    pub fn to_token_string(&self) -> String {
        self.to_string()
    }

    /// `explicit operator bool`: true unless the token is empty.
    pub fn is_set(&self) -> bool {
        !self.is_empty()
    }
}

impl<M> fmt::Display for TokenType<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.value {
            Some(token) => fmt::Display::fmt(&token, f),
            None => fmt::Display::fmt(&Token::default(), f),
        }
    }
}

/// Marker of [`RemoteFrameToken`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RemoteFrameTokenMarker;

/// Marker of [`LocalFrameToken`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalFrameTokenMarker;

/// Marker of [`FillId`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FillIdMarker;

/// The token of a frame in another process.
pub type RemoteFrameToken = TokenType<RemoteFrameTokenMarker>;

/// The token of a frame in this process.
pub type LocalFrameToken = TokenType<LocalFrameTokenMarker>;

/// `std::variant<RemoteFrameToken, LocalFrameToken>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FrameToken {
    Remote(RemoteFrameToken),
    Local(LocalFrameToken),
}

/// `FormRendererId` and `FieldRendererId`: a 64 bit id that the renderer gives
/// an element. Zero is not a valid id.
macro_rules! renderer_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(u64);

        impl $name {
            /// Wraps the number of the renderer.
            pub const fn new(value: u64) -> Self {
                Self(value)
            }

            /// The number of the renderer.
            pub const fn value(self) -> u64 {
                self.0
            }

            /// `explicit operator bool`: true unless the id is zero.
            pub const fn is_set(self) -> bool {
                self.0 != 0
            }
        }

        impl RendererId for $name {
            fn value(&self) -> u64 {
                self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}

renderer_id!(
    /// `FormRendererId`: the renderer id of a form.
    FormRendererId
);
renderer_id!(
    /// `FieldRendererId`: the renderer id of a form field.
    FieldRendererId
);

/// What [`GlobalId`] needs from its renderer id.
pub trait RendererId: Copy {
    /// The number of the renderer id.
    fn value(&self) -> u64;
}

/// `internal::GlobalId<RendererId>`: a renderer id together with the token of
/// its frame. Two ids are equal only if both parts are equal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GlobalId<R> {
    pub frame_token: LocalFrameToken,
    pub renderer_id: R,
}

impl<R: RendererId> GlobalId<R> {
    /// `explicit operator bool`. Only the renderer id is checked, because not
    /// all platforms set the frame token yet.
    pub fn is_set(&self) -> bool {
        self.renderer_id.value() != 0
    }

    /// Writes the id to a log buffer, as `LogBuffer << FormGlobalId`.
    pub fn write_to_log(&self, buffer: &mut LogBuffer) {
        buffer
            .text(&self.frame_token.to_token_string())
            .text("_")
            .number(self.renderer_id.value());
    }
}

impl<R: RendererId + fmt::Display> fmt::Display for GlobalId<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}_{}", self.frame_token, self.renderer_id)
    }
}

/// `FormGlobalId`.
pub type FormGlobalId = GlobalId<FormRendererId>;

/// `FieldGlobalId`.
pub type FieldGlobalId = GlobalId<FieldRendererId>;

/// `FillId`: a token that identifies one fill operation.
pub type FillId = TokenType<FillIdMarker>;

impl FillId {
    /// `FillId::Create()`: a new token that is never empty.
    pub fn create() -> Self {
        Self::from_unguessable(UnguessableToken::create(&SystemRandom))
    }
}

impl FormRendererId {
    /// Writes the id to a log buffer, as `LogBuffer << FormRendererId`.
    pub fn write_to_log(&self, buffer: &mut LogBuffer) {
        buffer.number(self.0);
    }
}

impl FieldRendererId {
    /// Writes the id to a log buffer, as `LogBuffer << FieldRendererId`.
    pub fn write_to_log(&self, buffer: &mut LogBuffer) {
        buffer.number(self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn local_frame(n: u64) -> LocalFrameToken {
        match UnguessableToken::deserialize(1, n) {
            Some(token) => LocalFrameToken::from_unguessable(token),
            None => LocalFrameToken::empty(),
        }
    }

    #[test]
    fn field_global_id_works_with_a_hash_set() {
        let f1 = FieldGlobalId {
            frame_token: local_frame(1),
            renderer_id: FieldRendererId::new(1),
        };
        let f2 = FieldGlobalId {
            frame_token: local_frame(2),
            renderer_id: FieldRendererId::new(2),
        };
        let f3 = FieldGlobalId {
            frame_token: f2.frame_token,
            renderer_id: FieldRendererId::new(f2.renderer_id.value() + 1),
        };
        let mut set = HashSet::new();
        assert!(!set.contains(&f1));
        assert!(!set.contains(&f2));
        assert!(!set.contains(&f3));
        set.insert(f1);
        assert!(set.contains(&f1));
        assert!(!set.contains(&f2));
        assert!(!set.contains(&f3));
        set.insert(f2);
        assert!(set.contains(&f1));
        assert!(set.contains(&f2));
        assert!(!set.contains(&f3));
        set.insert(f3);
        assert!(set.contains(&f1));
        assert!(set.contains(&f2));
        assert!(set.contains(&f3));
    }

    #[test]
    fn form_global_id_works_with_a_hash_set() {
        let f1 = FormGlobalId {
            frame_token: local_frame(1),
            renderer_id: FormRendererId::new(1),
        };
        let f2 = FormGlobalId {
            frame_token: local_frame(2),
            renderer_id: FormRendererId::new(2),
        };
        let f3 = FormGlobalId {
            frame_token: f2.frame_token,
            renderer_id: FormRendererId::new(f2.renderer_id.value() + 1),
        };
        let mut set = HashSet::new();
        assert!(!set.contains(&f1));
        assert!(!set.contains(&f2));
        assert!(!set.contains(&f3));
        set.insert(f1);
        assert!(set.contains(&f1));
        assert!(!set.contains(&f2));
        assert!(!set.contains(&f3));
        set.insert(f2);
        assert!(set.contains(&f1));
        assert!(set.contains(&f2));
        assert!(!set.contains(&f3));
        set.insert(f3);
        assert!(set.contains(&f1));
        assert!(set.contains(&f2));
        assert!(set.contains(&f3));
    }

    #[test]
    fn empty_token_prints_as_zeros_and_is_not_set() {
        let token = LocalFrameToken::empty();
        assert!(token.is_empty());
        assert!(!token.is_set());
        assert_eq!(token.to_token_string(), "00000000000000000000000000000000");
    }

    #[test]
    fn renderer_id_zero_is_not_set() {
        assert!(!FormRendererId::new(0).is_set());
        assert!(FieldRendererId::new(7).is_set());
        let id = FormGlobalId::default();
        assert!(!id.is_set());
    }

    #[test]
    fn global_ids_print_frame_token_and_renderer_id() {
        let id = FieldGlobalId {
            frame_token: local_frame(0xab),
            renderer_id: FieldRendererId::new(42),
        };
        assert_eq!(id.to_string(), "000000000000000100000000000000AB_42");
        assert_eq!(FormRendererId::new(9).to_string(), "9");
    }

    #[test]
    fn fill_ids_are_not_empty() {
        assert!(FillId::create().is_set());
        assert_ne!(FillId::create(), FillId::create());
    }

    #[test]
    fn frame_token_variants_are_distinct() {
        let remote = FrameToken::Remote(RemoteFrameToken::empty());
        let local = FrameToken::Local(LocalFrameToken::empty());
        assert_ne!(remote, local);
    }
}
