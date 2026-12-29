// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The colour conversions of libyuv that the codec ports call.
//!
//! libyuv is not ported. The conversions are a trait, which the caller
//! supplies, and the functions of this crate do the rest: they pick the
//! offsets of each rectangle and the order of the strips.
//!
//! Each plane is a slice that starts at the first byte the conversion reads or
//! writes, with the stride between rows. This is the same as the pointer and
//! stride pairs of libyuv.

/// A plane to read from.
#[derive(Clone, Copy, Debug)]
pub struct PlaneRef<'a> {
    pub data: &'a [u8],
    pub stride: usize,
}

/// A plane to write to.
#[derive(Debug)]
pub struct PlaneMut<'a> {
    pub data: &'a mut [u8],
    pub stride: usize,
}

/// Three planes to read from: Y, U and V.
#[derive(Clone, Copy, Debug)]
pub struct YuvRef<'a> {
    pub y: PlaneRef<'a>,
    pub u: PlaneRef<'a>,
    pub v: PlaneRef<'a>,
}

/// Three planes to write to: Y, U and V. For I444 the chroma planes are as
/// large as the luma plane, and for I420 they are half the size in each
/// direction.
#[derive(Debug)]
pub struct I420Mut<'a> {
    pub y: PlaneMut<'a>,
    pub u: PlaneMut<'a>,
    pub v: PlaneMut<'a>,
}

/// The Y plane and the interleaved UV plane of NV12.
#[derive(Debug)]
pub struct Nv12Mut<'a> {
    pub y: PlaneMut<'a>,
    pub uv: PlaneMut<'a>,
}

/// The libyuv calls that the codec ports use. `width` and `height` are the size
/// of the converted image. The return codes of libyuv are not used by the
/// callers and are not returned.
pub trait Libyuv {
    /// `libyuv::ARGBToI420`.
    fn argb_to_i420(&self, src: PlaneRef<'_>, dst: I420Mut<'_>, width: usize, height: usize);

    /// `libyuv::ARGBToI444`.
    fn argb_to_i444(&self, src: PlaneRef<'_>, dst: I420Mut<'_>, width: usize, height: usize);

    /// `libyuv::ARGBToNV12`.
    fn argb_to_nv12(&self, src: PlaneRef<'_>, dst: Nv12Mut<'_>, width: usize, height: usize);

    /// `libyuv::I420ToARGB`.
    fn i420_to_argb(&self, src: YuvRef<'_>, dst: PlaneMut<'_>, width: usize, height: usize);

    /// `libyuv::I420ToABGR`.
    fn i420_to_abgr(&self, src: YuvRef<'_>, dst: PlaneMut<'_>, width: usize, height: usize);

    /// `libyuv::I444ToARGB`.
    fn i444_to_argb(&self, src: YuvRef<'_>, dst: PlaneMut<'_>, width: usize, height: usize);

    /// `libyuv::I444ToABGR`.
    fn i444_to_abgr(&self, src: YuvRef<'_>, dst: PlaneMut<'_>, width: usize, height: usize);
}
