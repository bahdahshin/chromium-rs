// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/loader/fetch/url_loader/content_decoding_url_loader_throttle.{h,cc}`.
//!
//! The C++ class calls the static functions of `network::ContentDecodingInterceptor`.
//! Here the interceptor is an object that the caller passes in, together with
//! the sequence that the C++ takes from `base::ThreadPool`.
//!
//! The C++ interceptor callback swaps endpoints with a closure. In Rust the
//! endpoints are moved out into the delegate, and the interceptor is then
//! started with [`InterceptPipes`], which has the same fields.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{self, DataPipeConsumer, PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_INSUFFICIENT_RESOURCES};
use net_http_s1::source_stream_type::SourceStreamType;
use services_network_s14::content_decoding_interceptor::{
    ClientType, ContentDecodingInterceptor, InterceptPipes,
};
use services_network_s15::source_type_mojom_traits::source_type_from_mojom;
use third_party_blink_s1::url_loader_throttle::{URLLoaderThrottle, URLLoaderThrottleBase};
use url_s2::gurl::GURL;

/// `blink::ContentDecodingURLLoaderThrottle`.
pub struct ContentDecodingURLLoaderThrottle {
    base: URLLoaderThrottleBase,
    interceptor: Rc<ContentDecodingInterceptor>,
    /// The sequence that `base::ThreadPool::CreateSequencedTaskRunner()` gave
    /// the C++ interceptor.
    worker: TaskQueue,
}

impl ContentDecodingURLLoaderThrottle {
    /// `ContentDecodingURLLoaderThrottle()`. The interceptor and the worker are
    /// passed in, because the C++ static functions have no object of their own.
    pub fn new(interceptor: Rc<ContentDecodingInterceptor>, worker: TaskQueue) -> Self {
        Self {
            base: URLLoaderThrottleBase::new(),
            interceptor,
            worker,
        }
    }
}

impl URLLoaderThrottle for ContentDecodingURLLoaderThrottle {
    fn base(&self) -> &URLLoaderThrottleBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut URLLoaderThrottleBase {
        &mut self.base
    }

    /// `DetachFromCurrentSequence()`: nothing to do.
    fn detach_from_current_sequence(&mut self) {}

    /// `WillProcessResponse()`.
    ///
    /// Returns at once if the response has no decoding types. Otherwise the
    /// response body is decoded by an interceptor, and the delegate receives
    /// the new endpoints and returns the source endpoints.
    fn will_process_response(
        &mut self,
        _response_url: &GURL,
        response_head: &mut URLResponseHead,
        _defer: &mut bool,
    ) {
        if response_head.client_side_content_decoding_types.is_empty() {
            return;
        }
        let types: Vec<SourceStreamType> = response_head
            .client_side_content_decoding_types
            .iter()
            .map(|stream_type| source_type_from_mojom(*stream_type))
            .collect();
        // The C++ calls the delegate on every path after this point.
        let Some(delegate) = self.base.delegate() else {
            return;
        };

        // If pipe creation fails, cancel the request with an error.
        let Some((producer, consumer)) = self
            .interceptor
            .create_data_pipe_pair(ClientType::URLLoaderThrottle)
        else {
            delegate.cancel_with_error(ERR_INSUFFICIENT_RESOURCES, "");
            return;
        };

        // The endpoints that the interceptor made: the delegate gets the
        // client's side, and the interceptor reads from the source endpoints
        // that the delegate returns.
        let (dest_loader_remote, dest_loader_receiver) =
            bindings::pipe::<dyn URLLoader>(&self.worker);
        let (dest_client_remote, dest_client_receiver) =
            bindings::pipe::<dyn URLLoaderClient>(&self.worker);

        let mut source_loader: Option<PendingRemote<dyn URLLoader>> = None;
        let mut source_client_receiver: Option<PendingReceiver<dyn URLLoaderClient>> = None;
        let mut body: Option<DataPipeConsumer> = Some(consumer);
        delegate.intercept_response(
            dest_loader_remote,
            dest_client_receiver,
            &mut source_loader,
            &mut source_client_receiver,
            &mut body,
        );

        let (Some(source_url_loader), Some(source_url_loader_client), Some(source_body)) =
            (source_loader, source_client_receiver, body)
        else {
            // The C++ hands invalid pipes to the interceptor when the delegate
            // returns none. Rust has no invalid pipe, so the request is
            // canceled instead.
            delegate.cancel_with_error(ERR_FAILED, "");
            return;
        };

        self.interceptor.intercept_pipes(
            &types,
            InterceptPipes {
                source_body,
                dest_body: producer,
                source_url_loader,
                source_url_loader_client,
                dest_url_loader: dest_loader_receiver,
                dest_url_loader_client: dest_client_remote,
            },
            &self.worker,
        );
    }

