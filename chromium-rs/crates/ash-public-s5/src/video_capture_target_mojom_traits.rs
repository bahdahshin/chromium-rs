// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/viz/public/cpp/compositing/video_capture_target_mojom_traits.h`:
//! how a video capture target and its sub target are read from and written to
//! the mojom messages.
//!
//! The generated `DataView` types are not in `chromium-mojom`, so the reads are
//! taken as the traits [`SubTargetDataView`] and [`TargetDataView`]. The logic of
//! the C++ traits is the same.

use components_viz_s2::frame_sink_id::FrameSinkId;
use components_viz_s3::region_capture_bounds::RegionCaptureCropId;
use components_viz_s3::subtree_capture_id::SubtreeCaptureId;
use components_viz_s3::video_capture_target::{VideoCaptureSubTarget, VideoCaptureTarget};

/// `viz::mojom::VideoCaptureSubTargetDataView::Tag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubTargetTag {
    RegionCaptureCropId,
    SubtreeCaptureId,
}

/// The reads of `viz::mojom::VideoCaptureSubTargetDataView`. Each read returns
/// `None` where the C++ returns false.
pub trait SubTargetDataView {
    fn tag(&self) -> SubTargetTag;
    fn read_region_capture_crop_id(&self) -> Option<RegionCaptureCropId>;
    fn read_subtree_capture_id(&self) -> Option<SubtreeCaptureId>;
}

/// The reads of `viz::mojom::VideoCaptureTargetDataView`.
pub trait TargetDataView {
    fn read_sub_target(&self) -> Option<VideoCaptureSubTarget>;
    fn read_frame_sink_id(&self) -> Option<FrameSinkId>;
}

/// `mojo::UnionTraits<viz::mojom::VideoCaptureSubTargetDataView,
/// viz::VideoCaptureSubTarget>`.
pub struct VideoCaptureSubTargetTraits;

impl VideoCaptureSubTargetTraits {
    /// `IsNull`: the entire tab (`std::monostate`) is the null value.
    pub fn is_null(data: &VideoCaptureSubTarget) -> bool {
        matches!(data, VideoCaptureSubTarget::EntireTab)
    }

    /// `SetToNull`.
    pub fn set_to_null(data: &mut VideoCaptureSubTarget) {
        *data = VideoCaptureSubTarget::EntireTab;
    }

    /// `region_capture_crop_id`. `None` where the C++ `std::get` would fail.
    pub fn region_capture_crop_id(data: &VideoCaptureSubTarget) -> Option<&RegionCaptureCropId> {
        match data {
            VideoCaptureSubTarget::Region(crop_id) => Some(crop_id),
            _ => None,
        }
    }

    /// `subtree_capture_id`. `None` where the C++ `std::get` would fail.
    pub fn subtree_capture_id(data: &VideoCaptureSubTarget) -> Option<SubtreeCaptureId> {
        match data {
            VideoCaptureSubTarget::Subtree(capture_id) => Some(*capture_id),
            _ => None,
        }
    }

    /// `GetTag`. The value must hold a crop id or a subtree id, as the C++
    /// `DCHECK` says; for the entire tab `None` is returned.
    pub fn get_tag(data: &VideoCaptureSubTarget) -> Option<SubTargetTag> {
        match data {
            VideoCaptureSubTarget::Region(_) => Some(SubTargetTag::RegionCaptureCropId),
            VideoCaptureSubTarget::Subtree(_) => Some(SubTargetTag::SubtreeCaptureId),
            VideoCaptureSubTarget::EntireTab => None,
        }
    }

    /// `Read`. A zero crop id or an invalid subtree id is rejected.
    pub fn read(data: &dyn SubTargetDataView) -> Option<VideoCaptureSubTarget> {
        match data.tag() {
            SubTargetTag::RegionCaptureCropId => {
                let crop_id = data.read_region_capture_crop_id()?;
                if crop_id.is_zero() {
                    return None;
                }
                Some(VideoCaptureSubTarget::Region(crop_id))
            }
            SubTargetTag::SubtreeCaptureId => {
                let capture_id = data.read_subtree_capture_id()?;
                if !capture_id.is_valid() {
                    return None;
                }
                Some(VideoCaptureSubTarget::Subtree(capture_id))
            }
        }
    }
}

/// `mojo::StructTraits<viz::mojom::VideoCaptureTargetDataView,
/// viz::VideoCaptureTarget>`.
pub struct VideoCaptureTargetTraits;

impl VideoCaptureTargetTraits {
    /// `frame_sink_id`.
    pub fn frame_sink_id(input: &VideoCaptureTarget) -> FrameSinkId {
        input.frame_sink_id
    }

    /// `sub_target`.
    pub fn sub_target(input: &VideoCaptureTarget) -> &VideoCaptureSubTarget {
        &input.sub_target
    }

    /// `Read`. The frame sink id must be valid.
    pub fn read(data: &dyn TargetDataView) -> Option<VideoCaptureTarget> {
        let sub_target = data.read_sub_target()?;
        let frame_sink_id = data.read_frame_sink_id()?;
        if !frame_sink_id.is_valid() {
            return None;
        }
        Some(VideoCaptureTarget {
            frame_sink_id,
            sub_target,
        })
    }
}
