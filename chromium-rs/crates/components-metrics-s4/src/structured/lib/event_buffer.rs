//! Port of `components/metrics/structured/lib/event_buffer.h`.
//!
//! The C++ class is a template over a protobuf message. Here it is a trait
//! over `chromium_proto::wire::Message`. The base constructor only stores the
//! [`ResourceInfo`]: an implementation keeps it and returns it from
//! [`EventBuffer::resource_info`].

use std::path::PathBuf;

use chromium_base::time::Time;
use chromium_proto::wire::Message;

use super::resource_info::ResourceInfo;

/// `metrics::structured::Result`: the result of adding an event to a buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventBufferResult {
    /// The event was added successfully.
    Ok = 0,
    /// The event was added but another might not fit.
    ShouldFlush = 1,
    /// The event was not added. Must flush now.
    Full = 2,
    /// Any error that occurred.
    Error = 3,
}

/// `FlushError`: errors of flushing a buffer to disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlushError {
    QuotaExceeded = 1,
    WriteError = 2,
    DiskFull = 3,
    SerializationFailed = 4,
}

/// `FlushedKey`: a flushed buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlushedKey {
    /// The size of the file flushed.
    pub size: i64,
    /// Path of the file.
    pub path: PathBuf,
    /// When the flushed file was created.
    pub creation_time: Time,
}

/// `FlushedCallback`.
pub type FlushedCallback = Box<dyn FnOnce(Result<FlushedKey, FlushError>)>;

/// `metrics::structured::EventBuffer<T>`: how in-memory events are managed on
/// the device.
pub trait EventBuffer<T: Message> {
    /// Adds an event to `self`.
    fn add_event(&mut self, event: T) -> EventBufferResult;

    /// Clears the content of the buffer.
    fn purge(&mut self);

    /// The number of events stored in the buffer.
    fn size(&self) -> u64;

    /// Serializes the contents of `self`.
    fn serialize(&mut self) -> Vec<T>;

    /// Flushes the buffer to `path`. Once the flush is complete, `callback` is
    /// executed.
    fn flush(&mut self, path: &std::path::Path, callback: FlushedCallback);

    /// Returns false if the buffer could not be set up.
    fn is_initialized(&self) -> bool {
        true
    }

    /// The `resource_info()` accessor.
    fn resource_info(&self) -> &ResourceInfo;
}
