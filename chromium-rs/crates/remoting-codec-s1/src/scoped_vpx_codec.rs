// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/codec/scoped_vpx_codec.h` and `.cc`.
//!
//! libvpx is not ported. A codec context is any type that implements
//! [`VpxCodec`], and its `destroy()` stands for `vpx_codec_destroy()`.

/// `VPX_CODEC_OK`: the success code of libvpx calls.
pub const VPX_CODEC_OK: i32 = 0;

/// A libvpx codec context, which releases its resources in
/// [`VpxCodec::destroy`].
pub trait VpxCodec {
    /// `vpx_codec_destroy()`. Returns `VPX_CODEC_OK` or an error code.
    fn destroy(&mut self) -> i32;
}

/// `VpxCodecDeleter`: destroys a codec context, and checks that it worked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VpxCodecDeleter;

impl VpxCodecDeleter {
    /// `VpxCodecDeleter::operator()`. A null codec is ignored. A codec is
    /// destroyed and then freed.
    ///
    /// # Panics
    ///
    /// Panics if `vpx_codec_destroy()` does not return `VPX_CODEC_OK`, as the
    /// `CHECK_EQ` of the C++ does.
    pub fn delete<C: VpxCodec>(&self, codec: Option<Box<C>>) {
        if let Some(mut codec) = codec {
            let ret = codec.destroy();
            assert_eq!(ret, VPX_CODEC_OK, "Failed to destroy codec");
        }
    }
}

/// `ScopedVpxCodec`: a codec context that is destroyed when this value is
/// dropped or reset. It is `std::unique_ptr<vpx_codec_ctx_t, VpxCodecDeleter>`.
pub struct ScopedVpxCodec<C: VpxCodec> {
    codec: Option<Box<C>>,
}

impl<C: VpxCodec> ScopedVpxCodec<C> {
    /// Takes ownership of `codec`, which may be null.
    pub fn new(codec: Option<Box<C>>) -> Self {
        Self { codec }
    }

    /// `get()`: the codec, or `None` when it is null.
    pub fn get(&self) -> Option<&C> {
        self.codec.as_deref()
    }

    /// `get()` for a mutable codec.
    pub fn get_mut(&mut self) -> Option<&mut C> {
        self.codec.as_deref_mut()
    }

    /// `release()`: gives up the codec without destroying it.
    pub fn release(&mut self) -> Option<Box<C>> {
        self.codec.take()
    }

    /// `reset()`: destroys the current codec, and takes `codec`.
    pub fn reset(&mut self, codec: Option<Box<C>>) {
        let old = self.codec.take();
        VpxCodecDeleter.delete(old);
        self.codec = codec;
    }
}

impl<C: VpxCodec> Drop for ScopedVpxCodec<C> {
    fn drop(&mut self) {
        VpxCodecDeleter.delete(self.codec.take());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    struct FakeCodec {
        destroyed: Rc<Cell<u32>>,
        result: i32,
    }

    impl VpxCodec for FakeCodec {
        fn destroy(&mut self) -> i32 {
            self.destroyed.set(self.destroyed.get() + 1);
            self.result
        }
    }

    #[test]
    fn dropping_destroys_the_codec_once() {
        let destroyed = Rc::new(Cell::new(0));
        {
            let scoped = ScopedVpxCodec::new(Some(Box::new(FakeCodec {
                destroyed: destroyed.clone(),
                result: VPX_CODEC_OK,
            })));
            assert!(scoped.get().is_some());
        }
        assert_eq!(destroyed.get(), 1);
    }

    #[test]
    fn null_codec_is_not_destroyed() {
        let scoped: ScopedVpxCodec<FakeCodec> = ScopedVpxCodec::new(None);
        assert!(scoped.get().is_none());
        drop(scoped);
    }

    #[test]
    fn reset_destroys_the_old_codec() {
        let first = Rc::new(Cell::new(0));
        let second = Rc::new(Cell::new(0));
        let mut scoped = ScopedVpxCodec::new(Some(Box::new(FakeCodec {
            destroyed: first.clone(),
            result: VPX_CODEC_OK,
        })));
        scoped.reset(Some(Box::new(FakeCodec {
            destroyed: second.clone(),
            result: VPX_CODEC_OK,
        })));
        assert_eq!(first.get(), 1);
        assert_eq!(second.get(), 0);
    }

    #[test]
    fn release_keeps_the_codec_alive() {
        let destroyed = Rc::new(Cell::new(0));
        let mut scoped = ScopedVpxCodec::new(Some(Box::new(FakeCodec {
            destroyed: destroyed.clone(),
            result: VPX_CODEC_OK,
        })));
        let codec = scoped.release();
        drop(scoped);
        assert_eq!(destroyed.get(), 0);
        assert!(codec.is_some());
    }

    #[test]
    #[should_panic(expected = "Failed to destroy codec")]
    fn failed_destroy_panics() {
        let destroyed = Rc::new(Cell::new(0));
        let _scoped = ScopedVpxCodec::new(Some(Box::new(FakeCodec {
            destroyed,
            result: 1,
        })));
    }
}
