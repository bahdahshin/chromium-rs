// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ipc/message_view.h` and `ipc/message_view.cc`.

/// `IPC::MessageView`: a view of the bytes of a message, with the handles that
/// it carries.
///
/// The bytes are not owned. `H` stands for `mojo::native::SerializedHandlePtr`,
/// which no crate has: the handles are kept as a type parameter, so callers pick
/// the handle type.
#[derive(Debug)]
pub struct MessageView<'a, H> {
    bytes: &'a [u8],
    handles: Option<Vec<H>>,
}

impl<H> Default for MessageView<'_, H> {
    /// `MessageView()`: no bytes and no handles.
    fn default() -> Self {
        Self {
            bytes: &[],
            handles: None,
        }
    }
}

impl<'a, H> MessageView<'a, H> {
    /// `MessageView(bytes, handles)`.
    pub fn new(bytes: &'a [u8], handles: Option<Vec<H>>) -> Self {
        Self { bytes, handles }
    }

    /// `bytes()`: the bytes of the message.
    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    /// `TakeHandles()`: moves the handles out. A handle list that was present
    /// stays present, and is left empty, as a moved-from `std::optional` does.
    pub fn take_handles(&mut self) -> Option<Vec<H>> {
        self.handles.as_mut().map(std::mem::take)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_no_bytes_and_no_handles() {
        let mut view: MessageView<'_, u32> = MessageView::default();
        assert!(view.bytes().is_empty());
        assert_eq!(view.take_handles(), None);
    }

    #[test]
    fn bytes_are_the_given_bytes() {
        let data = [1u8, 2, 3];
        let view: MessageView<'_, u32> = MessageView::new(&data, None);
        assert_eq!(view.bytes(), &[1, 2, 3]);
    }

    #[test]
    fn take_handles_moves_the_list_out_and_leaves_it_empty() {
        let data = [9u8];
        let mut view = MessageView::new(&data, Some(vec![7u32, 8]));
        assert_eq!(view.take_handles(), Some(vec![7, 8]));
        // A moved-from optional is still engaged, with an empty list.
        assert_eq!(view.take_handles(), Some(Vec::new()));
        assert_eq!(view.bytes(), &[9]);
    }

    #[test]
    fn absent_handles_stay_absent() {
        let mut view: MessageView<'_, u32> = MessageView::new(&[], None);
        assert_eq!(view.take_handles(), None);
    }
}
