// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/mask_filter_info_mojom_traits.h` and `.cc`: the struct
//! conversion of `gfx::MaskFilterInfo`.

use crate::mask_filter_info::MaskFilterInfo;
use chromium_mojom::ui::gfx::mojom::mask_filter_info as mojom;
use ui_gfx_s4::geometry::rrect_f::RRectF;
use ui_gfx_s8::linear_gradient::LinearGradient;
use ui_gfx_s8::rrect_f_mojom_traits::read_rrect_f;
use ui_gfx_s9::linear_gradient_mojom_traits::read_linear_gradient;

/// `StructTraits<MaskFilterInfoDataView, MaskFilterInfo>::rounded_corner_bounds`.
pub fn mask_filter_info_rounded_corner_bounds(info: &MaskFilterInfo) -> &RRectF {
    info.rounded_corner_bounds()
}

/// `StructTraits<MaskFilterInfoDataView, MaskFilterInfo>::gradient_mask`.
pub fn mask_filter_info_gradient_mask(info: &MaskFilterInfo) -> Option<&LinearGradient> {
    info.gradient_mask()
}

/// `StructTraits<MaskFilterInfoDataView, MaskFilterInfo>::clip_id`.
pub fn mask_filter_info_clip_id(info: &MaskFilterInfo) -> Option<i32> {
    info.clip_id()
}

/// `StructTraits<MaskFilterInfoDataView, MaskFilterInfo>::Read`.
///
/// The rounded corner bounds must read. A gradient that is present must read
/// too. The gradient is kept only when it is not empty, as in C++.
pub fn read_mask_filter_info(data: &mojom::MaskFilterInfo) -> Option<MaskFilterInfo> {
    let bounds = read_rrect_f(&data.rounded_corner_bounds)?;
    let gradient_mask = match &data.gradient_mask {
        Some(gradient) => Some(read_linear_gradient(gradient)?),
        None => None,
    };
    let mut out = match gradient_mask {
        Some(gradient) if !gradient.is_empty() => MaskFilterInfo::with_gradient(bounds, gradient),
        _ => MaskFilterInfo::new(bounds),
    };
    if let Some(clip_id) = data.clip_id {
        out.set_clip_id(clip_id);
    }
    Some(out)
}
