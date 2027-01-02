// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/input/overscroll_behavior.h`.

/// The overscroll behaviour of one axis, or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverscrollType {
    /// Same as `Contain`, but also hints that no overscroll affordance should
    /// be triggered.
    None,
    /// Allows the default behaviour of the user agent.
    #[default]
    Auto,
    /// Hints to disable scroll chaining. The user agent may show an
    /// overscroll affordance.
    Contain,
    /// Disables the overscroll affordance but allows scroll chaining.
    Chain,
}

/// The overscroll behaviour of the x and y axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverscrollBehavior {
    pub x: OverscrollType,
    pub y: OverscrollType,
}

impl Default for OverscrollBehavior {
    /// Both axes are `Auto`.
    fn default() -> Self {
        Self {
            x: OverscrollType::Auto,
            y: OverscrollType::Auto,
        }
    }
}

impl OverscrollBehavior {
    /// The same type for both axes.
    pub fn new(kind: OverscrollType) -> Self {
        Self { x: kind, y: kind }
    }

    /// Different types for the two axes.
    pub fn with_axes(x: OverscrollType, y: OverscrollType) -> Self {
        Self { x, y }
    }

    // Helpers for common functionality. Prefer these over direct x/y access.

    pub fn has_x_local_border_effects(&self) -> bool {
        matches!(self.x, OverscrollType::Auto | OverscrollType::Contain)
    }

    pub fn has_y_local_border_effects(&self) -> bool {
        matches!(self.y, OverscrollType::Auto | OverscrollType::Contain)
    }

    pub fn propagates_x_scroll(&self) -> bool {
        matches!(self.x, OverscrollType::Auto | OverscrollType::Chain)
    }

    pub fn propagates_y_scroll(&self) -> bool {
        matches!(self.y, OverscrollType::Auto | OverscrollType::Chain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_auto_on_both_axes() {
        let behavior = OverscrollBehavior::default();
        assert_eq!(OverscrollType::Auto, behavior.x);
        assert_eq!(OverscrollType::Auto, behavior.y);
        assert!(behavior.has_x_local_border_effects());
        assert!(behavior.propagates_y_scroll());
    }

    #[test]
    fn helpers_for_each_type() {
        let none = OverscrollBehavior::new(OverscrollType::None);
        assert!(!none.has_x_local_border_effects());
        assert!(!none.propagates_x_scroll());

        let contain = OverscrollBehavior::new(OverscrollType::Contain);
        assert!(contain.has_y_local_border_effects());
        assert!(!contain.propagates_y_scroll());

        let chain = OverscrollBehavior::new(OverscrollType::Chain);
        assert!(!chain.has_y_local_border_effects());
        assert!(chain.propagates_x_scroll());
    }

    #[test]
    fn axes_are_independent() {
        let mixed = OverscrollBehavior::with_axes(OverscrollType::Contain, OverscrollType::Chain);
        assert!(mixed.has_x_local_border_effects());
        assert!(!mixed.propagates_x_scroll());
        assert!(!mixed.has_y_local_border_effects());
        assert!(mixed.propagates_y_scroll());
    }
}
