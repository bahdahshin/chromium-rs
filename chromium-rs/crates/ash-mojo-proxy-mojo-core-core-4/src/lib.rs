// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the Mojo core in Chromium OS (ash): the handle table, the
//! dispatchers for invitations and message pipes, and the node channel.
//!
//! Covers these C++ files, all under
//! `chromeos/ash/components/mojo_proxy/mojo_core/core/`:
//! - `handle_signals_state.h`
//! - `handle_table.h`, `handle_table.cc`
//! - `invitation_dispatcher.h`, `invitation_dispatcher.cc`
//! - `message_pipe_dispatcher.h`, `message_pipe_dispatcher.cc`
//! - `node_channel.h`, `node_channel.cc`
//!
//! The `.cc` and `.h` pairs are split into modules of the same names:
//! `handle_signals_state`, `handle_table`, `invitation_dispatcher`,
//! `message_pipe_dispatcher` and `node_channel`. The shared values from the
//! public C headers are in `types`. The part of `dispatcher.h` that the
//! table uses is in `dispatcher`. The ports-layer types that the dispatchers
//! call are in `ports`. None of those files are in this slice. The caller
//! supplies them through the traits in `ports` and `node_channel`.
//!
//! ## Not ported
//!
//! - `dispatcher.h`, `dispatcher.cc`: only the table-facing part is in
//!   `dispatcher`. The other virtual methods of the base class are
//!   implemented as inherent methods on the concrete dispatchers. The base
//!   class defaults for transit are kept.
//! - `handle_table.cc`, `OnMemoryDump`: the `MemoryDumpProvider` registration
//!   and the creation of the allocator dump are not ported. The counts and
//!   the row names are (`HandleTable::memory_dump_entries`).
//! - `handle_table.h`, `GetLock()`: replaced by `&mut self`. See the
//!   differences below.
//! - `invitation_dispatcher.cc`, the `Core::Get()` calls: these go through
//!   `NodeHost`, which the caller implements.
//! - `message_pipe_dispatcher.cc`: `WatcherSet` and the watcher dispatcher
//!   are in other files. They are taken through `ports::WatcherSet` and
//!   `NodeHost::Watcher`. Tracing (`TRACE_EVENT`, perfetto flows), `DVLOG`
//!   and the debug-only `PeekSizeMessageFilter` are not ported. So is
//!   `AssertNotExtractingHandlesFromMessage`. The `RequestContext` DCHECK in
//!   `OnPortStatusChanged` is not checked.
//! - `node_channel.cc`, Windows only: `RELAY_EVENT_MESSAGE`,
//!   `EVENT_MESSAGE_FROM_RELAY`, `RelayEventMessage`,
//!   `EventMessageFromRelay`, the Windows branches of `AddBrokerClient` and
//!   `ADD_BROKER_CLIENT` handling, and the handle release in the relay.
//! - `node_channel.cc`, the channel itself: `Channel::Create`,
//!   `Channel::Message::Deserialize` (the byte framing is in the transport),
//!   `BrokerHost` (its class is in `broker_host.cc`), `ConnectionParams`, the
//!   IO task runner, and `base::Process` (here a process is a `u32` id).
//! - `node_channel.cc`, `RequestContext` in the receive path. It is
//!   a tracing and task-source marker only.
//! - `node_channel.cc`, `InitializeLocalCapabilities`: the C++ body only
//!   returns early when capabilities are not advertised. Nothing else is done,
//!   so the Rust constructor does nothing. The early return is kept in
//!   `set_local_capabilities`.
//!
//! ## Tests not ported
//!
//! No test in `node_channel_unittest.cc` is left out. Both are ported with a
//! fake transport in place of the real IO thread and platform channel:
//! - `NodeChannelTest.DestructionIsSafe`: the C++ test races a message
//!   against teardown on the IO thread. The port runs the same steps, and the
//!   fake delivers only when pumped. It checks that the peer gets the
//!   disconnect and that the delegate is called. The race itself is not
//!   reproduced.
//! - `NodeChannelTest.MessagesCannotBeSmallerThanOldestVersion`: the expected
//!   values are the C++ ones. The port also checks that the malformed message
//!   reaches the delegate as a channel error. That follows from the C++ code,
//!   and the C++ test does not check it.
//!
//! The other tests in each module were written from the C++ logic. The C++
//! slice has no tests for them.
//!
//! ## Differences from the C++
//!
//! - Locks: `HandleTable` takes `&mut self`, where C++ takes a lock. The
//!   dispatchers use a `Mutex` for the state that `signal_lock_` guards. The
//!   flags that C++ reads without the lock (`in_transit`, `port_closed`) are
//!   atomics.
//! - Ports: a `PortRef` is only the port's name. The `NodeHost` finds the
//!   port by name. The C++ reference keeps the port alive, and nothing here
//!   depends on that.
//! - Byte order: the wire fields are little-endian. C++ uses native order,
//!   which is little-endian on every ChromeOS target. A big-endian host would
//!   differ.
//! - Invalid handles: a `PlatformHandle` that may be invalid is an
//!   `Option<Handle>` here, with `None` for invalid.
//! - Capacity: `Channel::Message` has a capacity hint that the code only uses
//!   for allocation. It is not kept.
//! - DCHECK and CHECK: DCHECKs are not checked. The CHECKs in
//!   `SetLocalCapabilities` and `SetRemoteProcessHandle` return an error
//!   instead of stopping the process. The CHECKs on port state in
//!   `GetHandleSignalsStateNoLock` and `QueryQuota` return the empty or
//!   invalid result. `NOTREACHED` branches return `MOJO_RESULT_INTERNAL`.
//! - `CancelTransit` on a missing entry: the C++ expects one. Here the busy
//!   reset is skipped, and the dispatcher's own cancel still runs.
//! - Event messages: `CreateEventMessage` is a message with the payload area
//!   zeroed. The caller fills it with `get_event_message_data`. The received
//!   event keeps the header in its payload, as in C++.
//! - Failed transit: `begin_transit` leaves the earlier handles busy when a
//!   later one is refused, and returns them in the output list. The caller
//!   must then call `cancel_transit`, as the C++ callers do.
//! - The channel's delegate is a `Weak` reference from the transport. The C++
//!   channel holds a raw pointer. A dropped node channel is shut down on drop.
//! - The owner of a node channel is told about a channel error with a
//!   reference to the channel. C++ passes the pointer.

pub mod dispatcher;
pub mod handle_signals_state;
pub mod handle_table;
pub mod invitation_dispatcher;
pub mod message_pipe_dispatcher;
pub mod node_channel;
pub mod ports;
pub mod types;
