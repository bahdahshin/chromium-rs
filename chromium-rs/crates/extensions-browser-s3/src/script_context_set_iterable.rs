// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions/renderer/script_context_set_iterable.{h,cc}`.
//!
//! The C++ base class has one pure virtual `ForEach` and two helpers. Here
//! [`ScriptContextSetIterable::for_each`] is the required method, and the
//! helpers are default methods.
//!
//! `mojom::HostID` from `extensions/common/mojom/host_id.mojom` is not in any
//! crate, so it is ported here: a host type and an id.

/// `mojom::HostID::HostType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HostType {
    /// An extension. The default.
    #[default]
    Extensions,
    /// A WebUI page.
    WebUi,
    /// A controlled frame embedder.
    ControlledFrameEmbedder,
}

/// `mojom::HostID`: the type of a host and its identifier. The default is the
/// empty extension id, which matches all extensions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostId {
    pub host_type: HostType,
    pub id: String,
}

/// Iterable base class to iterate over a `ScriptContextSet`. `RenderFrame` and
/// `ScriptContext` stand for `content::RenderFrame` and the renderer's script
/// context.
pub trait ScriptContextSetIterable {
    type RenderFrame: ?Sized;
    type ScriptContext: ?Sized;

    /// Runs `callback` synchronously with each script context that belongs to
    /// `host_id` in `render_frame`. An empty `host_id.id` matches all
    /// extensions. No frame (`None`) matches all render views.
    fn for_each(
        &self,
        host_id: &HostId,
        render_frame: Option<&Self::RenderFrame>,
        callback: &mut dyn FnMut(&Self::ScriptContext),
    );

    /// `ForEach` that matches all extensions, in `render_frame`.
    fn for_each_in_frame(
        &self,
        render_frame: Option<&Self::RenderFrame>,
        callback: &mut dyn FnMut(&Self::ScriptContext),
    ) {
        self.for_each(&HostId::default(), render_frame, callback);
    }

    /// `ForEach` that matches all render views, for `host_id`.
    fn for_each_in_host(&self, host_id: &HostId, callback: &mut dyn FnMut(&Self::ScriptContext)) {
        self.for_each(host_id, None, callback);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Records which host and frame each call had.
    struct Recorder {
        calls: std::cell::RefCell<Vec<(HostId, Option<u32>)>>,
    }

    impl ScriptContextSetIterable for Recorder {
        type RenderFrame = u32;
        type ScriptContext = str;

        fn for_each(
            &self,
            host_id: &HostId,
            render_frame: Option<&u32>,
            callback: &mut dyn FnMut(&str),
        ) {
            self.calls
                .borrow_mut()
                .push((host_id.clone(), render_frame.copied()));
            callback("context");
        }
    }

    #[test]
    fn frame_helper_matches_all_extensions() {
        let recorder = Recorder {
            calls: std::cell::RefCell::new(Vec::new()),
        };
        let mut seen = 0;
        recorder.for_each_in_frame(Some(&5), &mut |_| seen += 1);
        assert_eq!(1, seen);
        assert_eq!(vec![(HostId::default(), Some(5))], *recorder.calls.borrow());
    }

    #[test]
    fn host_helper_matches_all_render_views() {
        let recorder = Recorder {
            calls: std::cell::RefCell::new(Vec::new()),
        };
        let host = HostId {
            host_type: HostType::WebUi,
            id: "chrome://settings".to_string(),
        };
        recorder.for_each_in_host(&host, &mut |_| {});
        assert_eq!(vec![(host, None)], *recorder.calls.borrow());
    }
}
