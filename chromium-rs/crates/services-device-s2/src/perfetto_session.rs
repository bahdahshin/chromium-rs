// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/tracing/public/cpp/perfetto/perfetto_session.h` and
//! `perfetto_session.cc`: reading the results of a Perfetto tracing session.
//!
//! The Perfetto SDK (`perfetto::TracingSession`) is not in the tree, and no
//! crate has the Perfetto protocol buffers (`TraceStats`, `TracingServiceState`,
//! `TrackEventDescriptor`). So the protobuf parsing is taken as a parameter:
//! the caller parses the bytes into the plain structs of this module.
//!
//! The C++ `PostTask()` calls are posted on the given [`TaskQueue`], so every
//! callback runs in a later task, as in the C++.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use services_network_s5::tracing::public::cpp::perfetto::trace_packet_tokenizer::TracePacketTokenizer;

/// The fields of `perfetto::protos::gen::TraceStats::BufferStats` that are read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BufferStats {
    pub bytes_written: u64,
    pub bytes_read: u64,
    pub bytes_overwritten: u64,
    pub padding_bytes_written: u64,
    pub padding_bytes_cleared: u64,
    pub buffer_size: u64,
    pub chunks_overwritten: u64,
    pub chunks_discarded: u64,
    pub abi_violations: u64,
    pub trace_writer_packet_loss: u64,
}

/// `perfetto::protos::gen::TraceStats`: the statistics of each buffer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TraceStats {
    pub buffer_stats: Vec<BufferStats>,
}

/// `GetTraceBufferUsage()`: the fraction of the buffers in use. Sums are
/// wrapping, as the C++ `uint64_t` arithmetic is. Returns 0 when no buffer is
/// configured.
pub fn get_trace_buffer_usage(stats: &TraceStats) -> f64 {
    let mut total_bytes_written: u64 = 0;
    let mut total_buffer_size: u64 = 0;

    // Sum the stats from all available buffers.
    for buf_stats in &stats.buffer_stats {
        let used = buf_stats
            .bytes_written
            .wrapping_sub(buf_stats.bytes_read)
            .wrapping_sub(buf_stats.bytes_overwritten)
            .wrapping_add(buf_stats.padding_bytes_written)
            .wrapping_sub(buf_stats.padding_bytes_cleared);
        total_bytes_written = total_bytes_written.wrapping_add(used);
        total_buffer_size = total_buffer_size.wrapping_add(buf_stats.buffer_size);
    }

    // Prevent division by zero if no buffers are configured.
    if total_buffer_size == 0 {
        return 0.0;
    }
    total_bytes_written as f64 / total_buffer_size as f64
}

/// `HasLostData()`: whether any buffer overwrote or discarded chunks, or had
/// an ABI violation or packet loss.
pub fn has_lost_data(stats: &TraceStats) -> bool {
    stats.buffer_stats.iter().any(|buf_stats| {
        buf_stats.chunks_overwritten > 0
            || buf_stats.chunks_discarded > 0
            || buf_stats.abi_violations > 0
            || buf_stats.trace_writer_packet_loss > 0
    })
}

/// The arguments of `GetTraceStatsCallback`: `GetTraceStatsCallbackArgs`.
pub struct GetTraceStatsCallbackArgs<'a> {
    pub success: bool,
    pub trace_stats_data: &'a [u8],
}

/// `ReadTraceStats()`. `parse_trace_stats` is the `ParseFromArray()` of
/// `TraceStats`: it returns `None` if the bytes do not parse. The C++ parses
/// only when `args.success` is set. The callback runs in a posted task.
pub fn read_trace_stats(
    args: &GetTraceStatsCallbackArgs<'_>,
    parse_trace_stats: impl FnOnce(&[u8]) -> Option<TraceStats>,
    on_stats_callback: Box<dyn FnOnce(bool, f32, bool)>,
    task_runner: &TaskQueue,
) {
    let mut percent_full: f32 = 0.0;
    let mut data_lost = false;
    if args.success {
        if let Some(trace_stats) = parse_trace_stats(args.trace_stats_data) {
            // The C++ narrows the double to a float.
            percent_full = get_trace_buffer_usage(&trace_stats) as f32;
            data_lost = has_lost_data(&trace_stats);
        }
    }
    let success = args.success;
    task_runner.post(move || on_stats_callback(success, percent_full, data_lost));
}

/// The arguments of `ReadTraceCallback`: `ReadTraceCallbackArgs`.
pub struct ReadTraceCallbackArgs<'a> {
    pub data: &'a [u8],
    pub has_more: bool,
}

