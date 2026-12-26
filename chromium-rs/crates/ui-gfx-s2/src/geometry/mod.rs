// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rectangles and the geometry functions that are not in `ui-gfx-s1`. Each
//! module is one C++ file pair, and where the type is in `ui-gfx-s1`, the
//! extra functions are a trait here.

pub mod insets;
pub mod insets_f;
pub mod insets_outsets_base;
pub mod point_f;
pub mod rect;
pub mod rect_conversions;
pub mod rect_f;
pub mod size_f;
pub mod vector2d;
pub mod vector2d_f;

pub use rect::Rect;
pub use rect_f::RectF;
