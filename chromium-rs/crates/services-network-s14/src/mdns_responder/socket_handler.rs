// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `MdnsResponderManager::SocketHandler` and
//! `MdnsResponderManager::SocketHandler::ResponseScheduler` of
//! `services/network/mdns_responder.cc`: the reads and sends of one interface,
//! and the rate limiting of its responses.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use net_base_s1::ip_address::IPAddress;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_IO_PENDING, OK};
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer, IOBufferWithSize, VectorIOBuffer};
use net_cert_s2::dns_protocol::MAX_MULTICAST_SIZE;
use net_dns_14::record_rdata::KnownRecordRdata;
use net_dns_s3::dns_response::DnsResponse;
use net_dns_s4::dns_query::DnsQuery;
use net_dns_s4::mdns_client::DatagramServerSocket;

use super::{ManagerCore, MdnsResponseSendOption, ResponseClass};

/// RFC 6762, Section 6: the multicast of responses of the same record on an
/// interface must be at least one second apart on that interface.
const MIN_INTERVAL_BETWEEN_SAME_RECORD: TimeDelta = TimeDelta::from_secs(1);
/// RFC 6762, Section 6: the minimum interval between mDNS responses on an
/// interface, for the responses that are rate limited per response.
const MIN_INTERVAL_BETWEEN_MDNS_RESPONSES: TimeDelta = TimeDelta::from_secs(1);
/// Maximum number of retries for the same response due to send failure.
const MAX_MDNS_RESPONSE_RETRIES: u8 = 2;
/// The capacity of the send queue for packets blocked by an incomplete send.
const SEND_QUEUE_CAPACITY: usize = 100;
/// Maximum delay allowed for per-response rate-limited responses.
const MAX_SCHEDULED_DELAY: TimeDelta = TimeDelta::from_secs(10);

/// `ResponseScheduler::RateLimitScheme`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RateLimitScheme {
    /// The next response will be sent at least after
    /// `MIN_INTERVAL_BETWEEN_MDNS_RESPONSES` since the last response that is
    /// rate limited by the per-response scheme.
    PerResponse,
    /// The delay of the response from the last one that is rate limited by the
    /// per-record scheme is the maximum delay of all its records (names).
    PerRecord,
    /// The response is sent immediately.
    NoLimit,
}

/// `PendingPacket`: a packet with the time from which it may be sent. Packets
/// with the earlier ready time come first. Packets with the same time come in
/// the order they were queued.
pub(super) struct PendingPacket {
    pub(super) buf: Rc<IOBufferWithSize>,
    pub(super) option: Rc<MdnsResponseSendOption>,
    pub(super) send_ready_time: TimeTicks,
    seq: u64,
}

impl PartialEq for PendingPacket {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for PendingPacket {}

impl PartialOrd for PendingPacket {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PendingPacket {
    /// `operator<` of the C++ struct is `>` on the ready time. The heap is a
    /// max-heap, so the packet that is ready first is the greatest here.
    fn cmp(&self, other: &Self) -> Ordering {
        (other.send_ready_time, other.seq).cmp(&(self.send_ready_time, self.seq))
    }
}

/// `MdnsResponderManager::SocketHandler`: reads and sends the mDNS packets of
/// one interface.
pub(super) struct SocketHandler {
    id: u16,
    pub(super) scheduler: Rc<RefCell<ResponseScheduler>>,
    socket: RefCell<Box<dyn DatagramServerSocket>>,
    /// The manager that owns this handler. It may be gone during shutdown.
    manager: Weak<ManagerCore>,
    multicast_addr: RefCell<IPEndPoint>,
}

impl SocketHandler {
    /// `SocketHandler(id, socket, manager)`.
    pub(super) fn new(
        id: u16,
        socket: Box<dyn DatagramServerSocket>,
        manager: Weak<ManagerCore>,
        tick_clock: TaskQueue,
    ) -> Rc<SocketHandler> {
        Rc::new_cyclic(|weak_self| {
            let scheduler = Rc::new(RefCell::new(ResponseScheduler::new(
                weak_self.clone(),
                tick_clock,
            )));
            SocketHandler {
                id,
                scheduler,
                socket: RefCell::new(socket),
                manager,
                multicast_addr: RefCell::new(IPEndPoint::default()),
            }
        })
    }

