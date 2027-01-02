// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/shared_resource_scheduler.{h,cc}`.

use std::collections::{HashMap, VecDeque};

use chromeos_ash_s1::pa_log;
use chromeos_ash_s43::connection_priority::ConnectionPriority;
use chromeos_ash_s43::device_id_pair::DeviceIdPair;

/// The priorities in the order in which requests are taken out, highest first.
const ORDERED_PRIORITIES: [ConnectionPriority; 3] = [
    ConnectionPriority::High,
    ConnectionPriority::Medium,
    ConnectionPriority::Low,
];

/// The index of a priority in the queue array. The values of the enum are 1 to 3.
fn priority_index(priority: ConnectionPriority) -> usize {
    priority as usize - 1
}

/// Removes the first occurrence of `item` from `list`. Panics if it is absent,
/// as the C++ `NOTREACHED()` does.
fn remove_item_from_list(item: &DeviceIdPair, list: &mut VecDeque<DeviceIdPair>) {
    match list.iter().position(|candidate| candidate == item) {
        Some(index) => {
            list.remove(index);
        }
        None => panic!(
            "RemoveItemFromList(): Tried to remove an item from |list|, but that \
             item was not present. Item: {item}"
        ),
    }
}

/// Removes and returns the first item of `list`, or `None` if it is empty.
fn remove_first_item_from_list(list: &mut VecDeque<DeviceIdPair>) -> Option<DeviceIdPair> {
    list.pop_front()
}

/// Schedules requests to use a shared resource. Each request has one priority;
/// requests of a higher priority are taken out first, and requests of the same
/// priority in the order in which they were scheduled.
#[derive(Debug, Default)]
pub struct SharedResourceScheduler {
    /// One list of pending requests per priority, indexed by `priority_index`.
    /// Each list is ordered such that requests that should be processed first
    /// reside before requests that should be processed afterward.
    priority_to_queued_requests: [VecDeque<DeviceIdPair>; 3],

    /// The priority of each request.
    request_to_priority: HashMap<DeviceIdPair, ConnectionPriority>,
}

impl SharedResourceScheduler {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// Schedules a request to use a shared resource. Panics if the request is
    /// already scheduled.
    pub fn schedule_request(
        &mut self,
        request: &DeviceIdPair,
        connection_priority: ConnectionPriority,
    ) {
        if self.request_to_priority.contains_key(request) {
            panic!(
                "SharedResourceScheduler::ScheduleRequest(): Tried to schedule a \
                 request which was already scheduled. Request: {request}, Priority: \
                 {connection_priority}"
            );
        }

        self.priority_to_queued_requests[priority_index(connection_priority)]
            .push_back(request.clone());
        self.request_to_priority
            .insert(request.clone(), connection_priority);
    }

    /// Updates a previously-scheduled request to a new priority. Panics if the
    /// request is not scheduled.
    pub fn update_request_priority(
        &mut self,
        request: &DeviceIdPair,
        connection_priority: ConnectionPriority,
    ) {
        let Some(&old_priority) = self.request_to_priority.get(request) else {
            panic!(
                "SharedResourceScheduler::UpdateRequestPriority(): Tried to update \
                 priority for a request which was not scheduled. Request: {request}, \
                 Priority: {connection_priority}"
            );
        };

        if old_priority == connection_priority {
            pa_log!(
                Warning,
                "SharedResourceScheduler::UpdateRequestPriority(): Tried update \
                 priority for a request, but the request was already at that priority."
            );
            return;
        }

        // Remove the item from the old list.
        remove_item_from_list(
            request,
            &mut self.priority_to_queued_requests[priority_index(old_priority)],
        );

        // Add it to the new list.
        self.priority_to_queued_requests[priority_index(connection_priority)]
            .push_back(request.clone());

        // Update the priority map.
        self.request_to_priority
            .insert(request.clone(), connection_priority);
    }