/// `ReadTraceAsJson()`. Splits the chunk into packets with `tokenizer`, and
/// sends the bytes of the packets to `on_data_callback`, if there are any. When
/// no more data comes, `on_data_complete_callback` runs.
pub fn read_trace_as_json(
    args: &ReadTraceCallbackArgs<'_>,
    tokenizer: &Rc<RefCell<TracePacketTokenizer>>,
    on_data_callback: Box<dyn FnOnce(Vec<u8>)>,
    on_data_complete_callback: Box<dyn FnOnce()>,
    task_runner: &TaskQueue,
) {
    if !args.data.is_empty() {
        let packets = tokenizer.borrow_mut().parse(args.data);
        // The slices of the packets, in order, are the data.
        let data_string: Vec<u8> = packets
            .iter()
            .flat_map(|packet| packet.raw_bytes_for_testing())
            .collect();
        if !data_string.is_empty() {
            task_runner.post(move || on_data_callback(data_string));
        }
    }
    if !args.has_more {
        task_runner.post(on_data_complete_callback);
    }
}

/// `ReadTraceAsProtobuf()`: sends the chunk as it is.
pub fn read_trace_as_protobuf(
    args: &ReadTraceCallbackArgs<'_>,
    on_data_callback: Box<dyn FnOnce(Vec<u8>)>,
    on_data_complete_callback: Box<dyn FnOnce()>,
    task_runner: &TaskQueue,
) {
    if !args.data.is_empty() {
        let data_string = args.data.to_vec();
        task_runner.post(move || on_data_callback(data_string));
    }
    if !args.has_more {
        task_runner.post(on_data_complete_callback);
    }
}

/// `perfetto::protos::gen::TrackEventCategory`, by name. The name is the key
/// that the categories are merged by.
pub trait TrackEventCategoryLike {
    /// The `name()` of the category.
    fn name(&self) -> &str;
}

/// The fields of `perfetto::protos::gen::TracingServiceState::DataSource` that
/// are read: the name and the raw track event descriptor of `ds_descriptor`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataSourceDescriptor {
    pub name: String,
    pub track_event_descriptor_raw: Vec<u8>,
}

/// The protocol buffer parsers that the caller supplies, since the Perfetto
/// protocol buffers are not in any crate.
pub trait TracingServiceStateParser<C: TrackEventCategoryLike + Clone> {
    /// `TracingServiceState::ParseFromArray()`: the data sources, or `None`
    /// when the bytes do not parse.
    fn parse_service_state(&self, data: &[u8]) -> Option<Vec<DataSourceDescriptor>>;

    /// `TrackEventDescriptor::ParseFromString()`: the available categories, or
    /// `None` when the bytes do not parse.
    fn parse_track_event_descriptor(&self, raw: &[u8]) -> Option<Vec<C>>;
}

/// `GetTrackEventCategoriesFromData()`. Returns the categories of the
/// `track_event` data source, one per name (the first one wins), sorted by
/// name. Returns no categories if the state does not parse.
pub fn get_track_event_categories_from_data<C, P>(parser: &P, service_state_data: &[u8]) -> Vec<C>
where
    C: TrackEventCategoryLike + Clone,
    P: TracingServiceStateParser<C> + ?Sized,
{
    let Some(data_sources) = parser.parse_service_state(service_state_data) else {
        return Vec::new();
    };

    let mut category_map: BTreeMap<String, C> = BTreeMap::new();
    for ds in &data_sources {
        if ds.name == "track_event" && !ds.track_event_descriptor_raw.is_empty() {
            if let Some(categories) =
                parser.parse_track_event_descriptor(&ds.track_event_descriptor_raw)
            {
                for category in categories {
                    category_map
                        .entry(category.name().to_string())
                        .or_insert(category);
                }
            }
        }
    }
    category_map.into_values().collect()
}

/// `perfetto::TracingSession::QueryServiceStateCallbackArgs`.
pub struct QueryServiceStateCallbackArgs {
    /// Whether the query succeeded.
    pub success: bool,
    /// The serialised `TracingServiceState`.
    pub service_state_data: Vec<u8>,
}

/// The calls of `perfetto::TracingSession` that `QueryTrackEventCategories()`
/// makes. The Perfetto SDK is not in the tree, so the caller supplies it.
pub trait TracingSession {
    /// `QueryServiceState()`. The callback runs once the state is known.
    fn query_service_state(&self, callback: Box<dyn FnOnce(QueryServiceStateCallbackArgs)>);
}

