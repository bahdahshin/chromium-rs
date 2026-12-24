// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Box writers of `moof`, `mdat` and `mfra` and their children, after
//! `media/muxers/mp4_fragment_box_writer.cc`.

use chromium_base::time::TimeDelta;

use crate::box_byte_stream::{BoxByteStream, BoxError};
use crate::fourcc::{
    FOURCC_MDAT, FOURCC_MFHD, FOURCC_MFRA, FOURCC_MFRO, FOURCC_MOOF, FOURCC_TFDT, FOURCC_TFHD,
    FOURCC_TFRA, FOURCC_TRAF, FOURCC_TRUN,
};
use crate::mp4_box_writer::{BoxWriterBase, Mp4BoxWriter};
use crate::mp4_muxer_context::{Mp4MuxerContext, Track};
use crate::writable_boxes::{
    fragment_sample_flags, track_fragment_header_flags, track_fragment_run_flags,
    FragmentRandomAccess, MediaData, MovieFragment, MovieFragmentHeader, TrackFragment,
    TrackFragmentDecodeTime, TrackFragmentHeader, TrackFragmentRandomAccess, TrackFragmentRun,
};

/// The sample flags that may be set. Other bits must be zero.
const ALLOWED_SAMPLE_FLAGS: u32 = fragment_sample_flags::SAMPLE_FLAG_IS_NON_SYNC
    | fragment_sample_flags::SAMPLE_FLAG_DEPENDS_YES
    | fragment_sample_flags::SAMPLE_FLAG_DEPENDS_NO;

/// Converts a time to units of `timescale`, truncating.
///
/// This mirrors `ConvertToTimescale` of `media/muxers/mp4_type_conversion.cc`,
/// which is outside this slice. Like the C++ code, the value is a double
/// converted to an integer. Rust's `as` cast saturates where C++ is undefined.
fn convert_to_timescale(time: TimeDelta, timescale: u32) -> u64 {
    (time.in_secs_f64() * f64::from(timescale)) as u64
}

/// Returns an error if `flags` has bits outside the allowed sample flags.
fn validate_sample_flags(flags: u32) -> Result<(), BoxError> {
    if flags & !ALLOWED_SAMPLE_FLAGS != 0 {
        return Err(BoxError::InvalidBox("sample flags use a reserved bit"));
    }
    Ok(())
}

/// True if `track_id` is the id of the video track. The muxer gives track
/// ids as the track index plus one.
fn is_video_track_box(context: &Mp4MuxerContext, track_id: u32) -> bool {
    let Some(video_track) = context.video_track() else {
        return false;
    };
    u64::try_from(video_track.index)
        .ok()
        .and_then(|index| index.checked_add(1))
        == Some(u64::from(track_id))
}

/// Returns the timescale of the track that `track_id` names.
fn track_timescale_for(context: &Mp4MuxerContext, track_id: u32) -> Result<u32, BoxError> {
    let track: Option<Track> = if is_video_track_box(context, track_id) {
        context.video_track()
    } else {
        context.audio_track()
    };
    track
        .map(|t| t.timescale)
        .ok_or(BoxError::MissingTrack("track timescale"))
}

/// Writer of `moof`. Children: `mfhd` and one `traf` per track fragment.
pub struct Mp4MovieFragmentBoxWriter<'a> {
    base: BoxWriterBase<'a>,
}

impl<'a> Mp4MovieFragmentBoxWriter<'a> {
    pub fn new(context: &'a Mp4MuxerContext, box_: &'a MovieFragment) -> Result<Self, BoxError> {
        let mut base = BoxWriterBase::new(context);
        base.add_child_box(Box::new(Mp4MovieFragmentHeaderBoxWriter::new(
            context,
            &box_.header,
        )));
        for fragment in &box_.track_fragments {
            base.add_child_box(Box::new(Mp4TrackFragmentBoxWriter::new(context, fragment)?));
        }
        Ok(Self { base })
    }
}

