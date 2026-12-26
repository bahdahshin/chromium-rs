// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files from `chromeos/ash/components`:
//!
//! - `mojo_proxy/mojo_core/core/ports/event.h` and `event.cc`,
//!   `message_queue.h` and `message_queue.cc`, `port.h` and `port.cc`,
//!   `port_ref.h` and `port_ref.cc`, `node_delegate.h`,
//!   `mojo_proxy/mojo_core/public/cpp/platform/platform_handle_internal.h`
//! - `multidevice/beacon_seed.h` and `.cc`, `multidevice/software_feature.h` and `.cc`,
//!   `multidevice/software_feature_state.h` and `.cc`, `multidevice/remote_device.h`
//!   and `.cc`, `multidevice/remote_device_ref.h` and `.cc`
//! - `network/enterprise_managed_metadata_store.h` and `.cc`,
//!   `network/network_configuration_observer.h` and `.cc`
//! - `timer_factory/timer_factory.h`
//!
//! Unit tests of the slice: `multidevice/remote_device_ref_unittest.cc`, with
//! `RemoteDeviceRefTest.TestFields` and `RemoteDeviceRefTest.TestCopyAndAssign`,
//! are ported in `remote_device_ref.rs`.
//!
//! ## Not ported
//!
//! - The `Port` lock and `PortLocker` are in `port_locker.h` and `port_locker.cc`, which
//!   are not in this slice. [`port::SharedPort`] is the lock that they take.
//! - `Port::AssertLockAcquired()` is [`port::assert_lock_acquired`]. It takes the guard
//!   of the port's mutex, and does nothing, since a guard exists only while the lock is
//!   held. It cannot check the lock itself.
//! - `beacon_seed.cc` writes the time with `base::TimeFormatShortDateAndTimeWithTimeZone`,
//!   which depends on the locale and is not in `chromium-base`. The caller supplies it
//!   as [`beacon_seed::TimeFormatter`].
//! - `software_feature.cc` uses `NOTREACHED()` for `UNKNOWN_FEATURE` and for numbers
//!   that are not features. The Rust version returns `None` for these values.
//! - `timer_factory.h` returns `base::OneShotTimer`, which is not in `chromium-base`.
//!   The timer type is the associated type `TimerFactory::OneShotTimer`.
//! - `base::CheckedObserver`, the base class of `NetworkConfigurationObserver`, is not
//!   ported. Observer lists in `chromium-base` hold observers weakly.
//! - The leak log in `~MessageQueue`, which is written only in builds with `DCHECK`s on,
//!   is not ported.
//! - `event.h` and `event.cc`: `MOJO_LEGACY_BACKWARDS_COMPAT` is not defined, so the
//!   header has `from_port` and `control_sequence_num`. The `static_assert`s on sizes are
//!   `const` assertions in `event.rs`.
//!
//! ## Tests not ported
//!
//! - No other C++ test in this slice is ported, as there are none besides
//!   `remote_device_ref_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `Event` is an enum over the event types, and each variant holds the struct of
//!   its type. `ScopedEvent` is a `Box<Event>`. `Event::Cast<T>` is
//!   [`event::Event::cast`], which gives the event back if it has another type,
//!   where the C++ cast is unchecked.
//! - `Event::Serialize` returns a `Vec<u8>` instead of writing into a caller buffer.
//!   Integers are little-endian.
//! - Deserialization checks every length before it reads, and it allocates for the
//!   ports of a user message only after checking the count against the length of the
//!   buffer. A byte that is not zero is read as `peer_closed == true` and is written
//!   back as `1`, since a Rust `bool` must be `0` or `1`.
//! - `UserMessageEvent::GetMessage<T>` is [`event::UserMessageEvent::get_message`].
//!   Rust cannot cast a trait object to a concrete type, so it checks the type info and
//!   returns the trait object. `TypeInfo` in `chromeos-ash-s3` is a zero-sized type, so
//!   two distinct statics of it may share an address. The check can then accept a
//!   message of another type. The type info check is only as good as that address.
//! - `NotifyWillBeRoutedExternally()` returns `None` where the C++ `DCHECK` on the
//!   message fails.
//! - `MessageQueue::AcceptMessage` and `Port::TakePendingMessages`: the heap is a
//!   `BinaryHeap`. Its order is not the order of the C++ `std::push_heap`, and the messages
//!   returned by `take_all_messages` and `take_pending_messages` come in heap order, which
//!   the C++ code does not specify either. Messages are still delivered in sequence order.
//! - `Port::NextEvent` and `MessageQueue::GetNextMessage` return an `Option` instead of
//!   writing into out-parameters.
//! - `Port` fields are public, as the C++ struct is. The C++ lock, `Port::lock_`, is the
//!   mutex of the [`port::SharedPort`].
//! - [`port::SharedPort`] is not `Send` or `Sync`, because a [`port::Port`] holds
//!   `UserMessage` trait objects, and `chromeos-ash-s3` does not give that trait a `Send`
//!   bound. A port therefore cannot yet be moved to another thread. Its test shares
//!   one port on one thread only.
//! - `PortRef::port()` is public, because `PortLocker` is not in this crate.
//! - `PlatformHandleInternal` is a unit struct with two associated functions.
//! - `RemoteDeviceRef`'s constructor is public, and so is `get_remote_device`. The C++
//!   friends that use them are not in this crate.
//! - `RemoteDevice::RemoteDevice(...)` with ten parameters is the struct literal
//!   `RemoteDevice { ... }`, which has the same fields.
//! - `public_key` and `persistent_symmetric_key` are `Vec<u8>`, since they are binary
//!   data. The names and e-mail addresses are `String`s, because the protocol buffers
//!   that fill them hold UTF-8. `RemoteDeviceRef::truncate_device_id_for_logs` takes a
//!   `&str`, and the cut is made by byte. Device IDs are base64, which is ASCII, so no
//!   character is cut; a cut through a multi-byte character would be replaced by U+FFFD.
//! - `FromCryptAuthV2SeedRepeatedPtrField` takes a slice, because a repeated field is a
//!   slice here.
//! - `operator<<` for `BeaconSeed` is `BeaconSeed::log_string`, which takes the time
//!   formatter. `SoftwareFeature` and `SoftwareFeatureState` implement `Display`.
//! - `Event::set_port_name`, `set_from_port` and `set_control_sequence_num` take
//!   `&mut self`, as the C++ setters change the event.

pub mod beacon_seed;
pub mod enterprise_managed_metadata_store;
pub mod event;
pub mod message_queue;
pub mod network_configuration_observer;
pub mod node_delegate;
pub mod platform_handle_internal;
pub mod port;
pub mod port_ref;
pub mod remote_device;
pub mod remote_device_ref;
pub mod software_feature;
pub mod software_feature_state;
pub mod timer_factory;
