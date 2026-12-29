// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/codec/vector_wstream.{h,cc}`: a stream that appends to a
//! byte vector.

use crate::skia::SkWStream;

/// `gfx::VectorWStream`: writes into a vector that the caller owns.
pub struct VectorWStream<'a> {
    // The C++ class does not own the vector.
    dst: &'a mut Vec<u8>,
}

impl<'a> VectorWStream<'a> {
    /// The C++ constructor. Its DCHECKs (that `dst` is set and empty) are not
    /// ported: DCHECKs only run in debug builds.
    pub fn new(dst: &'a mut Vec<u8>) -> Self {
        VectorWStream { dst }
    }
}

impl SkWStream for VectorWStream<'_> {
    fn write(&mut self, buffer: &[u8]) -> bool {
        self.dst.extend_from_slice(buffer);
        true
    }

    fn bytes_written(&self) -> usize {
        self.dst.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_append_to_the_vector() {
        let mut out = Vec::new();
        {
            let mut stream = VectorWStream::new(&mut out);
            assert_eq!(0, stream.bytes_written());
            assert!(stream.write(&[1, 2]));
            assert!(stream.write(&[]));
            assert!(stream.write(&[3]));
            assert_eq!(3, stream.bytes_written());
        }
        assert_eq!(vec![1, 2, 3], out);
    }
}
