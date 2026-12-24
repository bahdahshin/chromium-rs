// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Per track data that the box writers need, after
//! `media/muxers/mp4_muxer_context.cc`.

/// Receives the bytes of finished boxes. The C++ `Muxer::WriteDataCB`.
pub type WriteDataCallback = Box<dyn Fn(&[u8])>;

/// Errors from `Mp4MuxerContext::set_*_track`. The C++ code `CHECK`s these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextError {
    /// The track was already set.
    TrackAlreadySet,
    /// The timescale is zero, which would divide by zero later.
    ZeroTimescale,
}

/// Index and timescale of one track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Track {
    /// Position of the track in the muxer's track list. The track id is this
    /// index plus one.
    pub index: usize,
    /// Units per second for the track's time values.
    pub timescale: u32,
}

/// Holds data that is not part of a box. It is set during box creation or
/// while the boxes are written.
pub struct Mp4MuxerContext {
    video_track: Option<Track>,
    audio_track: Option<Track>,
    write_data_callback: WriteDataCallback,
}

impl Mp4MuxerContext {
    pub fn new(write_data_callback: WriteDataCallback) -> Self {
        Self {
            video_track: None,
            audio_track: None,
            write_data_callback,
        }
    }

    /// Sets the video track. A track is set once, with a non-zero timescale.
    pub fn set_video_track(&mut self, track: Track) -> Result<(), ContextError> {
        if self.video_track.is_some() {
            return Err(ContextError::TrackAlreadySet);
        }
        if track.timescale == 0 {
            return Err(ContextError::ZeroTimescale);
        }
        self.video_track = Some(track);
        Ok(())
    }

    /// Sets the audio track. A track is set once, with a non-zero timescale.
    pub fn set_audio_track(&mut self, track: Track) -> Result<(), ContextError> {
        if self.audio_track.is_some() {
            return Err(ContextError::TrackAlreadySet);
        }
        if track.timescale == 0 {
            return Err(ContextError::ZeroTimescale);
        }
        self.audio_track = Some(track);
        Ok(())
    }

    pub fn video_track(&self) -> Option<Track> {
        self.video_track
    }

    pub fn audio_track(&self) -> Option<Track> {
        self.audio_track
    }

    /// Passes written box bytes to the client.
    pub fn write_data(&self, data: &[u8]) {
        (self.write_data_callback)(data);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn default() {
        let written_data = Rc::new(RefCell::new(Vec::<u8>::new()));
        let sink = Rc::clone(&written_data);
        let mut mp4_context = Mp4MuxerContext::new(Box::new(move |data: &[u8]| {
            sink.borrow_mut().extend_from_slice(data);
        }));

        assert_eq!(mp4_context.video_track(), None);
        assert_eq!(mp4_context.audio_track(), None);

        assert_eq!(
            mp4_context.set_video_track(Track {
                index: 1,
                timescale: 1111
            }),
            Ok(())
        );
        assert_eq!(
            mp4_context.set_audio_track(Track {
                index: 2,
                timescale: 2222
            }),
            Ok(())
        );
        let str1 = "abc";
        mp4_context.write_data(str1.as_bytes());

        let video = mp4_context.video_track();
        let audio = mp4_context.audio_track();
        assert_eq!(video.map(|t| t.index), Some(1));
        assert_eq!(audio.map(|t| t.index), Some(2));
        assert_eq!(video.map(|t| t.timescale), Some(1111));
        assert_eq!(audio.map(|t| t.timescale), Some(2222));
        assert_eq!(written_data.borrow().as_slice(), str1.as_bytes());
    }

    #[test]
    fn track_is_set_once_with_a_timescale() {
        let mut mp4_context = Mp4MuxerContext::new(Box::new(|_: &[u8]| {}));
        assert_eq!(
            mp4_context.set_video_track(Track {
                index: 0,
                timescale: 0
            }),
            Err(ContextError::ZeroTimescale)
        );
        assert_eq!(mp4_context.video_track(), None);
        let track = Track {
            index: 0,
            timescale: 90_000,
        };
        assert_eq!(mp4_context.set_video_track(track), Ok(()));
        assert_eq!(
            mp4_context.set_video_track(track),
            Err(ContextError::TrackAlreadySet)
        );
    }
}