impl Mp4BoxWriter for Mp4MovieFragmentBoxWriter<'_> {
    fn base(&self) -> &BoxWriterBase<'_> {
        &self.base
    }

    fn write(&self, writer: &mut BoxByteStream) -> Result<(), BoxError> {
        writer.start_box(FOURCC_MOOF);
        self.write_children(writer)?;
        writer.end_box()
    }
}

/// Writer of `mfhd`.
pub struct Mp4MovieFragmentHeaderBoxWriter<'a> {
    base: BoxWriterBase<'a>,
    box_: &'a MovieFragmentHeader,
}

impl<'a> Mp4MovieFragmentHeaderBoxWriter<'a> {
    pub fn new(context: &'a Mp4MuxerContext, box_: &'a MovieFragmentHeader) -> Self {
        Self {
            base: BoxWriterBase::new(context),
            box_,
        }
    }
}

impl Mp4BoxWriter for Mp4MovieFragmentHeaderBoxWriter<'_> {
    fn base(&self) -> &BoxWriterBase<'_> {
        &self.base
    }

    fn write(&self, writer: &mut BoxByteStream) -> Result<(), BoxError> {
        writer.start_full_box(FOURCC_MFHD, 0, 0);
        writer.write_u32(self.box_.sequence_number);
        writer.end_box()
    }
}

/// Writer of `traf`. Children: `tfhd`, `tfdt` and `trun`.
pub struct Mp4TrackFragmentBoxWriter<'a> {
    base: BoxWriterBase<'a>,
}

impl<'a> Mp4TrackFragmentBoxWriter<'a> {
    pub fn new(context: &'a Mp4MuxerContext, box_: &'a TrackFragment) -> Result<Self, BoxError> {
        let mut base = BoxWriterBase::new(context);
        base.add_child_box(Box::new(Mp4TrackFragmentHeaderBoxWriter::new(
            context,
            &box_.header,
        )));
        base.add_child_box(Box::new(Mp4TrackFragmentDecodeTimeBoxWriter::new(
            context,
            &box_.decode_time,
        )));
        base.add_child_box(Box::new(Mp4TrackFragmentRunBoxWriter::new(
            context, &box_.run,
        )));
        Ok(Self { base })
    }
}

impl Mp4BoxWriter for Mp4TrackFragmentBoxWriter<'_> {
    fn base(&self) -> &BoxWriterBase<'_> {
        &self.base
    }

    fn write(&self, writer: &mut BoxByteStream) -> Result<(), BoxError> {
        writer.start_box(FOURCC_TRAF);
        self.write_children(writer)?;
        writer.end_box()
    }
}

/// Writer of `tfhd`.
pub struct Mp4TrackFragmentHeaderBoxWriter<'a> {
    base: BoxWriterBase<'a>,
    box_: &'a TrackFragmentHeader,
}

impl<'a> Mp4TrackFragmentHeaderBoxWriter<'a> {
    pub fn new(context: &'a Mp4MuxerContext, box_: &'a TrackFragmentHeader) -> Self {
        Self {
            base: BoxWriterBase::new(context),
            box_,
        }
    }
}