    /// `Start()`: binds the group address and starts the read loop. Returns OK
    /// if the read loop is running, or else the error.
    pub(super) fn start(self: &Rc<Self>) -> i32 {
        let local = self.socket.borrow().get_local_address();
        let end_point = match local {
            Ok(end_point) => end_point,
            Err(rv) => return rv,
        };
        let family = end_point.get_family();
        *self.multicast_addr.borrow_mut() =
            net_cert_s2::util::get_mdns_group_end_point(family).unwrap_or_default();
        let result = self.do_read_loop();
        if result == ERR_IO_PENDING {
            // An in-progress read loop is considered a completed start.
            return OK;
        }
        result
    }

    pub(super) fn id(&self) -> u16 {
        self.id
    }

    /// `Send`: schedules the packet on this interface. Returns true if it is
    /// scheduled.
    pub(super) fn send(
        &self,
        buf: Rc<IOBufferWithSize>,
        option: Rc<MdnsResponseSendOption>,
    ) -> bool {
        ResponseScheduler::schedule_next_send(&self.scheduler, buf, option)
    }

    /// `DoSend`: sends the packet now. Returns a net error code, or
    /// `ERR_IO_PENDING` if the send is in progress.
    pub(super) fn do_send(&self, pending: &PendingPacket) -> i32 {
        let data = pending.buf.span().to_vec();
        let address = self.multicast_addr.borrow().clone();
        let weak_scheduler = ResponseScheduler::get_weak_ptr(&self.scheduler);
        let packet = PendingPacket {
            buf: Rc::clone(&pending.buf),
            option: Rc::clone(&pending.option),
            send_ready_time: pending.send_ready_time,
            seq: pending.seq,
        };
        let callback = Box::new(move |result: i32| {
            if let Some(scheduler) = weak_scheduler.upgrade() {
                ResponseScheduler::on_response_sent(&scheduler, packet, result);
            }
        });
        self.socket.borrow_mut().send_to(&data, &address, callback)
    }

    /// `SetTickClockForTesting`.
    pub(super) fn set_tick_clock_for_testing(&self, tick_clock: TaskQueue) {
        self.scheduler
            .borrow_mut()
            .set_tick_clock_for_testing(tick_clock);
    }

    /// `DoReadLoop`: reads until a read is pending or fails. Returns
    /// `ERR_IO_PENDING` or a fatal error.
    fn do_read_loop(self: &Rc<Self>) -> i32 {
        loop {
            let buffer = Rc::new(FillOnceIOBuffer::new((MAX_MULTICAST_SIZE as usize) + 1));
            let size = buffer.size() as usize;
            let weak = Rc::downgrade(self);
            let callback_buffer = Rc::clone(&buffer);
            let read = self.socket.borrow_mut().recv_from(
                buffer.clone(),
                size,
                Box::new(move |result: i32, _addr: IPEndPoint| {
                    if let Some(handler) = weak.upgrade() {
                        handler.on_read(&callback_buffer, result);
                    }
                }),
            );
            let result = match read {
                Ok((bytes, _addr)) => i32::try_from(bytes).unwrap_or(i32::MAX),
                Err(code) => code,
            };
            // Process the synchronous return of the read.
            let result = self.handle_packet(&buffer, result);
            if result < 0 {
                return result;
            }
        }
    }

    /// `OnRead`: the completion of a read that was pending.
    fn on_read(self: &Rc<Self>, buffer: &FillOnceIOBuffer, result: i32) {
        let result = self.handle_packet(buffer, result);
        debug_assert_ne!(result, ERR_IO_PENDING);
        let result = if result >= 0 {
            self.do_read_loop()
        } else {
            result
        };
        if result == ERR_IO_PENDING {
            return;
        }
        let Some(manager) = self.manager.upgrade() else {
            return;
        };
        debug_assert!(manager.is_fatal_error(result));
        manager.on_socket_handler_read_error(self.id, result);
    }