/// `QueryTrackEventCategories()`. Asks `session` for its service state, and
/// posts `callback` on `task_runner` with the track event categories. The
/// session is kept alive until the query has completed, as the C++
/// `QueryContext` does.
pub fn query_track_event_categories<C>(
    session: Rc<dyn TracingSession>,
    parser: Rc<dyn TracingServiceStateParser<C>>,
    callback: Box<dyn FnOnce(Vec<C>)>,
    task_runner: &TaskQueue,
) where
    C: TrackEventCategoryLike + Clone + 'static,
{
    let tasks = task_runner.clone();
    let query_session = session.clone();
    query_session.query_service_state(Box::new(move |args| {
        // Held until the callback has run, then dropped with the closure.
        let _session = session;
        let categories = if args.success {
            get_track_event_categories_from_data(&*parser, &args.service_state_data)
        } else {
            Vec::new()
        };
        tasks.post(move || callback(categories));
    }));
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    fn stats(buffers: &[BufferStats]) -> TraceStats {
        TraceStats {
            buffer_stats: buffers.to_vec(),
        }
    }

    #[test]
    fn usage_is_the_fraction_of_the_buffers_in_use() {
        let usage = get_trace_buffer_usage(&stats(&[BufferStats {
            bytes_written: 100,
            bytes_read: 20,
            bytes_overwritten: 10,
            padding_bytes_written: 5,
            padding_bytes_cleared: 5,
            buffer_size: 200,
            ..BufferStats::default()
        }]));
        assert_eq!(usage, 70.0 / 200.0);
    }

    #[test]
    fn no_buffers_is_zero_usage() {
        assert_eq!(get_trace_buffer_usage(&stats(&[])), 0.0);
        assert!(!has_lost_data(&stats(&[])));
    }

    #[test]
    fn each_loss_counter_marks_data_as_lost() {
        let base = BufferStats::default();
        assert!(!has_lost_data(&stats(&[base])));
        assert!(has_lost_data(&stats(&[BufferStats {
            chunks_overwritten: 1,
            ..base
        }])));
        assert!(has_lost_data(&stats(&[BufferStats {
            chunks_discarded: 1,
            ..base
        }])));
        assert!(has_lost_data(&stats(&[BufferStats {
            abi_violations: 1,
            ..base
        }])));
        assert!(has_lost_data(&stats(&[BufferStats {
            trace_writer_packet_loss: 1,
            ..base
        }])));
    }

    #[test]
    fn usage_wraps_as_the_unsigned_arithmetic_does() {
        // bytes_read larger than bytes_written wraps, and the sum wraps back.
        let usage = get_trace_buffer_usage(&stats(&[BufferStats {
            bytes_written: 0,
            bytes_read: 1,
            buffer_size: 1,
            ..BufferStats::default()
        }]));
        assert_eq!(usage, u64::MAX as f64);
    }

    struct FakeParser;

    #[derive(Clone, Debug, PartialEq)]
    struct Category(&'static str);

    impl TrackEventCategoryLike for Category {
        fn name(&self) -> &str {
            self.0
        }
    }

    impl TracingServiceStateParser<Category> for FakeParser {
        fn parse_service_state(&self, data: &[u8]) -> Option<Vec<DataSourceDescriptor>> {
            // The test encodes the data sources as one name per line.
            if data == b"bad" {
                return None;
            }
            let text = std::str::from_utf8(data).ok()?;
            Some(
                text.lines()
                    .map(|line| DataSourceDescriptor {
                        name: line.to_string(),
                        track_event_descriptor_raw: if line == "track_event" {
                            b"raw".to_vec()
                        } else {
                            Vec::new()
                        },
                    })
                    .collect(),
            )
        }

        fn parse_track_event_descriptor(&self, raw: &[u8]) -> Option<Vec<Category>> {
            if raw == b"raw" {
                Some(vec![Category("b"), Category("a"), Category("b")])
            } else {
                None
            }
        }
    }

    #[test]
    fn categories_are_merged_by_name_and_sorted() {
        let categories = get_track_event_categories_from_data(&FakeParser, b"track_event\nother");
        assert_eq!(categories, vec![Category("a"), Category("b")]);
    }

    #[test]
    fn unparsable_state_gives_no_categories() {
        assert!(get_track_event_categories_from_data(&FakeParser, b"bad").is_empty());
    }

    #[test]
    fn trace_stats_callback_runs_in_a_task() {
        let tasks = TaskQueue::default();
        let got = Rc::new(RefCell::new(None));
        let got_for_callback = got.clone();
        let args = GetTraceStatsCallbackArgs {
            success: true,
            trace_stats_data: b"stats",
        };
        read_trace_stats(
            &args,
            |_| {
                Some(TraceStats {
                    buffer_stats: vec![BufferStats {
                        bytes_written: 50,
                        buffer_size: 100,
                        chunks_discarded: 1,
                        ..BufferStats::default()
                    }],
                })
            },
            Box::new(move |success, percent, lost| {
                *got_for_callback.borrow_mut() = Some((success, percent, lost));
            }),
            &tasks,
        );
        assert!(got.borrow().is_none(), "the callback waits for its task");
        tasks.run_until_idle();
        assert_eq!(*got.borrow(), Some((true, 0.5, true)));
    }

    #[test]
    fn failed_stats_do_not_parse() {
        let tasks = TaskQueue::default();
        let parsed = Rc::new(RefCell::new(false));
        let parsed_for_parser = parsed.clone();
        let got = Rc::new(RefCell::new(None));
        let got_for_callback = got.clone();
        let args = GetTraceStatsCallbackArgs {
            success: false,
            trace_stats_data: b"",
        };
        read_trace_stats(
            &args,
            move |_| {
                *parsed_for_parser.borrow_mut() = true;
                None
            },
            Box::new(move |success, percent, lost| {
                *got_for_callback.borrow_mut() = Some((success, percent, lost));
            }),
            &tasks,
        );
        tasks.run_until_idle();
        assert!(!*parsed.borrow());
        assert_eq!(*got.borrow(), Some((false, 0.0, false)));
    }

    #[test]
    fn protobuf_chunks_are_sent_and_completion_follows_the_last_chunk() {
        let tasks = TaskQueue::default();
        let data = Rc::new(RefCell::new(Vec::new()));
        let data_for_callback = data.clone();
        let completed = Rc::new(RefCell::new(0));
        let completed_for_callback = completed.clone();
        let chunk = ReadTraceCallbackArgs {
            data: b"abc",
            has_more: true,
        };
        read_trace_as_protobuf(
            &chunk,
            Box::new(move |bytes| data_for_callback.borrow_mut().extend(bytes)),
            Box::new(move || *completed_for_callback.borrow_mut() += 1),
            &tasks,
        );
        tasks.run_until_idle();
        assert_eq!(*data.borrow(), b"abc".to_vec());
        assert_eq!(*completed.borrow(), 0);

        let last = ReadTraceCallbackArgs {
            data: b"",
            has_more: false,
        };
        let completed_for_last = completed.clone();
        read_trace_as_protobuf(
            &last,
            Box::new(|_| {}),
            Box::new(move || *completed_for_last.borrow_mut() += 1),
            &tasks,
        );
        tasks.run_until_idle();
        assert_eq!(*completed.borrow(), 1);
    }

    struct FakeSession {
        success: bool,
        data: Vec<u8>,
    }

    impl TracingSession for FakeSession {
        fn query_service_state(&self, callback: Box<dyn FnOnce(QueryServiceStateCallbackArgs)>) {
            callback(QueryServiceStateCallbackArgs {
                success: self.success,
                service_state_data: self.data.clone(),
            });
        }
    }

    #[test]
    fn query_posts_the_categories_of_the_state() {
        let tasks = TaskQueue::default();
        let got: Rc<RefCell<Option<Vec<Category>>>> = Rc::new(RefCell::new(None));
        let got_for_callback = got.clone();
        query_track_event_categories(
            Rc::new(FakeSession {
                success: true,
                data: b"track_event\nother".to_vec(),
            }),
            Rc::new(FakeParser),
            Box::new(move |categories| *got_for_callback.borrow_mut() = Some(categories)),
            &tasks,
        );
        assert!(got.borrow().is_none(), "the callback waits for its task");
        tasks.run_until_idle();
        assert_eq!(*got.borrow(), Some(vec![Category("a"), Category("b")]));
    }

    #[test]
    fn failed_query_posts_no_categories() {
        let tasks = TaskQueue::default();
        let got: Rc<RefCell<Option<Vec<Category>>>> = Rc::new(RefCell::new(None));
        let got_for_callback = got.clone();
        query_track_event_categories(
            Rc::new(FakeSession {
                success: false,
                data: b"track_event".to_vec(),
            }),
            Rc::new(FakeParser),
            Box::new(move |categories| *got_for_callback.borrow_mut() = Some(categories)),
            &tasks,
        );
        tasks.run_until_idle();
        assert_eq!(*got.borrow(), Some(Vec::new()));
    }

    #[test]
    fn empty_json_chunk_sends_nothing() {
        let tasks = TaskQueue::default();
        let tokenizer = Rc::new(RefCell::new(TracePacketTokenizer::new()));
        let sent = Rc::new(RefCell::new(Vec::new()));
        let sent_for_callback = sent.clone();
        let empty = ReadTraceCallbackArgs {
            data: b"",
            has_more: true,
        };
        read_trace_as_json(
            &empty,
            &tokenizer,
            Box::new(move |bytes| sent_for_callback.borrow_mut().push(bytes)),
            Box::new(|| {}),
            &tasks,
        );
        tasks.run_until_idle();
        assert!(sent.borrow().is_empty());
    }
}