impl Mp4BoxWriter for Mp4TrackFragmentHeaderBoxWriter<'_> {
    fn base(&self) -> &BoxWriterBase<'_> {
        &self.base
    }

    fn write(&self, writer: &mut BoxByteStream) -> Result<(), BoxError> {
        let flags = self.box_.flags;
        writer.start_full_box(FOURCC_TFHD, flags, 0);
        writer.write_u32(self.box_.track_id);
        if flags & track_fragment_header_flags::DEFAULT_BASE_IS_MOOF == 0 {
            return Err(BoxError::InvalidBox("tfhd needs default-base-is-moof"));
        }
        // The writer never sets this flag. The C++ code calls NOTREACHED here.
        if flags & track_fragment_header_flags::SAMPLE_DESCRIPTION_INDEX_PRESENT != 0 {
            return Err(BoxError::InvalidBox(
                "tfhd sample description index is not supported",
            ));
        }
        if flags & track_fragment_header_flags::DEFAULT_SAMPLE_DURATION_PRESENT != 0 {
            // Truncates to 32 bits, as the C++ implicit conversion does.
            writer.write_u32(self.box_.default_sample_duration.in_millis() as u32);
        }
        if flags & track_fragment_header_flags::DEFAULT_SAMPLE_SIZE_PRESENT != 0 {
            writer.write_u32(self.box_.default_sample_size);
        }
        if flags & track_fragment_header_flags::DEFAULT_SAMPLE_FLAGS_PRESENT != 0 {
            validate_sample_flags(self.box_.default_sample_flags)?;
            writer.write_u32(self.box_.default_sample_flags);
        }
        writer.end_box()
    }
}

/// Writer of `tfdt`.
pub struct Mp4TrackFragmentDecodeTimeBoxWriter<'a> {
    base: BoxWriterBase<'a>,
    box_: &'a TrackFragmentDecodeTime,
}

impl<'a> Mp4TrackFragmentDecodeTimeBoxWriter<'a> {
    pub fn new(context: &'a Mp4MuxerContext, box_: &'a TrackFragmentDecodeTime) -> Self {
        Self {
            base: BoxWriterBase::new(context),
            box_,
        }
    }
}

impl Mp4BoxWriter for Mp4TrackFragmentDecodeTimeBoxWriter<'_> {
    fn base(&self) -> &BoxWriterBase<'_> {
        &self.base
    }

    fn write(&self, writer: &mut BoxByteStream) -> Result<(), BoxError> {
        writer.start_full_box(FOURCC_TFDT, 0, 1);
        let timescale = track_timescale_for(self.base.context(), self.box_.track_id)?;
        writer.write_u64(convert_to_timescale(
            self.box_.base_media_decode_time,
            timescale,
        ));
        writer.end_box()
    }
}

/// Writer of `trun`.
pub struct Mp4TrackFragmentRunBoxWriter<'a> {
    base: BoxWriterBase<'a>,
    box_: &'a TrackFragmentRun,
}

impl<'a> Mp4TrackFragmentRunBoxWriter<'a> {
    pub fn new(context: &'a Mp4MuxerContext, box_: &'a TrackFragmentRun) -> Self {
        Self {
            base: BoxWriterBase::new(context),
            box_,
        }
    }
}

