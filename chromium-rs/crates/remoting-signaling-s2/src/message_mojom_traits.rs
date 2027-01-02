// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ipc/message_mojom_traits.h` and `ipc/message_mojom_traits.cc`.
//!
//! The C++ `StructTraits<IPC::mojom::MessageDataView, IPC::MessageView>`
//! converts between the mojom `Message` struct and `IPC::MessageView`. The mojom
//! bindings for `IPC::mojom::MessageData` are not in `chromium-mojom`, so
//! [`read`] takes the two fields that the C++ `Read` takes, as values. `H`
//! stands for `mojo::native::SerializedHandlePtr`, as in `ipc::MessageView`.

use net_proxy_resolution_s3::message_view::MessageView;

/// `data.ReadHandles(&handles)` returned false: the handles field is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadHandlesError;

/// `StructTraits<IPC::mojom::MessageDataView, IPC::MessageView>::bytes`.
pub fn bytes<'a, H>(view: &MessageView<'a, H>) -> &'a [u8] {
    view.bytes()
}

/// `StructTraits<IPC::mojom::MessageDataView, IPC::MessageView>::handles`:
/// moves the handles out of the view, as `TakeHandles()` does.
pub fn handles<H>(view: &mut MessageView<'_, H>) -> Option<Vec<H>> {
    view.take_handles()
}

/// `StructTraits<IPC::mojom::MessageDataView, IPC::MessageView>::Read`.
///
/// `bytes` is the `bytes` field of the message, and `handles` is what
/// `data.ReadHandles(&handles)` gave: `Err` when the field is invalid, and
/// otherwise the optional list of handles. Returns `None` where the C++ returns
/// false, which is when the handles field is invalid. The view borrows `bytes`.
pub fn read<'a, H>(
    bytes: &'a [u8],
    handles: Result<Option<Vec<H>>, ReadHandlesError>,
) -> Option<MessageView<'a, H>> {
    let handles = handles.ok()?;
    Some(MessageView::new(bytes, handles))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_gives_the_bytes_and_the_handles() {
        let data = b"hello".to_vec();
        let mut view = read(&data, Ok(Some(vec![7u32, 8]))).expect("valid message");
        assert_eq!(bytes(&view), b"hello");
        assert_eq!(handles(&mut view), Some(vec![7, 8]));
        assert_eq!(handles(&mut view), Some(Vec::new()));
    }

    #[test]
    fn read_keeps_an_absent_handle_list_absent() {
        let data = b"hello".to_vec();
        let mut view: MessageView<'_, u32> = read(&data, Ok(None)).expect("valid message");
        assert_eq!(handles(&mut view), None);
    }

    #[test]
    fn read_fails_when_the_handles_are_invalid() {
        let data = b"hello".to_vec();
        let view: Option<MessageView<'_, u32>> = read(&data, Err(ReadHandlesError));
        assert!(view.is_none());
    }
}