    /// `NameForLoggingWillProcessResponse()`.
    fn name_for_logging_will_process_response(&self) -> Option<&'static str> {
        Some("ContentDecodingThrottle")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_mojom::services::network::public::mojom::source_type::SourceType;
    use net_dns_s2::filter::filter_source_stream::DecodingSourceStreamFactory;
    use net_http_s1::source_stream_type::SourceStreamType;
    use net_url_request_s3::source_stream::SourceStream;
    use std::cell::{Cell, RefCell};
    use std::rc::Weak;
    use third_party_blink_s1::url_loader_throttle::UrlLoaderThrottleDelegate;

    /// A factory that makes no decoders. The tests never decode.
    struct NoDecoders;

    impl DecodingSourceStreamFactory for NoDecoders {
        fn create_brotli_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }
        fn create_gzip_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
            _stream_type: SourceStreamType,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }
        fn create_zstd_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }
    }

    /// A delegate that records what the throttle asks for. It returns no
    /// source endpoints from `intercept_response`.
    #[derive(Default)]
    struct FakeDelegate {
        canceled_with: RefCell<Vec<i32>>,
        intercept_calls: Cell<usize>,
    }

    impl UrlLoaderThrottleDelegate for FakeDelegate {
        fn cancel_with_error(&self, error_code: i32, _custom_reason: &str) {
            self.canceled_with.borrow_mut().push(error_code);
        }
        fn resume(&self) {}
        fn intercept_response(
            &self,
            _new_loader: PendingRemote<dyn URLLoader>,
            _new_client_receiver: PendingReceiver<dyn URLLoaderClient>,
            _original_loader: &mut Option<PendingRemote<dyn URLLoader>>,
            _original_client_receiver: &mut Option<PendingReceiver<dyn URLLoaderClient>>,
            _body: &mut Option<DataPipeConsumer>,
        ) {
            self.intercept_calls.set(self.intercept_calls.get() + 1);
        }
    }

    fn throttle_with_delegate(delegate: &Rc<FakeDelegate>) -> ContentDecodingURLLoaderThrottle {
        let interceptor = Rc::new(ContentDecodingInterceptor::new(
            FeatureList::default(),
            Rc::new(NoDecoders),
            Histograms::default(),
            false,
        ));
        let mut throttle = ContentDecodingURLLoaderThrottle::new(interceptor, TaskQueue::default());
        let weak: Weak<dyn UrlLoaderThrottleDelegate> = Rc::downgrade(delegate) as _;
        throttle.base_mut().set_delegate(Some(weak));
        throttle
    }

    #[test]
    fn no_decoding_types_leaves_the_response_alone() {
        let delegate = Rc::new(FakeDelegate::default());
        let mut throttle = throttle_with_delegate(&delegate);
        let mut head = URLResponseHead::default();
        let mut defer = false;
        throttle.will_process_response(&url_s2::gurl::GURL::default(), &mut head, &mut defer);
        assert!(!defer);
        assert!(delegate.canceled_with.borrow().is_empty());
        assert_eq!(0, delegate.intercept_calls.get());
    }

    #[test]
    fn a_delegate_without_source_endpoints_cancels_the_request() {
        let delegate = Rc::new(FakeDelegate::default());
        let mut throttle = throttle_with_delegate(&delegate);
        let mut head = URLResponseHead {
            client_side_content_decoding_types: vec![SourceType::kGzip],
            ..Default::default()
        };
        let mut defer = false;
        throttle.will_process_response(&url_s2::gurl::GURL::default(), &mut head, &mut defer);
        assert_eq!(1, delegate.intercept_calls.get());
        assert_eq!(vec![ERR_FAILED], *delegate.canceled_with.borrow());
        assert!(!defer);
    }

    #[test]
    fn name_for_logging_is_the_c_string() {
        let delegate = Rc::new(FakeDelegate::default());
        let throttle = throttle_with_delegate(&delegate);
        assert_eq!(
            Some("ContentDecodingThrottle"),
            throttle.name_for_logging_will_process_response()
        );
    }
}