impl Mp4BoxWriter for Mp4TrackFragmentRunBoxWriter<'_> {
    fn base(&self) -> &BoxWriterBase<'_> {
        &self.base
    }

    fn write(&self, writer: &mut BoxByteStream) -> Result<(), BoxError> {
        let box_ = self.box_;
        let flags = box_.flags;
        writer.start_full_box(FOURCC_TRUN, flags, 1);
        writer.write_u32(box_.sample_count);

        // `data_offset` is set by the `mdat` writer. The offset is relative to
        // the `moof` box (`movie-fragment relative addressing`).
        if flags & track_fragment_run_flags::DATA_OFFSET_PRESENT == 0 {
            return Err(BoxError::InvalidBox("trun needs a data offset"));
        }
        writer.write_offset_placeholder();

        let timescale = if flags & track_fragment_run_flags::FIRST_SAMPLE_FLAGS_PRESENT != 0 {
            validate_sample_flags(box_.first_sample_flags)?;
            writer.write_u32(box_.first_sample_flags);
            // The first sample flags only exist for the video track.
            self.base
                .context()
                .video_track()
                .ok_or(BoxError::MissingTrack("video track"))?
                .timescale
        } else {
            self.base
                .context()
                .audio_track()
                .ok_or(BoxError::MissingTrack("audio track"))?
                .timescale
        };

        let duration_exists = flags & track_fragment_run_flags::SAMPLE_DURATION_PRESENT != 0;
        let size_exists = flags & track_fragment_run_flags::SAMPLE_SIZE_PRESENT != 0;
        let flags_exist = flags & track_fragment_run_flags::SAMPLE_FLAGS_PRESENT != 0;

        // A fragment, unless it is empty, has one more timestamp than samples.
        // The extra one ends the last sample.
        if duration_exists {
            let expected = if box_.sample_count == 0 {
                0
            } else {
                box_.sample_count as usize + 1
            };
            if box_.sample_timestamps.len() != expected {
                return Err(BoxError::InvalidBox("trun timestamp count"));
            }
        }
        if size_exists && box_.sample_sizes.len() != box_.sample_count as usize {
            return Err(BoxError::InvalidBox("trun size count"));
        }
        if flags_exist && box_.sample_flags.len() != box_.sample_count as usize {
            return Err(BoxError::InvalidBox("trun flag count"));
        }

        for i in 0..box_.sample_count as usize {
            if duration_exists {
                let (Some(start), Some(end)) = (
                    box_.sample_timestamps.get(i),
                    box_.sample_timestamps.get(i + 1),
                ) else {
                    return Err(BoxError::InvalidBox("trun timestamp count"));
                };
                let time_diff: TimeDelta = *end - *start;
                // Truncates to 32 bits, as the C++ static_cast does.
                writer.write_u32(convert_to_timescale(time_diff, timescale) as u32);
            }
            if size_exists {
                let Some(size) = box_.sample_sizes.get(i) else {
                    return Err(BoxError::InvalidBox("trun size count"));
                };
                writer.write_u32(*size);
            }
            if flags_exist {
                let Some(sample_flags) = box_.sample_flags.get(i) else {
                    return Err(BoxError::InvalidBox("trun flag count"));
                };
                writer.write_u32(*sample_flags);
            }
        }
        writer.end_box()
    }
}

/// Writer of `mdat`. Each track's data gets its offset filled in first.
pub struct Mp4MediaDataBoxWriter<'a> {
    base: BoxWriterBase<'a>,
    box_: &'a MediaData,
}

impl<'a> Mp4MediaDataBoxWriter<'a> {
    pub fn new(context: &'a Mp4MuxerContext, box_: &'a MediaData) -> Self {
        Self {
            base: BoxWriterBase::new(context),
            box_,
        }
    }
}

impl Mp4BoxWriter for Mp4MediaDataBoxWriter<'_> {
    fn base(&self) -> &BoxWriterBase<'_> {
        &self.base
    }

    fn write(&self, writer: &mut BoxByteStream) -> Result<(), BoxError> {
        writer.start_box(FOURCC_MDAT);
        for data in &self.box_.track_data {
            // Writes the base data offset into the `trun` entry that was set
            // with a placeholder.
            writer.flush_current_offset()?;
            writer.write_bytes(data);
        }
        writer.end_box()
    }
}

/// Writer of `mfra`. Children: `tfra` for the video track, and `mfro`.
pub struct Mp4FragmentRandomAccessBoxWriter<'a> {
    base: BoxWriterBase<'a>,
}

impl<'a> Mp4FragmentRandomAccessBoxWriter<'a> {
    pub fn new(
        context: &'a Mp4MuxerContext,
        box_: &'a FragmentRandomAccess,
    ) -> Result<Self, BoxError> {
        let mut base = BoxWriterBase::new(context);
        // Only the video track gets a `tfra`, because every audio sample is a
        // sync sample.
        if let Some(video_track) = context.video_track() {
            let tfra = box_
                .tracks
                .get(video_track.index)
                .ok_or(BoxError::MissingTrack("tfra for video track"))?;
            base.add_child_box(Box::new(Mp4TrackFragmentRandomAccessBoxWriter::new(
                context, tfra,
            )));
        }
        base.add_child_box(Box::new(Mp4FragmentRandomAccessOffsetBoxWriter::new(
            context,
        )));
        Ok(Self { base })
    }
}

