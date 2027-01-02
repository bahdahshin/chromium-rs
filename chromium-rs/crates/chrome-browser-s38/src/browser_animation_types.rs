// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/animation/browser_animation_types.h`.
//!
//! The header declares three identifier types and the macros that declare and
//! define their values. Rust declares the values as constants, so the
//! `DECLARE_` and `DEFINE_` macros of each kind define the same constant.

use std::rc::Rc;

use ui_base_s3::unique_identifier_type;

// Represents a group of animations, such as "Vertical Tabstrip Animations" or
// "Side Panel Animations".
unique_identifier_type!(pub BrowserAnimationGroup);

// Represents a single motion within an animation group, such as "Expand" or
// "Collapse".
unique_identifier_type!(pub BrowserAnimationMotion);

// Represents one or more animations that happen to a particular visual item,
// such as a UI element's size or opacity.
unique_identifier_type!(pub BrowserAnimationSequence);

/// `BrowserAnimationController`. The class is not in this tree, so its
/// callbacks take any type in its place.
pub type BrowserAnimationCallback<C> = Rc<dyn Fn(&C, BrowserAnimationUpdate)>;

/// `BrowserAnimationUpdate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserAnimationUpdate {
    Started,
    Progressed,
    Ended,
    Canceled,
}

/// `DECLARE_BROWSER_ANIMATION_GROUP` and `DEFINE_BROWSER_ANIMATION_GROUP`: an
/// animation group named after `$name`.
#[macro_export]
macro_rules! browser_animation_group {
    ($vis:vis $name:ident) => {
        $vis const $name: $crate::browser_animation_types::BrowserAnimationGroup = {
            static PROVIDER: ::ui_base_s3::unique_identifier::UniqueIdentifierProvider =
                ::ui_base_s3::unique_identifier::UniqueIdentifierProvider {
                    name: stringify!($name),
                };
            $crate::browser_animation_types::BrowserAnimationGroup::new(&PROVIDER)
        };
    };
}

/// `DECLARE_BROWSER_ANIMATION_MOTION` and `DEFINE_BROWSER_ANIMATION_MOTION`.
#[macro_export]
macro_rules! browser_animation_motion {
    ($vis:vis $name:ident) => {
        $vis const $name: $crate::browser_animation_types::BrowserAnimationMotion = {
            static PROVIDER: ::ui_base_s3::unique_identifier::UniqueIdentifierProvider =
                ::ui_base_s3::unique_identifier::UniqueIdentifierProvider {
                    name: stringify!($name),
                };
            $crate::browser_animation_types::BrowserAnimationMotion::new(&PROVIDER)
        };
    };
}

/// `DECLARE_BROWSER_ANIMATION_SEQUENCE` and `DEFINE_BROWSER_ANIMATION_SEQUENCE`.
#[macro_export]
macro_rules! browser_animation_sequence {
    ($vis:vis $name:ident) => {
        $vis const $name: $crate::browser_animation_types::BrowserAnimationSequence = {
            static PROVIDER: ::ui_base_s3::unique_identifier::UniqueIdentifierProvider =
                ::ui_base_s3::unique_identifier::UniqueIdentifierProvider {
                    name: stringify!($name),
                };
            $crate::browser_animation_types::BrowserAnimationSequence::new(&PROVIDER)
        };
    };
}

/// `DECLARE_CLASS_BROWSER_ANIMATION_GROUP` and `DEFINE_CLASS_BROWSER_ANIMATION_GROUP`.
/// The C++ declares a static member in the class and defines it outside. In Rust
/// the associated constant is declared and defined in one place, inside an
/// `impl` block of the class.
#[macro_export]
macro_rules! browser_animation_group_in_class {
    ($vis:vis $name:ident) => {
        $vis const $name: $crate::browser_animation_types::BrowserAnimationGroup = {
            static PROVIDER: ::ui_base_s3::unique_identifier::UniqueIdentifierProvider =
                ::ui_base_s3::unique_identifier::UniqueIdentifierProvider {
                    name: stringify!($name),
                };
            $crate::browser_animation_types::BrowserAnimationGroup::new(&PROVIDER)
        };
    };
}

/// `DECLARE_CLASS_BROWSER_ANIMATION_MOTION` and `DEFINE_CLASS_BROWSER_ANIMATION_MOTION`.
/// See [`browser_animation_group_in_class!`].
#[macro_export]
macro_rules! browser_animation_motion_in_class {
    ($vis:vis $name:ident) => {
        $vis const $name: $crate::browser_animation_types::BrowserAnimationMotion = {
            static PROVIDER: ::ui_base_s3::unique_identifier::UniqueIdentifierProvider =
                ::ui_base_s3::unique_identifier::UniqueIdentifierProvider {
                    name: stringify!($name),
                };
            $crate::browser_animation_types::BrowserAnimationMotion::new(&PROVIDER)
        };
    };
}

/// `DECLARE_CLASS_BROWSER_ANIMATION_SEQUENCE` and `DEFINE_CLASS_BROWSER_ANIMATION_SEQUENCE`.
/// See [`browser_animation_group_in_class!`].
#[macro_export]
macro_rules! browser_animation_sequence_in_class {
    ($vis:vis $name:ident) => {
        $vis const $name: $crate::browser_animation_types::BrowserAnimationSequence = {
            static PROVIDER: ::ui_base_s3::unique_identifier::UniqueIdentifierProvider =
                ::ui_base_s3::unique_identifier::UniqueIdentifierProvider {
                    name: stringify!($name),
                };
            $crate::browser_animation_types::BrowserAnimationSequence::new(&PROVIDER)
        };
    };
}