    /// `HandlePacket`: handles the result of a read. Returns the effective
    /// result: a non-fatal error that is not `ERR_IO_PENDING` becomes OK.
    fn handle_packet(&self, buffer: &FillOnceIOBuffer, result: i32) -> i32 {
        if result == 0 || result == ERR_IO_PENDING {
            return result;
        }
        if result < 0 {
            return if super::is_fatal_error(result) {
                result
            } else {
                OK
            };
        }
        let Some(manager) = self.manager.upgrade() else {
            return result;
        };
        let bytes_read = result as usize;
        let data: Vec<u8> = buffer.span().get(..bytes_read).unwrap_or(&[]).to_vec();
        let io_buffer = VectorIOBuffer::new(data.clone());
        let mut query = DnsQuery::from_buffer(copy_to_io_buffer(&data));
        if query.parse(bytes_read) {
            manager.on_mdns_query_received(&query, self.id);
            return result;
        }
        let shared: Rc<dyn IOBuffer> = Rc::new(io_buffer);
        let mut response = DnsResponse::from_io_buffer(Rc::clone(&shared), bytes_read);
        if !response.init_parse_without_query(bytes_read) || response.answer_count() == 0 {
            return result;
        }
        // There could be multiple records for the same name in the response.
        let mut external_address_maps: BTreeMap<String, BTreeSet<IPAddress>> = BTreeMap::new();
        let packet = shared.span();
        let context = net_dns_s4::record_conversion::PacketContext::new(packet);
        let mut reader =
            net_dns_s4::record_conversion::PacketRecordReader::new(response.parser(), &context);
        let factory = net_dns_s4::record_conversion::PacketRdataFactory::new(&context);
        let features = chromium_base::feature::FeatureList::default();
        let answer_count = response.answer_count();
        let now = manager.clock_now();
        for _ in 0..answer_count {
            let offset = reader.offset();
            let Some(parsed_record) = create_record_parsed(&mut reader, &factory, &features, now)
            else {
                if offset == reader.offset() {
                    break;
                }
                continue;
            };
            if parsed_record.ttl() == 0 {
                continue;
            }
            // Only the address records are used.
            let address = match parsed_record.record_type() {
                net_dns_s4::record_conversion::ARecordRdata::TYPE => parsed_record
                    .rdata::<net_dns_s4::record_conversion::ARecordRdata>()
                    .map(|rdata| *rdata.inner().address()),
                net_dns_s4::record_conversion::AaaaRecordRdata::TYPE => parsed_record
                    .rdata::<net_dns_s4::record_conversion::AaaaRecordRdata>()
                    .map(|rdata| *rdata.inner().address()),
                _ => None,
            };
            if let Some(address) = address {
                let name = parsed_record.name().to_owned();
                external_address_maps
                    .entry(name)
                    .or_default()
                    .insert(address);
            }
        }
        manager.handle_address_name_conflict_if_any(&external_address_maps);
        result
    }
}

/// Copies bytes into a buffer of their own size.
fn copy_to_io_buffer(data: &[u8]) -> IOBufferWithSize {
    let mut buffer = IOBufferWithSize::new(data.len());
    buffer.span_mut().copy_from_slice(data);
    buffer
}

/// `ResponseScheduler`: applies the rate limiting to the packets of one
/// interface, and queues the ones that are not sent yet.
pub(super) struct ResponseScheduler {
    handler: Weak<SocketHandler>,
    tick_clock: TaskQueue,
    dispatch_timer: Option<TaskId>,
    next_available_time_for_name: BTreeMap<String, TimeTicks>,
    next_available_time_per_resp_sched: TimeTicks,
    send_pending: bool,
    send_queue: BinaryHeap<PendingPacket>,
    next_seq: u64,
}

impl ResponseScheduler {
    fn new(handler: Weak<SocketHandler>, tick_clock: TaskQueue) -> ResponseScheduler {
        let next_available_time_per_resp_sched = tick_clock.now_ticks();
        ResponseScheduler {
            handler,
            tick_clock,
            dispatch_timer: None,
            next_available_time_for_name: BTreeMap::new(),
            next_available_time_per_resp_sched,
            send_pending: false,
            send_queue: BinaryHeap::new(),
            next_seq: 0,
        }
    }

    /// `GetWeakPtr()`: a weak reference to the scheduler, which a posted send
    /// callback holds. It does nothing once the scheduler is gone.
    fn get_weak_ptr(this: &Rc<RefCell<ResponseScheduler>>) -> Weak<RefCell<ResponseScheduler>> {
        Rc::downgrade(this)
    }

    /// `SetTickClockForTesting`. Also resets the scheduler: the timer is stopped
    /// and the schedule starts from now.
    fn set_tick_clock_for_testing(&mut self, tick_clock: TaskQueue) {
        self.stop_timer();
        self.tick_clock = tick_clock;
        self.next_available_time_per_resp_sched = self.tick_clock.now_ticks();
        self.next_available_time_for_name.clear();
    }