impl Mp4BoxWriter for Mp4FragmentRandomAccessBoxWriter<'_> {
    fn base(&self) -> &BoxWriterBase<'_> {
        &self.base
    }

    fn write(&self, writer: &mut BoxByteStream) -> Result<(), BoxError> {
        writer.start_box(FOURCC_MFRA);
        self.write_children(writer)?;
        writer.end_box()
    }
}

/// Writer of `tfra`.
pub struct Mp4TrackFragmentRandomAccessBoxWriter<'a> {
    base: BoxWriterBase<'a>,
    box_: &'a TrackFragmentRandomAccess,
}

impl<'a> Mp4TrackFragmentRandomAccessBoxWriter<'a> {
    pub fn new(context: &'a Mp4MuxerContext, box_: &'a TrackFragmentRandomAccess) -> Self {
        Self {
            base: BoxWriterBase::new(context),
            box_,
        }
    }
}

impl Mp4BoxWriter for Mp4TrackFragmentRandomAccessBoxWriter<'_> {
    fn base(&self) -> &BoxWriterBase<'_> {
        &self.base
    }

    fn write(&self, writer: &mut BoxByteStream) -> Result<(), BoxError> {
        writer.start_full_box(FOURCC_TFRA, 0, 1);
        // The sizes of the traf, trun and sample numbers: each is 4 bytes,
        // stored as size minus one, so 0b11 in each 2-bit field.
        const LENGTH_SIZE_OF_ENTRIES: u32 = 0x0000_003F;
        writer.write_u32(self.box_.track_id);
        writer.write_u32(LENGTH_SIZE_OF_ENTRIES);
        // Truncates to 32 bits, as the C++ implicit conversion does.
        writer.write_u32(self.box_.entries.len() as u32);
        for entry in &self.box_.entries {
            // The entry times use the video track's timescale. The C++ code
            // notes that the track's own timescale should be used.
            let timescale = self
                .base
                .context()
                .video_track()
                .ok_or(BoxError::MissingTrack("video track"))?
                .timescale;
            writer.write_u64(convert_to_timescale(entry.time, timescale));
            writer.write_u64(entry.moof_offset);
            writer.write_u32(entry.traf_number);
            writer.write_u32(entry.trun_number);
            writer.write_u32(entry.sample_number);
        }
        writer.end_box()
    }
}

/// Writer of `mfro`. Its value is the size of the whole `mfra` box.
pub struct Mp4FragmentRandomAccessOffsetBoxWriter<'a> {
    base: BoxWriterBase<'a>,
}

impl<'a> Mp4FragmentRandomAccessOffsetBoxWriter<'a> {
    pub fn new(context: &'a Mp4MuxerContext) -> Self {
        Self {
            base: BoxWriterBase::new(context),
        }
    }
}

impl Mp4BoxWriter for Mp4FragmentRandomAccessOffsetBoxWriter<'_> {
    fn base(&self) -> &BoxWriterBase<'_> {
        &self.base
    }

    fn write(&self, writer: &mut BoxByteStream) -> Result<(), BoxError> {
        writer.start_full_box(FOURCC_MFRO, 0, 0);
        // The `mfro` box is the last box of `mfra`, so the `mfra` size is the
        // bytes so far plus this 4 byte size field. Truncates to 32 bits.
        writer.write_u32((writer.size() + 4) as u32);
        writer.end_box()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_flags_reject_reserved_bits() {
        assert_eq!(validate_sample_flags(0), Ok(()));
        assert_eq!(
            validate_sample_flags(fragment_sample_flags::SAMPLE_FLAG_DEPENDS_NO),
            Ok(())
        );
        assert!(validate_sample_flags(0x0000_0002).is_err());
    }
}
