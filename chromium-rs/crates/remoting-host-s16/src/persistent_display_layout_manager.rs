// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/persistent_display_layout_manager.{h,cc}`.
//!
//! The file I/O runs on the given `TaskQueue`, as the C++ runs it on a thread
//! pool. The 10-second write delay is a delayed task of the same queue. Each
//! reset cancels the pending task and posts a new one, like
//! `base::RetainingOneShotTimer::Reset`.
//!
//! `DesktopDisplayInfoMonitor::get_latest_display_info` is called while the
//! monitor is not borrowed. The monitor can call the callback while it is
//! started. In that case the layout is read after `start()` returns.

use std::cell::{Cell, RefCell};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;
use chromium_proto::remoting::proto::control::{
    VideoLayout, VideoLayout_PixelType, VideoTrackLayout,
};
use chromium_proto::wire::Message;
use remoting_base_s1::constants::DEFAULT_DPI;
use remoting_host_s1::desktop_display_info_monitor::DesktopDisplayInfoMonitor;
use remoting_host_s2::desktop_resizer::DesktopResizer;
use remoting_protocol_s3::async_file_util::{
    read_file_async, write_important_file_and_ensure_parent_dir_async,
};

/// `kWriteDisplayLayoutDelay` (10 seconds).
const WRITE_DISPLAY_LAYOUT_DELAY: TimeDelta = TimeDelta::from_secs(10);

/// The state that the callbacks reach through a `Weak` pointer.
struct Inner {
    display_layout_file_path: PathBuf,
    display_info_monitor: RefCell<Box<dyn DesktopDisplayInfoMonitor>>,
    display_info_subscription: RefCell<Option<chromium_base::observers::Subscription>>,
    desktop_resizer: Weak<RefCell<dyn DesktopResizer>>,
    task_queue: TaskQueue,
    latest_display_layout: RefCell<Option<VideoLayout>>,
    write_timer: Cell<Option<TaskId>>,
    /// Set when the monitor called back while it was borrowed.
    refresh_pending: Cell<bool>,
}

/// Applies the saved display layout and saves the layout after changes.
pub struct PersistentDisplayLayoutManager {
    inner: Rc<Inner>,
}

/// `IsLayoutValid`.
fn is_layout_valid(layout: &VideoLayout) -> bool {
    let track_count = layout.video_track.len();
    if !(1..=4).contains(&track_count) {
        eprintln!("Invalid track count: {track_count}");
        return false;
    }
    for track in &layout.video_track {
        let (x, y) = (track.position_x(), track.position_y());
        if x < 0 || y < 0 {
            eprintln!("Invalid position: {x},{y}");
            return false;
        }
        let (width, height) = (track.width(), track.height());
        if !(1..=32767).contains(&width) || !(1..=32767).contains(&height) {
            eprintln!("Invalid size: {width}x{height}");
            return false;
        }
        if track.x_dpi() < 1 {
            eprintln!("Invalid x_dpi: {}", track.x_dpi());
            return false;
        }
        if track.has_y_dpi() && track.y_dpi() != track.x_dpi() {
            eprintln!(
                "Invalid y_dpi: {} (must match x_dpi or be unset)",
                track.y_dpi()
            );
            return false;
        }
    }
    true
}

/// `CreateDefaultLayout`: one logical 1280x960 track at the origin.
fn create_default_layout() -> VideoLayout {
    let track = VideoTrackLayout {
        position_x: Some(0),
        position_y: Some(0),
        width: Some(1280),
        height: Some(960),
        x_dpi: Some(DEFAULT_DPI),
        y_dpi: Some(DEFAULT_DPI),
        ..Default::default()
    };
    VideoLayout {
        video_track: vec![track],
        pixel_type: Some(VideoLayout_PixelType::LOGICAL),
        ..Default::default()
    }
}

fn with_resizer(inner: &Inner, f: impl FnOnce(&mut dyn DesktopResizer)) -> bool {
    match inner.desktop_resizer.upgrade() {
        Some(resizer) => {
            f(&mut *resizer.borrow_mut());
            true
        }
        None => false,
    }
}

/// `ApplyDisplayLayout`.
fn apply_display_layout(inner: &Inner, load_result: io::Result<Vec<u8>>) {
    let mut success = false;
    match load_result {
        Ok(bytes) => match VideoLayout::decode(&bytes) {
            Ok(mut layout) => {
                if is_layout_valid(&layout) {
                    for track in &mut layout.video_track {
                        track.screen_id = None;
                    }
                    let path = inner.display_layout_file_path.display().to_string();
                    let applied = with_resizer(inner, |resizer| {
                        eprintln!("Applying display layout from file: {path}");
                        resizer.set_video_layout(&layout);
                    });
                    success = applied;
                } else {
                    eprintln!("Invalid display layout from file.");
                }
            }
            Err(_) => eprintln!("Failed to parse display layout."),
        },
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            eprintln!(
                "Failed to read file {}: {error}",
                inner.display_layout_file_path.display()
            );
        }
        Err(_) => {}
    }
    if !success {
        let default_layout = create_default_layout();
        let _ = with_resizer(inner, |resizer| {
            eprintln!("Applying standard default display layout (1280x960).");
            resizer.set_video_layout(&default_layout);
        });
    }
}