    /// Stops the dispatch timer, if one is running.
    fn stop_timer(&mut self) {
        if let Some(id) = self.dispatch_timer.take() {
            self.tick_clock.cancel(id);
        }
    }

    /// `ScheduleNextSend`. Returns true if the send is scheduled on this
    /// interface.
    fn schedule_next_send(
        this: &Rc<RefCell<ResponseScheduler>>,
        buf: Rc<IOBufferWithSize>,
        option: Rc<MdnsResponseSendOption>,
    ) -> bool {
        {
            let mut scheduler = this.borrow_mut();
            if scheduler.send_queue.len() >= SEND_QUEUE_CAPACITY {
                return false;
            }
            let rate_limit_scheme = get_rate_limit_scheme_for_class(option.klass());
            let delay = if rate_limit_scheme == RateLimitScheme::NoLimit {
                // Responses that are sent without a limit have no delay.
                TimeDelta::ZERO
            } else {
                match scheduler.compute_response_delay_and_update_next_available_time(
                    rate_limit_scheme,
                    &option,
                ) {
                    Some(delay) => delay,
                    None => return false,
                }
            };
            let ready = scheduler.tick_clock.now_ticks() + delay;
            let seq = scheduler.next_seq;
            scheduler.next_seq += 1;
            scheduler.send_queue.push(PendingPacket {
                buf,
                option,
                send_ready_time: ready,
                seq,
            });
        }
        Self::dispatch_pending_packets(this);
        true
    }

    /// `ComputeResponseDelayAndUpdateNextAvailableTime`. Returns None if the
    /// delay exceeds `MAX_SCHEDULED_DELAY`, and then the next available time is
    /// not updated.
    fn compute_response_delay_and_update_next_available_time(
        &mut self,
        rate_limit_scheme: RateLimitScheme,
        option: &MdnsResponseSendOption,
    ) -> Option<TimeDelta> {
        let now = self.tick_clock.now_ticks();
        if rate_limit_scheme == RateLimitScheme::PerResponse {
            let delay = (self.next_available_time_per_resp_sched - now).max(TimeDelta::ZERO);
            if delay > MAX_SCHEDULED_DELAY {
                return None;
            }
            self.next_available_time_per_resp_sched =
                now + delay + MIN_INTERVAL_BETWEEN_MDNS_RESPONSES;
            return Some(delay);
        }
        debug_assert_eq!(rate_limit_scheme, RateLimitScheme::PerRecord);
        debug_assert!(!option.names_for_rate_limit().is_empty());
        let mut next_available_time_for_response = now;
        // The delay of a response is the maximum delay of the names it contains.
        for name in option.names_for_rate_limit() {
            let next = self
                .next_available_time_for_name
                .get(name)
                .copied()
                .unwrap_or_default();
            next_available_time_for_response = next_available_time_for_response.max(next);
        }
        let delay = (next_available_time_for_response - now).max(TimeDelta::ZERO);
        if delay > MAX_SCHEDULED_DELAY {
            return None;
        }
        for name in option.names_for_rate_limit() {
            self.next_available_time_for_name.insert(
                name.clone(),
                next_available_time_for_response + MIN_INTERVAL_BETWEEN_SAME_RECORD,
            );
        }
        Some(delay)
    }

    /// `OnResponseSent`: a send completed. A failed send is queued again, if it
    /// can be retried.
    fn on_response_sent(
        this: &Rc<RefCell<ResponseScheduler>>,
        mut pending: PendingPacket,
        result: i32,
    ) {
        {
            let mut scheduler = this.borrow_mut();
            scheduler.send_pending = false;
            if result < 0 && Self::can_be_retried_after_send_failure(&pending.option) {
                pending.option.increment_send_retries();
                let seq = scheduler.next_seq;
                scheduler.next_seq += 1;
                pending.seq = seq;
                scheduler.send_queue.push(pending);
            }
        }
        Self::dispatch_pending_packets(this);
    }

    /// `CanBeRetriedAfterSendFailure`.
    fn can_be_retried_after_send_failure(option: &MdnsResponseSendOption) -> bool {
        if option.num_send_retries_done() >= MAX_MDNS_RESPONSE_RETRIES {
            return false;
        }
        matches!(
            option.klass(),
            ResponseClass::Announcement | ResponseClass::Goodbye | ResponseClass::ProbeResolution
        )
    }