    /// Removes a request from the scheduler. Panics if the request is not
    /// scheduled.
    pub fn remove_scheduled_request(&mut self, request: &DeviceIdPair) {
        let Some(&priority) = self.request_to_priority.get(request) else {
            panic!(
                "SharedResourceScheduler::RemoveScheduledRequest(): Tried to remove a \
                 scheduled request, but that request was not actually scheduled. \
                 Request: {request}"
            );
        };

        // Remove from the list in `priority_to_queued_requests`.
        let list_for_priority = &mut self.priority_to_queued_requests[priority_index(priority)];
        match list_for_priority
            .iter()
            .position(|candidate| candidate == request)
        {
            Some(index) => {
                list_for_priority.remove(index);
            }
            None => panic!(
                "SharedResourceScheduler::RemoveScheduledRequest(): Tried to remove a \
                 scheduled request, but that request was not present in \
                 priority_to_queued_requests_map_. Request: {request}"
            ),
        }

        // Remove from `request_to_priority`.
        if self.request_to_priority.remove(request).is_none() {
            panic!(
                "SharedResourceScheduler::RemoveScheduledRequest(): Tried to remove a \
                 scheduled request, but that request was not present in \
                 request_to_priority_map_. Request: {request}"
            );
        }
    }

    /// Returns the next scheduled request, or `None` if there are no requests
    /// scheduled. A request that is returned is removed from the scheduler.
    pub fn get_next_scheduled_request(&mut self) -> Option<(DeviceIdPair, ConnectionPriority)> {
        for priority in ORDERED_PRIORITIES {
            let Some(potential_request) = remove_first_item_from_list(
                &mut self.priority_to_queued_requests[priority_index(priority)],
            ) else {
                continue;
            };

            if self
                .request_to_priority
                .remove(&potential_request)
                .is_none()
            {
                panic!(
                    "SharedResourceScheduler::GetNextScheduledRequest(): Tried to remove \
                     request from request_to_priority_map_, but no request was present. \
                     Request: {potential_request}"
                );
            }

            return Some((potential_request, priority));
        }

        None
    }

    /// Returns the priority of the request which will next be returned by
    /// `get_next_scheduled_request`. Returns `None` if no requests are scheduled.
    pub fn get_highest_priority_of_scheduled_requests(&self) -> Option<ConnectionPriority> {
        ORDERED_PRIORITIES.into_iter().find(|&priority| {
            !self.priority_to_queued_requests[priority_index(priority)].is_empty()
        })
    }