/// `OnDisplayInfoReceived`: copies the latest layout and resets the write timer.
fn on_display_info_received(inner: &Rc<Inner>) {
    let layout = match inner.display_info_monitor.try_borrow() {
        Ok(monitor) => monitor
            .get_latest_display_info()
            .map(|info| *info.get_video_layout_proto()),
        Err(_) => {
            inner.refresh_pending.set(true);
            return;
        }
    };
    let Some(layout) = layout else {
        debug_assert!(false, "display info is missing");
        return;
    };
    *inner.latest_display_layout.borrow_mut() = Some(layout);
    reset_write_timer(inner);
}

/// `RetainingOneShotTimer::Reset` for `WriteDisplayLayout`.
fn reset_write_timer(inner: &Rc<Inner>) {
    if let Some(id) = inner.write_timer.take() {
        inner.task_queue.cancel(id);
    }
    let weak = Rc::downgrade(inner);
    let id = inner
        .task_queue
        .post_delayed(WRITE_DISPLAY_LAYOUT_DELAY, move || {
            if let Some(inner) = weak.upgrade() {
                inner.write_timer.set(None);
                write_display_layout(&inner);
            }
        });
    inner.write_timer.set(Some(id));
}

/// `WriteDisplayLayout`.
fn write_display_layout(inner: &Rc<Inner>) {
    let Some(layout) = inner.latest_display_layout.borrow().clone() else {
        return;
    };
    let path = inner.display_layout_file_path.clone();
    let content = layout.encode();
    let failed_path = path.clone();
    write_important_file_and_ensure_parent_dir_async(
        &inner.task_queue,
        &path,
        content,
        Box::new(move |result: io::Result<()>| {
            if let Err(error) = result {
                eprintln!(
                    "Failed to write display layout to file {}: {error}",
                    failed_path.display()
                );
            }
        }),
    );
}

impl PersistentDisplayLayoutManager {
    /// `display_info_monitor` supplies the display layout. `desktop_resizer`
    /// may be an empty `Weak`, as the C++ `WeakPtr` may be.
    pub fn new(
        display_layout_file_path: &Path,
        display_info_monitor: Box<dyn DesktopDisplayInfoMonitor>,
        desktop_resizer: Weak<RefCell<dyn DesktopResizer>>,
        task_queue: TaskQueue,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                display_layout_file_path: display_layout_file_path.to_path_buf(),
                display_info_monitor: RefCell::new(display_info_monitor),
                display_info_subscription: RefCell::new(None),
                desktop_resizer,
                task_queue,
                latest_display_layout: RefCell::new(None),
                write_timer: Cell::new(None),
                refresh_pending: Cell::new(false),
            }),
        }
    }

    /// `Start`: reads the saved layout, then subscribes to the monitor and
    /// starts it. `on_done` runs after that.
    pub fn start(&mut self, on_done: Box<dyn FnOnce()>) {
        let weak = Rc::downgrade(&self.inner);
        let path = self.inner.display_layout_file_path.clone();
        read_file_async(
            &self.inner.task_queue,
            &path,
            Box::new(move |load_result: io::Result<Vec<u8>>| {
                if let Some(inner) = weak.upgrade() {
                    on_display_layout_file_loaded(&inner, load_result, on_done);
                }
            }),
        );
    }
}

/// `OnDisplayLayoutFileLoaded`.
fn on_display_layout_file_loaded(
    inner: &Rc<Inner>,
    load_result: io::Result<Vec<u8>>,
    on_done: Box<dyn FnOnce()>,
) {
    apply_display_layout(inner, load_result);
    let weak = Rc::downgrade(inner);
    let subscription = inner
        .display_info_monitor
        .borrow_mut()
        .add_callback(Rc::new(move || {
            if let Some(inner) = weak.upgrade() {
                on_display_info_received(&inner);
            }
        }));
    *inner.display_info_subscription.borrow_mut() = Some(subscription);
    {
        let mut monitor = inner.display_info_monitor.borrow_mut();
        monitor.start();
    }
    if inner.refresh_pending.replace(false) {
        on_display_info_received(inner);
    }
    on_done();
}