    /// `DispatchPendingPackets`: sends the packets that are due, in order. If
    /// the next one is not due, the dispatch timer is started for it.
    fn dispatch_pending_packets(this: &Rc<RefCell<ResponseScheduler>>) {
        loop {
            let next = {
                let mut scheduler = this.borrow_mut();
                if scheduler.send_pending {
                    return;
                }
                let Some(top) = scheduler.send_queue.peek() else {
                    return;
                };
                let now = scheduler.tick_clock.now_ticks();
                let next_send_ready_time = top.send_ready_time;
                if now >= next_send_ready_time {
                    let packet = scheduler.send_queue.pop();
                    match packet {
                        Some(packet) => Ok(packet),
                        None => return,
                    }
                } else {
                    // No packet is due. Start the timer to flush the queue later.
                    // Dropping the timer's task does nothing once this scheduler is
                    // gone, because the task holds a weak reference.
                    let time_to_next_packet = next_send_ready_time - now;
                    scheduler.stop_timer();
                    let weak = Rc::downgrade(this);
                    let id = scheduler
                        .tick_clock
                        .post_delayed(time_to_next_packet, move || {
                            if let Some(scheduler) = weak.upgrade() {
                                ResponseScheduler::dispatch_pending_packets(&scheduler);
                            }
                        });
                    scheduler.dispatch_timer = Some(id);
                    Err(())
                }
            };
            let Ok(packet) = next else {
                return;
            };
            let handler = this.borrow().handler.upgrade();
            let Some(handler) = handler else {
                return;
            };
            let rv = handler.do_send(&packet);
            if rv == ERR_IO_PENDING {
                this.borrow_mut().send_pending = true;
                return;
            }
            // A send that failed at once is dropped, as in C++ (VLOG only).
        }
    }
}

impl Drop for ResponseScheduler {
    fn drop(&mut self) {
        self.stop_timer();
    }
}

/// `GetRateLimitSchemeForClass`.
///
/// # Panics
///
/// If `klass` is `Unspecified`. The C++ `NOTREACHED()` stops the process too:
/// every response has a class before it is sent.
fn get_rate_limit_scheme_for_class(klass: ResponseClass) -> RateLimitScheme {
    match klass {
        ResponseClass::Announcement | ResponseClass::Goodbye => RateLimitScheme::PerResponse,
        ResponseClass::Negative | ResponseClass::RegularResolution => RateLimitScheme::PerRecord,
        ResponseClass::ProbeResolution => RateLimitScheme::NoLimit,
        ResponseClass::Unspecified => panic!("NOTREACHED: the response has no class"),
    }
}

/// The record parser for an incoming packet, as `RecordParsed::CreateFrom`
/// needs it. See `net_dns_s4::record_conversion`.
fn create_record_parsed(
    reader: &mut net_dns_s4::record_conversion::PacketRecordReader<'_, '_>,
    factory: &net_dns_s4::record_conversion::PacketRdataFactory<'_, '_>,
    features: &chromium_base::feature::FeatureList,
    now: chromium_base::time::Time,
) -> Option<net_dns_14::record_parsed::RecordParsed> {
    net_dns_14::record_parsed::RecordParsed::create_from(reader, factory, features, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limit_schemes_match_the_cpp_switch() {
        assert_eq!(
            get_rate_limit_scheme_for_class(ResponseClass::Announcement),
            RateLimitScheme::PerResponse
        );
        assert_eq!(
            get_rate_limit_scheme_for_class(ResponseClass::Goodbye),
            RateLimitScheme::PerResponse
        );
        assert_eq!(
            get_rate_limit_scheme_for_class(ResponseClass::Negative),
            RateLimitScheme::PerRecord
        );
        assert_eq!(
            get_rate_limit_scheme_for_class(ResponseClass::RegularResolution),
            RateLimitScheme::PerRecord
        );
        assert_eq!(
            get_rate_limit_scheme_for_class(ResponseClass::ProbeResolution),
            RateLimitScheme::NoLimit
        );
    }

    /// C++ `NOTREACHED()` ends the process, so a response without a class must
    /// not be sent with no rate limit.
    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn unspecified_class_is_not_sent_without_a_limit() {
        let _ = get_rate_limit_scheme_for_class(ResponseClass::Unspecified);
    }
}
