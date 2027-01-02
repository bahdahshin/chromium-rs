// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/download/save_package_serialization_handler.{h,cc}`.
//!
//! The C++ class implements `blink::mojom::FrameHTMLSerializerHandler`. That
//! interface is not in `chromium-mojom`, so its two methods are plain methods
//! here. The data is the `std::string` of the message, which holds bytes, so
//! it is a byte slice.

use std::cell::RefCell;

/// `DidReceiveDataCallback`: reports each chunk of serialized data.
pub type DidReceiveDataCallback = Box<dyn Fn(&[u8])>;

/// `DoneCallback`: reports that the serialization is finished.
pub type DoneCallback = Box<dyn FnOnce()>;

/// `content::SavePackageSerializationHandler`.
pub struct SavePackageSerializationHandler {
    did_serialize_data_callback: DidReceiveDataCallback,
    /// Taken by the first call to `done`, so it runs only once.
    done_callback: RefCell<Option<DoneCallback>>,
}

impl SavePackageSerializationHandler {
    /// `SavePackageSerializationHandler(did_serialize_data_callback,
    /// done_callback)`.
    pub fn new(
        did_serialize_data_callback: DidReceiveDataCallback,
        done_callback: DoneCallback,
    ) -> Self {
        Self {
            did_serialize_data_callback,
            done_callback: RefCell::new(Some(done_callback)),
        }
    }

    /// `DidReceiveData`. Ignores data that arrives after the renderer reported
    /// that the serialization is finished.
    pub fn did_receive_data(&self, data_buffer: &[u8]) {
        // The callback is always set: the constructor takes it by value.
        if self.done_callback.borrow().is_none() {
            return;
        }
        (self.did_serialize_data_callback)(data_buffer);
    }

    /// `Done`. Runs the done callback the first time only.
    pub fn done(&self) {
        // The callback is taken out before it runs, so that the borrow ends
        // first.
        let callback = self.done_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    struct Fixture {
        handler: SavePackageSerializationHandler,
        received_data: Rc<RefCell<Vec<Vec<u8>>>>,
        done_count: Rc<RefCell<i32>>,
    }

    fn fixture() -> Fixture {
        let received_data = Rc::new(RefCell::new(Vec::new()));
        let done_count = Rc::new(RefCell::new(0));
        let data_sink = Rc::clone(&received_data);
        let done_sink = Rc::clone(&done_count);
        let handler = SavePackageSerializationHandler::new(
            Box::new(move |data| data_sink.borrow_mut().push(data.to_vec())),
            Box::new(move || *done_sink.borrow_mut() += 1),
        );
        Fixture {
            handler,
            received_data,
            done_count,
        }
    }

    #[test]
    fn forwards_data_and_done() {
        let f = fixture();
        f.handler.did_receive_data(b"first");
        f.handler.did_receive_data(b"second");
        assert_eq!(
            *f.received_data.borrow(),
            vec![b"first".to_vec(), b"second".to_vec()]
        );
        assert_eq!(*f.done_count.borrow(), 0);
        f.handler.done();
        assert_eq!(*f.done_count.borrow(), 1);
    }

    #[test]
    fn ignores_data_after_done() {
        let f = fixture();
        f.handler.did_receive_data(b"before");
        f.handler.done();
        f.handler.did_receive_data(b"after");
        assert_eq!(*f.received_data.borrow(), vec![b"before".to_vec()]);
        assert_eq!(*f.done_count.borrow(), 1);
    }

    #[test]
    fn ignores_extra_done() {
        let f = fixture();
        f.handler.done();
        f.handler.done();
        assert!(f.received_data.borrow().is_empty());
        assert_eq!(*f.done_count.borrow(), 1);
    }

    #[test]
    fn forwards_bytes_that_are_not_utf8_unchanged() {
        let f = fixture();
        f.handler.did_receive_data(&[0xFF, 0x00, 0xC3]);
        assert_eq!(*f.received_data.borrow(), vec![vec![0xFF, 0x00, 0xC3]]);
    }
}
