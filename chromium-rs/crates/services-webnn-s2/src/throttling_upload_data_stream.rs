// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/throttling/throttling_upload_data_stream.{h,cc}`, in
//! part.
//!
//! The C++ class is a subclass of `net::UploadDataStream`. It wraps another
//! upload stream, and throttles its reads through a
//! `ThrottlingNetworkInterceptor`. Its reads and its completions are asynchronous.
//! Those completions call `OnInitCompleted` and `OnReadCompleted` on the stream
//! that owns them. The Rust `net::UploadDataStream` owns its state by value, so a
//! callback that runs later can not reach it. The functions that are
//! asynchronous are therefore not ported here. See `lib.rs`.
//!
//! The synchronous parts are ported: the interceptor, the byte count and the
//! throttle decision of `ThrottleRead`. The throttle callback is an argument, since
//! the C++ constructor binds it to `this`.

use std::rc::Rc;

use chromium_base::time::{TimeDelta, TimeTicks};
use net_base_s4::upload_data_stream::UploadDataStreamState;
use services_network_s3::throttling_network_interceptor::{
    ThrottleCallback, ThrottlingNetworkInterceptor, WeakThrottlingNetworkInterceptor,
};

/// The synchronous state of `network::ThrottlingUploadDataStream`.
#[derive(Default)]
pub struct ThrottlingUploadDataStream {
    /// The bytes that were read, and that are accounted for the throttle.
    throttled_byte_count: i64,
    /// The interceptor, if one was set. It is weak, as in the C++ `WeakPtr`.
    interceptor: Option<WeakThrottlingNetworkInterceptor>,
}

impl ThrottlingUploadDataStream {
    /// `IsInMemory()`: the upload is never in memory.
    pub fn is_in_memory(&self) -> bool {
        false
    }

    /// `SetInterceptor(interceptor)`. The interceptor is kept weakly, and a null
    /// interceptor leaves the stream without one.
    pub fn set_interceptor(&mut self, interceptor: Option<&ThrottlingNetworkInterceptor>) {
        debug_assert!(self.interceptor.is_none());
        if let Some(interceptor) = interceptor {
            self.interceptor = Some(interceptor.get_weak_ptr());
        }
    }

    /// `ThrottleRead(result)`. `upload_is_eof` is `upload_data_stream_->IsEOF()`,
    /// which the caller evaluates only for a chunked upload, as the C++ does.
    /// `throttle_callback` is the callback of the C++ `throttle_callback_`.
    ///
    /// Returns the result of the read, or `ERR_IO_PENDING` when the interceptor
    /// delays it.
    pub fn throttle_read(
        &mut self,
        state: &mut UploadDataStreamState<'_>,
        upload_is_eof: bool,
        result: i32,
        throttle_callback: &ThrottleCallback,
    ) -> i32 {
        if state.is_chunked() && upload_is_eof {
            state.set_is_final_chunk();
        }
        let Some(interceptor) = self.interceptor.as_ref().and_then(|weak| weak.upgrade()) else {
            return result;
        };
        if result < 0 {
            return result;
        }
        if result > 0 {
            self.throttled_byte_count += i64::from(result);
        }
        interceptor.start_throttle(
            result,
            self.throttled_byte_count,
            TimeTicks::from_origin(TimeDelta::ZERO),
            false,
            true,
            Rc::clone(throttle_callback),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use net_base_s2::net_error_list::{ERR_IO_PENDING, OK};
    use services_network_s3::network_conditions::NetworkConditions;

    fn noop_callback() -> ThrottleCallback {
        Rc::new(|_result, _bytes| {})
    }

    #[test]
    fn is_never_in_memory() {
        assert!(!ThrottlingUploadDataStream::default().is_in_memory());
    }

    #[test]
    fn without_an_interceptor_the_result_is_passed_through() {
        let mut stream = ThrottlingUploadDataStream::default();
        let mut state = UploadDataStreamState::new(false, 1);
        let callback = noop_callback();
        assert_eq!(stream.throttle_read(&mut state, false, 42, &callback), 42);
        assert_eq!(stream.throttled_byte_count, 0);
    }

    #[test]
    fn errors_are_passed_through_without_counting() {
        let queue = TaskQueue::default();
        let interceptor = ThrottlingNetworkInterceptor::new(queue);
        let mut stream = ThrottlingUploadDataStream::default();
        stream.set_interceptor(Some(&interceptor));
        let mut state = UploadDataStreamState::new(false, 1);
        let callback = noop_callback();
        assert_eq!(stream.throttle_read(&mut state, false, -7, &callback), -7);
        assert_eq!(stream.throttled_byte_count, 0);
    }

    #[test]
    fn an_unthrottled_read_completes_at_once() {
        let queue = TaskQueue::default();
        let interceptor = ThrottlingNetworkInterceptor::new(queue);
        let mut stream = ThrottlingUploadDataStream::default();
        stream.set_interceptor(Some(&interceptor));
        let mut state = UploadDataStreamState::new(false, 1);
        let callback = noop_callback();
        // The bytes are counted before the interceptor is asked, as in the C++.
        assert_eq!(stream.throttle_read(&mut state, false, 10, &callback), 10);
        assert_eq!(stream.throttled_byte_count, 10);
        // Zero is not an error, so it is passed through.
        assert_eq!(stream.throttle_read(&mut state, false, OK, &callback), OK);
        assert_eq!(stream.throttled_byte_count, 10);
    }

    #[test]
    fn a_throttled_read_is_delayed_and_counted() {
        let queue = TaskQueue::default();
        let interceptor = ThrottlingNetworkInterceptor::new(queue);
        interceptor.update_conditions(&NetworkConditions::with_speeds(false, 0.0, 1000.0, 1000.0));
        let mut stream = ThrottlingUploadDataStream::default();
        stream.set_interceptor(Some(&interceptor));
        let mut state = UploadDataStreamState::new(false, 1);
        let callback = noop_callback();
        assert_eq!(
            stream.throttle_read(&mut state, false, 100, &callback),
            ERR_IO_PENDING
        );
        assert_eq!(stream.throttled_byte_count, 100);
    }

    #[test]
    fn a_read_of_a_plain_upload_does_not_look_at_the_end() {
        let mut stream = ThrottlingUploadDataStream::default();
        let mut state = UploadDataStreamState::new(false, 1);
        let callback = noop_callback();
        // Not chunked, so the end of the upload is not asked for, and nothing is set.
        assert_eq!(stream.throttle_read(&mut state, true, 5, &callback), 5);
    }
}
