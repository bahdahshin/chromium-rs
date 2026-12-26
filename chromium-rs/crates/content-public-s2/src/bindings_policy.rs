// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/public/common/bindings_policy.h`: the bindings a page may use.

/// `content::BindingsPolicyValue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum BindingsPolicyValue {
    /// `kFirstValue`, which is the same as `kWebUi`.
    kWebUi = 0,
    kMojoWebUi = 1,
    kWebUiHistograms = 2,
    /// `kLastValue`, which is the same as `kSlimWebView`.
    kSlimWebView = 3,
}

impl BindingsPolicyValue {
    /// `kFirstValue`.
    pub const kFirstValue: Self = Self::kWebUi;
    /// `kLastValue`.
    pub const kLastValue: Self = Self::kSlimWebView;

    fn bit(self) -> u32 {
        1 << (self as u32)
    }
}

/// `content::BindingsPolicySet`: a set of `BindingsPolicyValue`, stored as
/// bits, as `base::EnumSet` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub struct BindingsPolicySet(u32);

impl BindingsPolicySet {
    /// An empty set.
    pub const fn new() -> Self {
        Self(0)
    }

    /// `EnumSet::FromRange(first, last)`: the values from `first` to `last`,
    /// both included.
    pub fn from_range(first: BindingsPolicyValue, last: BindingsPolicyValue) -> Self {
        let mut set = Self::new();
        let mut value = first as u8;
        while value <= last as u8 {
            set.put(value_of(value));
            value = match value.checked_add(1) {
                Some(next) => next,
                None => break,
            };
        }
        set
    }

    /// `EnumSet::Put`: adds `value`.
    pub fn put(&mut self, value: BindingsPolicyValue) {
        self.0 |= value.bit();
    }

    /// `EnumSet::Has`: whether `value` is in the set.
    pub fn has(&self, value: BindingsPolicyValue) -> bool {
        self.0 & value.bit() != 0
    }

    /// `EnumSet::Remove`: removes `value`.
    pub fn remove(&mut self, value: BindingsPolicyValue) {
        self.0 &= !value.bit();
    }

    /// `EnumSet::Empty`.
    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }
}

fn value_of(number: u8) -> BindingsPolicyValue {
    match number {
        0 => BindingsPolicyValue::kWebUi,
        1 => BindingsPolicyValue::kMojoWebUi,
        2 => BindingsPolicyValue::kWebUiHistograms,
        _ => BindingsPolicyValue::kSlimWebView,
    }
}

/// `content::kWebUIBindingsPolicySet`: every value of the set.
pub const K_WEB_UI_BINDINGS_POLICY_SET: BindingsPolicySet = BindingsPolicySet(0b1111);
