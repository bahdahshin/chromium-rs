// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/cors_origin_pattern_setter.h` and `.cc`.
//!
//! `CorsOriginPatternSetter` is a `RefCounted` class. It is an `Rc` here, and
//! its closure runs when the last `Rc` is dropped, as the C++ destructor runs it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_mojom::services::network::public::mojom::cors_origin_pattern::CorsOriginPattern;
use chromium_mojom::services::network::public::mojom::network_context::NetworkContext;
use content_public_s2::browser_context::BrowserContext;
use url_s3::origin::Origin;

use crate::shared_cors_origin_access_list::SharedCorsOriginAccessList;

/// The call of a storage partition that this file makes: `GetNetworkContext()`.
pub trait StoragePartitionNetworkContext {
    /// `GetNetworkContext()`.
    fn get_network_context(&self) -> &dyn NetworkContext;
}

/// `base::BarrierClosure`: runs `closure` once, after it has been called `n`
/// times.
struct BarrierClosure {
    remaining: Cell<usize>,
    closure: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl BarrierClosure {
    fn new(n: usize, closure: Box<dyn FnOnce()>) -> Rc<Self> {
        Rc::new(Self {
            remaining: Cell::new(n),
            closure: RefCell::new(Some(closure)),
        })
    }

    fn call(&self) {
        let left = self.remaining.get().saturating_sub(1);
        self.remaining.set(left);
        if left == 0 {
            // Taken out of the cell first, so that the closure can use the barrier.
            let closure = self.closure.borrow_mut().take();
            if let Some(closure) = closure {
                closure();
            }
        }
    }

    /// One call of the barrier, as a closure that keeps the barrier alive.
    fn closure(self: &Rc<Self>) -> Box<dyn FnOnce()> {
        let barrier = self.clone();
        Box::new(move || barrier.call())
    }
}

/// `content::CorsOriginPatternSetter`.
pub struct CorsOriginPatternSetter {
    source_origin: Origin,
    allow_patterns: Vec<CorsOriginPattern>,
    block_patterns: Vec<CorsOriginPattern>,
    // Taken by the destructor.
    closure: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl CorsOriginPatternSetter {
    /// The C++ constructor is semi-private, and only `Set` calls it.
    fn new(
        source_origin: Origin,
        allow_patterns: Vec<CorsOriginPattern>,
        block_patterns: Vec<CorsOriginPattern>,
        closure: Box<dyn FnOnce()>,
    ) -> Rc<Self> {
        Rc::new(Self {
            source_origin,
            allow_patterns,
            block_patterns,
            closure: RefCell::new(Some(closure)),
        })
    }

    /// `SetForStoragePartition`. The setter is kept alive until the network
    /// context has acknowledged the change.
    fn set_for_storage_partition<P: StoragePartitionNetworkContext + ?Sized>(
        self: &Rc<Self>,
        partition: &P,
    ) {
        let this = self.clone();
        partition
            .get_network_context()
            .set_cors_origin_access_lists_for_origin(
                origin_to_mojom(&self.source_origin),
                self.allow_patterns.clone(),
                self.block_patterns.clone(),
                Box::new(move || drop(this)),
            );
    }

    /// `CorsOriginPatternSetter::Set`. Sets `allow_patterns` and `block_patterns`
    /// of `source_origin` for `browser_context`. They are set in the shared access
    /// list of the context, and pushed to the network context of every loaded
    /// storage partition. `closure` runs once all of these are acknowledged.
    ///
    /// # Panics
    ///
    /// Panics if the browser context has no shared access list.
    pub fn set<B>(
        browser_context: &B,
        source_origin: &Origin,
        allow_patterns: Vec<CorsOriginPattern>,
        block_patterns: Vec<CorsOriginPattern>,
        closure: Box<dyn FnOnce()>,
    ) where
        B: BrowserContext<SharedCorsOriginAccessList = dyn SharedCorsOriginAccessList>,
        B::StoragePartition: StoragePartitionNetworkContext,
    {
        let barrier = BarrierClosure::new(2, closure);
        let setter = Self::new(
            source_origin.clone(),
            allow_patterns.clone(),
            block_patterns.clone(),
            barrier.closure(),
        );
        browser_context.for_each_loaded_storage_partition(&mut |partition| {
            setter.set_for_storage_partition(partition);
        });
        // The per-profile access list is kept up to date, so that the network
        // contexts can be restored at any time, for example when the network
        // service restarts.
        let Some(list) = browser_context.get_shared_cors_origin_access_list() else {
            panic!("the browser context has no shared CORS origin access list");
        };
        list.set_for_origin(
            source_origin,
            allow_patterns,
            block_patterns,
            barrier.closure(),
        );
    }
}

impl Drop for CorsOriginPatternSetter {
    fn drop(&mut self) {
        let closure = self.closure.get_mut().take();
        if let Some(closure) = closure {
            closure();
        }
    }
}

/// The `url::mojom::origin::Origin` of an origin, as `origin_mojom_traits.h`
/// writes it. The scheme, host and port are those of the precursor tuple of an
/// opaque origin (`GetTupleOrPrecursorTupleIfOpaque`). The nonce is the one of
/// `GetNonceForSerialization`, made now if it does not exist yet. The scheme and
/// the host of a canonical origin are ASCII, so the conversion keeps every byte.
fn origin_to_mojom(origin: &Origin) -> chromium_mojom::url::mojom::origin::Origin {
    let tuple = origin.get_tuple_or_precursor_tuple_if_opaque();
    // `get_nonce_for_testing` is the same function as `GetNonceForSerialization`
    // of the C++ class; the url crate has no other public accessor for it.
    let nonce_if_opaque = origin.get_nonce_for_testing().map(|nonce| {
        let token = nonce.token();
        chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken {
            high: token.high,
            low: token.low,
        }
    });
    chromium_mojom::url::mojom::origin::Origin {
        scheme: String::from_utf8_lossy(tuple.scheme()).into_owned(),
        host: String::from_utf8_lossy(tuple.host()).into_owned(),
        port: tuple.port(),
        nonce_if_opaque,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_origin_has_no_nonce() {
        let origin =
            Origin::create_from_normalized_tuple(b"https".to_vec(), b"a.test".to_vec(), 443);
        let mojom = origin_to_mojom(&origin);
        assert_eq!(mojom.scheme, "https");
        assert_eq!(mojom.host, "a.test");
        assert_eq!(mojom.port, 443);
        assert_eq!(mojom.nonce_if_opaque, None);
    }

    #[test]
    fn opaque_origin_keeps_its_precursor_and_nonce() {
        let precursor =
            Origin::create_from_normalized_tuple(b"https".to_vec(), b"a.test".to_vec(), 443);
        let opaque = precursor.derive_new_opaque_origin();
        let mojom = origin_to_mojom(&opaque);
        assert_eq!(mojom.scheme, "https");
        assert_eq!(mojom.host, "a.test");
        assert_eq!(mojom.port, 443);
        let nonce = mojom.nonce_if_opaque.expect("an opaque origin has a nonce");
        let token = opaque
            .get_nonce_for_testing()
            .expect("the nonce exists")
            .token();
        assert_eq!((nonce.high, nonce.low), (token.high, token.low));
    }
}
