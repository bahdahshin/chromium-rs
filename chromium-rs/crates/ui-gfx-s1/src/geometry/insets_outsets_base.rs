// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The shared body of `Insets` and `Outsets`, with integer edges.
//!
//! The C++ uses a CRTP template, `InsetsOutsetsBase<T>`. Here the macro
//! `insets_outsets_base!` defines a struct with the given name and its methods.

/// Clamps the bottom or right edge so that `top_or_left + bottom_or_right`
/// does not overflow. Returns the clamped value minus `top_or_left`.
pub(crate) fn clamp_bottom_or_right(top_or_left: i32, bottom_or_right: i32) -> i32 {
    top_or_left.saturating_add(bottom_or_right) - top_or_left
}

/// Defines an integer insets or outsets struct named `$name`, with the methods
/// of the C++ `InsetsOutsetsBase`. Setters return `&mut Self`, so they chain as
/// in C++.
macro_rules! insets_outsets_base {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        pub struct $name {
            top_: i32,
            left_: i32,
            bottom_: i32,
            right_: i32,
        }

        impl $name {
            /// Sets all four edges to `all`.
            pub fn new(all: i32) -> Self {
                Self {
                    top_: all,
                    left_: all,
                    bottom_: $crate::geometry::insets_outsets_base::clamp_bottom_or_right(all, all),
                    right_: $crate::geometry::insets_outsets_base::clamp_bottom_or_right(all, all),
                }
            }

            pub fn top(&self) -> i32 {
                self.top_
            }

            pub fn left(&self) -> i32 {
                self.left_
            }

            pub fn bottom(&self) -> i32 {
                self.bottom_
            }

            pub fn right(&self) -> i32 {
                self.right_
            }

            /// The sum of the left and right edges.
            pub fn width(&self) -> i32 {
                self.left_.saturating_add(self.right_)
            }

            /// The sum of the top and bottom edges.
            pub fn height(&self) -> i32 {
                self.top_.saturating_add(self.bottom_)
            }

            /// The width and height as a `Size`.
            pub fn size(&self) -> crate::geometry::size::Size {
                crate::geometry::size::Size::new(self.width(), self.height())
            }

            /// True if both the width and the height are 0.
            pub fn is_empty(&self) -> bool {
                self.width() == 0 && self.height() == 0
            }

            /// Flips the x and y axes.
            pub fn transpose(&mut self) {
                std::mem::swap(&mut self.top_, &mut self.left_);
                std::mem::swap(&mut self.bottom_, &mut self.right_);
            }

            pub fn set_top(&mut self, top: i32) -> &mut Self {
                self.top_ = top;
                self.bottom_ = Self::clamp_bottom_or_right(self.top_, self.bottom_);
                self
            }

            pub fn set_left(&mut self, left: i32) -> &mut Self {
                self.left_ = left;
                self.right_ = Self::clamp_bottom_or_right(self.left_, self.right_);
                self
            }

            pub fn set_bottom(&mut self, bottom: i32) -> &mut Self {
                self.bottom_ = Self::clamp_bottom_or_right(self.top_, bottom);
                self
            }

            pub fn set_right(&mut self, right: i32) -> &mut Self {
                self.right_ = Self::clamp_bottom_or_right(self.left_, right);
                self
            }

            /// Sets the left and right edges. Preferred over the single-edge
            /// setters when setting a pair.
            pub fn set_left_right(&mut self, left: i32, right: i32) -> &mut Self {
                self.left_ = left;
                self.right_ = Self::clamp_bottom_or_right(self.left_, right);
                self
            }

            /// Sets the top and bottom edges. Preferred over the single-edge
            /// setters when setting a pair.
            pub fn set_top_bottom(&mut self, top: i32, bottom: i32) -> &mut Self {
                self.top_ = top;
                self.bottom_ = Self::clamp_bottom_or_right(self.top_, bottom);
                self
            }

            /// Builds from top, left, bottom and right edges.
            pub fn tlbr(top: i32, left: i32, bottom: i32, right: i32) -> Self {
                let mut result = Self::default();
                result.set_top_bottom(top, bottom).set_left_right(left, right);
                result
            }

            /// Builds from vertical and horizontal edges.
            pub fn vh(vertical: i32, horizontal: i32) -> Self {
                Self::tlbr(vertical, horizontal, vertical, horizontal)
            }

            /// Sets each edge to the maximum of itself and the same edge of
            /// `other`.
            pub fn set_to_max(&mut self, other: &Self) {
                self.top_ = self.top_.max(other.top_);
                self.left_ = self.left_.max(other.left_);
                self.bottom_ = self.bottom_.max(other.bottom_);
                self.right_ = self.right_.max(other.right_);
            }

            pub(crate) fn clamp_bottom_or_right(top_or_left: i32, bottom_or_right: i32) -> i32 {
                $crate::geometry::insets_outsets_base::clamp_bottom_or_right(
                    top_or_left,
                    bottom_or_right,
                )
            }
        }

        impl std::ops::AddAssign for $name {
            fn add_assign(&mut self, other: Self) {
                self.top_ = self.top_.saturating_add(other.top_);
                self.left_ = self.left_.saturating_add(other.left_);
                self.bottom_ = Self::clamp_bottom_or_right(
                    self.top_,
                    self.bottom_.saturating_add(other.bottom_),
                );
                self.right_ = Self::clamp_bottom_or_right(
                    self.left_,
                    self.right_.saturating_add(other.right_),
                );
            }
        }

        impl std::ops::SubAssign for $name {
            fn sub_assign(&mut self, other: Self) {
                self.top_ = self.top_.saturating_sub(other.top_);
                self.left_ = self.left_.saturating_sub(other.left_);
                self.bottom_ = Self::clamp_bottom_or_right(
                    self.top_,
                    self.bottom_.saturating_sub(other.bottom_),
                );
                self.right_ = Self::clamp_bottom_or_right(
                    self.left_,
                    self.right_.saturating_sub(other.right_),
                );
            }
        }

        impl std::ops::Neg for $name {
            type Output = Self;

            /// Negates every edge, saturating at the integer limits.
            fn neg(self) -> Self {
                let mut result = Self::default();
                result
                    .set_left_right(self.left_.saturating_neg(), self.right_.saturating_neg())
                    .set_top_bottom(self.top_.saturating_neg(), self.bottom_.saturating_neg());
                result
            }
        }
    };
}
