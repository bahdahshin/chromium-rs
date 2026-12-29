// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Points, sizes, vectors, insets and outsets. Each module is one C++ file.

#[macro_use]
pub mod insets_outsets_base;
#[macro_use]
pub mod insets_outsets_f_base;

pub mod insets;
pub mod insets_f;
pub mod outsets;
pub mod outsets_f;
pub mod point;
pub mod point_conversions;
pub mod point_f;
pub mod size;
pub mod size_f;
pub mod vector2d;
pub mod vector2d_f;

pub use insets::Insets;
pub use insets_f::InsetsF;
pub use outsets::Outsets;
pub use outsets_f::OutsetsF;
pub use point::Point;
pub use point_f::PointF;
pub use size::Size;
pub use size_f::SizeF;
pub use vector2d::Vector2d;
pub use vector2d_f::Vector2dF;
