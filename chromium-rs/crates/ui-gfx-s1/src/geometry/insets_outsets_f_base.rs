// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The shared body of `InsetsF` and `OutsetsF`, with floating point edges.
//!
//! The C++ uses a CRTP template, `InsetsOutsetsFBase<T>`. Here the macro
//! `insets_outsets_f_base!` defines a struct with the given name and its
//! methods.

/// Defines a floating point insets or outsets struct named `$name`, with the
/// methods of the C++ `InsetsOutsetsFBase`. Setters return `&mut Self`, so they
/// chain as in C++.
macro_rules! insets_outsets_f_base {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        pub struct $name {
            top_: f32,
            left_: f32,
            bottom_: f32,
            right_: f32,
        }

        impl $name {
            /// Sets all four edges to `all`.
            pub fn new(all: f32) -> Self {
                Self {
                    top_: all,
                    left_: all,
                    bottom_: all,
                    right_: all,
                }
            }

            pub fn top(&self) -> f32 {
                self.top_
            }

            pub fn left(&self) -> f32 {
                self.left_
            }

            pub fn bottom(&self) -> f32 {
                self.bottom_
            }

            pub fn right(&self) -> f32 {
                self.right_
            }

            /// The sum of the left and right edges.
            pub fn width(&self) -> f32 {
                self.left_ + self.right_
            }

            /// The sum of the top and bottom edges.
            pub fn height(&self) -> f32 {
                self.top_ + self.bottom_
            }

            /// True if both the width and the height are 0.
            pub fn is_empty(&self) -> bool {
                self.width() == 0.0 && self.height() == 0.0
            }

            /// Flips the x and y axes.
            pub fn transpose(&mut self) {
                std::mem::swap(&mut self.top_, &mut self.left_);
                std::mem::swap(&mut self.bottom_, &mut self.right_);
            }

            pub fn set_top(&mut self, top: f32) -> &mut Self {
                self.top_ = top;
                self
            }

            pub fn set_left(&mut self, left: f32) -> &mut Self {
                self.left_ = left;
                self
            }

            pub fn set_bottom(&mut self, bottom: f32) -> &mut Self {
                self.bottom_ = bottom;
                self
            }

            pub fn set_right(&mut self, right: f32) -> &mut Self {
                self.right_ = right;
                self
            }

            /// Builds from top, left, bottom and right edges.
            pub fn tlbr(top: f32, left: f32, bottom: f32, right: f32) -> Self {
                let mut result = Self::default();
                result
                    .set_top(top)
                    .set_left(left)
                    .set_bottom(bottom)
                    .set_right(right);
                result
            }

            /// Builds from vertical and horizontal edges.
            pub fn vh(vertical: f32, horizontal: f32) -> Self {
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

            /// Scales the top and bottom edges by `y_scale`, and the left and
            /// right edges by `x_scale`.
            pub fn scale_xy(&mut self, x_scale: f32, y_scale: f32) {
                self.top_ *= y_scale;
                self.left_ *= x_scale;
                self.bottom_ *= y_scale;
                self.right_ *= x_scale;
            }

            /// Scales every edge by `scale`.
            pub fn scale(&mut self, scale: f32) {
                self.scale_xy(scale, scale);
            }
        }

        impl std::ops::AddAssign for $name {
            fn add_assign(&mut self, other: Self) {
                self.top_ += other.top_;
                self.left_ += other.left_;
                self.bottom_ += other.bottom_;
                self.right_ += other.right_;
            }
        }

        impl std::ops::SubAssign for $name {
            fn sub_assign(&mut self, other: Self) {
                self.top_ -= other.top_;
                self.left_ -= other.left_;
                self.bottom_ -= other.bottom_;
                self.right_ -= other.right_;
            }
        }

        impl std::ops::Neg for $name {
            type Output = Self;

            fn neg(self) -> Self {
                let mut result = Self::default();
                result
                    .set_left(-self.left_)
                    .set_right(-self.right_)
                    .set_top(-self.top_)
                    .set_bottom(-self.bottom_);
                result
            }
        }
    };
}