    /// Returns true if no request is scheduled.
    pub fn empty(&self) -> bool {
        self.request_to_priority.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    /// The C++ `EXPECT_NOTREACHED_DEATH`: the call must end in a panic.
    fn expect_notreached_death(call: impl FnOnce()) {
        let result = catch_unwind(AssertUnwindSafe(call));
        assert!(result.is_err(), "expected the call to panic");
    }

    /// The C++ `TearDown()` checks, run at the end of each test.
    fn check_empty(scheduler: &mut SharedResourceScheduler) {
        assert!(scheduler.get_next_scheduled_request().is_none());
        assert!(scheduler
            .get_highest_priority_of_scheduled_requests()
            .is_none());
        assert!(scheduler.empty());
    }

    fn pair(remote: &str, local: &str) -> DeviceIdPair {
        DeviceIdPair::new(remote, local)
    }

    #[test]
    fn one_request() {
        let mut scheduler = SharedResourceScheduler::new();
        let pair = pair("remoteId", "localId");

        // Low priority.
        scheduler.schedule_request(&pair, ConnectionPriority::Low);
        assert_eq!(
            Some(ConnectionPriority::Low),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair, next.0);
        assert_eq!(ConnectionPriority::Low, next.1);
        assert!(scheduler
            .get_highest_priority_of_scheduled_requests()
            .is_none());
        assert!(scheduler.empty());

        // Medium priority.
        scheduler.schedule_request(&pair, ConnectionPriority::Medium);
        assert_eq!(
            Some(ConnectionPriority::Medium),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair, next.0);
        assert_eq!(ConnectionPriority::Medium, next.1);
        assert!(scheduler
            .get_highest_priority_of_scheduled_requests()
            .is_none());
        assert!(scheduler.empty());

        // High priority.
        scheduler.schedule_request(&pair, ConnectionPriority::High);
        assert_eq!(
            Some(ConnectionPriority::High),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair, next.0);
        assert_eq!(ConnectionPriority::High, next.1);
        assert!(scheduler
            .get_highest_priority_of_scheduled_requests()
            .is_none());
        assert!(scheduler.empty());

        // Schedule, then remove the request. Nothing should be returned when
        // get_next_scheduled_request() is called.
        scheduler.schedule_request(&pair, ConnectionPriority::Low);
        assert_eq!(
            Some(ConnectionPriority::Low),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());
        scheduler.remove_scheduled_request(&pair);
        assert!(scheduler.get_next_scheduled_request().is_none());
        assert!(scheduler
            .get_highest_priority_of_scheduled_requests()
            .is_none());
        assert!(scheduler.empty());

        // Add as low-priority, update to medium-priority.
        scheduler.schedule_request(&pair, ConnectionPriority::Low);
        assert_eq!(
            Some(ConnectionPriority::Low),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());
        scheduler.update_request_priority(&pair, ConnectionPriority::Medium);
        assert_eq!(
            Some(ConnectionPriority::Medium),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair, next.0);
        assert_eq!(ConnectionPriority::Medium, next.1);

        check_empty(&mut scheduler);
    }

    #[test]
    fn multiple_requests_one_priority() {
        let mut scheduler = SharedResourceScheduler::new();
        let pair_1 = pair("remoteId1", "localId1");
        let pair_2 = pair("remoteId2", "localId2");
        let pair_3 = pair("remoteId3", "localId3");
        let pair_4 = pair("remoteId4", "localId4");

        scheduler.schedule_request(&pair_1, ConnectionPriority::Low);
        scheduler.schedule_request(&pair_2, ConnectionPriority::Low);
        scheduler.schedule_request(&pair_3, ConnectionPriority::Low);
        scheduler.schedule_request(&pair_4, ConnectionPriority::Low);
        assert_eq!(
            Some(ConnectionPriority::Low),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // The requests should come out of the scheduler in the same order they were
        // added, since they are all the same priority.
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_1, next.0);
        assert_eq!(ConnectionPriority::Low, next.1);
        assert_eq!(
            Some(ConnectionPriority::Low),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_2, next.0);
        assert_eq!(ConnectionPriority::Low, next.1);
        assert_eq!(
            Some(ConnectionPriority::Low),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_3, next.0);
        assert_eq!(ConnectionPriority::Low, next.1);
        assert_eq!(
            Some(ConnectionPriority::Low),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_4, next.0);
        assert_eq!(ConnectionPriority::Low, next.1);

        check_empty(&mut scheduler);
    }

    #[test]
    fn multiple_requests_different_priorities() {
        let mut scheduler = SharedResourceScheduler::new();
        let pair_1 = pair("remoteId1", "localId1");
        let pair_2 = pair("remoteId2", "localId2");
        let pair_3 = pair("remoteId3", "localId3");

        // Add lower priorities first.
        scheduler.schedule_request(&pair_1, ConnectionPriority::Low);
        scheduler.schedule_request(&pair_2, ConnectionPriority::Medium);
        scheduler.schedule_request(&pair_3, ConnectionPriority::High);
        assert_eq!(
            Some(ConnectionPriority::High),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // Even though the high-priority request was added last, it should still be
        // the first to come out of the scheduler.
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_3, next.0);
        assert_eq!(ConnectionPriority::High, next.1);
        assert_eq!(
            Some(ConnectionPriority::Medium),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // Then the medium-priority request.
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_2, next.0);
        assert_eq!(ConnectionPriority::Medium, next.1);
        assert_eq!(
            Some(ConnectionPriority::Low),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // Last, the low-priority request.
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_1, next.0);
        assert_eq!(ConnectionPriority::Low, next.1);

        check_empty(&mut scheduler);
    }

    #[test]
    fn different_priorities_multiple_requests_per_priority() {
        let mut scheduler = SharedResourceScheduler::new();
        let pair_1 = pair("remoteId1", "localId1");
        let pair_2 = pair("remoteId2", "localId2");
        let pair_3 = pair("remoteId3", "localId3");
        let pair_4 = pair("remoteId4", "localId4");
        let pair_5 = pair("remoteId5", "localId5");
        let pair_6 = pair("remoteId6", "localId6");
        let pair_7 = pair("remoteId7", "localId7");
        let pair_8 = pair("remoteId8", "localId8");
        let pair_9 = pair("remoteId9", "localId9");

        scheduler.schedule_request(&pair_1, ConnectionPriority::Low);
        scheduler.schedule_request(&pair_2, ConnectionPriority::Medium);
        scheduler.schedule_request(&pair_3, ConnectionPriority::High);
        scheduler.schedule_request(&pair_4, ConnectionPriority::Low);
        scheduler.schedule_request(&pair_5, ConnectionPriority::Medium);
        scheduler.schedule_request(&pair_6, ConnectionPriority::High);
        scheduler.schedule_request(&pair_7, ConnectionPriority::Low);
        scheduler.schedule_request(&pair_8, ConnectionPriority::Medium);
        scheduler.schedule_request(&pair_9, ConnectionPriority::High);
        assert_eq!(
            Some(ConnectionPriority::High),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // First high-priority request first.
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_3, next.0);
        assert_eq!(ConnectionPriority::High, next.1);
        assert_eq!(
            Some(ConnectionPriority::High),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // Then, next high-priority request.
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_6, next.0);
        assert_eq!(ConnectionPriority::High, next.1);
        assert_eq!(
            Some(ConnectionPriority::High),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // Update pair_9 to be low-priority.
        scheduler.update_request_priority(&pair_9, ConnectionPriority::Low);
        assert_eq!(
            Some(ConnectionPriority::Medium),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // The first medium-priority request should be next.
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_2, next.0);
        assert_eq!(ConnectionPriority::Medium, next.1);
        assert_eq!(
            Some(ConnectionPriority::Medium),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // Update pair_5 to be low-priority.
        scheduler.update_request_priority(&pair_5, ConnectionPriority::Low);
        assert_eq!(
            Some(ConnectionPriority::Medium),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // Update pair_4 to be high-priority. It should be next out of the scheduler.
        scheduler.update_request_priority(&pair_4, ConnectionPriority::High);
        assert_eq!(
            Some(ConnectionPriority::High),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_4, next.0);
        assert_eq!(ConnectionPriority::High, next.1);
        assert_eq!(
            Some(ConnectionPriority::Medium),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // pair_8 is the last medium-priority request.
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_8, next.0);
        assert_eq!(ConnectionPriority::Medium, next.1);
        assert_eq!(
            Some(ConnectionPriority::Low),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // The first low-priority request should be next.
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_1, next.0);
        assert_eq!(ConnectionPriority::Low, next.1);
        assert_eq!(
            Some(ConnectionPriority::Low),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // Then, next low-priority request.
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_7, next.0);
        assert_eq!(ConnectionPriority::Low, next.1);
        assert_eq!(
            Some(ConnectionPriority::Low),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // Then, next low-priority request, which was updated to low midway.
        let next = scheduler.get_next_scheduled_request().unwrap();
        assert_eq!(pair_9, next.0);
        assert_eq!(ConnectionPriority::Low, next.1);
        assert_eq!(
            Some(ConnectionPriority::Low),
            scheduler.get_highest_priority_of_scheduled_requests()
        );
        assert!(!scheduler.empty());

        // Remove the final remaining request.
        scheduler.remove_scheduled_request(&pair_5);
        check_empty(&mut scheduler);
    }

    #[test]
    fn edge_cases() {
        let mut scheduler = SharedResourceScheduler::new();
        let pair = pair("remoteId", "localId");

        // Cannot update item priority before scheduling it.
        expect_notreached_death(|| {
            scheduler.update_request_priority(&pair, ConnectionPriority::Low);
        });

        // Cannot remove item before scheduling it.
        expect_notreached_death(|| {
            scheduler.remove_scheduled_request(&pair);
        });
        check_empty(&mut scheduler);
    }
}
