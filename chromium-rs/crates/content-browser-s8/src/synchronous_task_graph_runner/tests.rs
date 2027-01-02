// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The typed tests of `cc/test/task_graph_runner_test_template.h`, which
//! `cc/raster/synchronous_task_graph_runner_unittest.cc` instantiates for the
//! synchronous runner.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use cc_raster_s1::task::{Task, TaskBase, TaskGraph, TaskGraphEdge, TaskGraphNode, TaskVector};
use cc_raster_s1::task_category::LAST_TASK_CATEGORY;
use cc_raster_s1::task_graph_runner::{NamespaceToken, TaskGraphRunner};

use super::*;

const NAMESPACE_COUNT: usize = 3;

/// `TaskGraphRunnerTestBase::TaskInfo`.
#[derive(Clone, Copy)]
struct TaskInfo {
    namespace_index: usize,
    id: u32,
    dependent_id: u32,
    dependent_count: u32,
    category: u16,
    priority: u16,
    has_external_dependency: bool,
}

fn info(
    namespace_index: usize,
    id: u32,
    dependent_id: u32,
    dependent_count: u32,
    category: u16,
    priority: u16,
    has_external_dependency: bool,
) -> TaskInfo {
    TaskInfo {
        namespace_index,
        id,
        dependent_id,
        dependent_count,
        category,
        priority,
        has_external_dependency,
    }
}

/// The ids that the fake tasks record, for each namespace.
#[derive(Default)]
struct Record {
    run_task_ids: [Vec<u32>; NAMESPACE_COUNT],
    on_task_completed_ids: [Vec<u32>; NAMESPACE_COUNT],
}

/// `FakeTaskImpl`. The dependent tasks are `FakeDependentTaskImpl`, whose
/// `OnTaskCompleted()` records nothing.
struct FakeTask {
    base: TaskBase,
    record: Arc<Mutex<Record>>,
    namespace_index: usize,
    id: u32,
}

impl Task for FakeTask {
    fn task_base(&self) -> &TaskBase {
        &self.base
    }

    fn run_on_worker_thread(&self) {
        let mut record = self.record.lock().unwrap_or_else(PoisonError::into_inner);
        record.run_task_ids[self.namespace_index].push(self.id);
    }
}

/// `TaskGraphRunnerTest`: the fixture and its helpers.
struct Harness {
    runner: SynchronousTaskGraphRunner,
    tokens: [NamespaceToken; NAMESPACE_COUNT],
    tasks: [TaskVector; NAMESPACE_COUNT],
    dependents: [TaskVector; NAMESPACE_COUNT],
    record: Arc<Mutex<Record>>,
    /// The namespace, id and dependent flag of each fake task, by trace id.
    kinds: HashMap<u64, (usize, u32, bool)>,
}

impl Harness {
    /// `SetUp()`: the runner, with one token for each namespace.
    fn new() -> Self {
        let runner = SynchronousTaskGraphRunner::new();
        let tokens = std::array::from_fn(|_| runner.generate_namespace_token());
        Self {
            runner,
            tokens,
            tasks: Default::default(),
            dependents: Default::default(),
            record: Arc::new(Mutex::new(Record::default())),
            kinds: HashMap::new(),
        }
    }

    fn new_fake(&mut self, namespace_index: usize, id: u32, dependent: bool) -> Arc<dyn Task> {
        let task: Arc<dyn Task> = Arc::new(FakeTask {
            base: TaskBase::new(),
            record: Arc::clone(&self.record),
            namespace_index,
            id,
        });
        self.kinds
            .insert(task.trace_task_id(), (namespace_index, id, dependent));
        task
    }

    /// `ScheduleTasks(namespace_index, tasks)`.
    fn schedule_tasks(&mut self, namespace_index: usize, tasks: &[TaskInfo]) {
        let mut new_tasks = TaskVector::new();
        let mut new_dependents = TaskVector::new();
        let mut new_graph = TaskGraph::default();
        for it in tasks {
            let new_task = self.new_fake(it.namespace_index, it.id, false);
            let dependencies = u32::from(it.has_external_dependency);
            new_graph
                .nodes
                .push(TaskGraphNode::with_external_dependency(
                    Arc::clone(&new_task),
                    it.category,
                    it.priority,
                    dependencies,
                    it.has_external_dependency,
                ));
            for _ in 0..it.dependent_count {
                let dependent = self.new_fake(it.namespace_index, it.dependent_id, true);
                new_graph.nodes.push(TaskGraphNode::new(
                    Arc::clone(&dependent),
                    it.category,
                    it.priority,
                    1,
                ));
                new_graph.edges.push(TaskGraphEdge::new(
                    Arc::clone(&new_task),
                    Arc::clone(&dependent),
                ));
                new_dependents.push(dependent);
            }
            new_tasks.push(new_task);
        }
        self.runner
            .schedule_tasks(self.tokens[namespace_index], &mut new_graph);
        self.dependents[namespace_index] = new_dependents;
        self.tasks[namespace_index] = new_tasks;
    }

    /// `ExternalDependencyCompletedForTask(namespace_index, task_index)`.
    fn external_dependency_completed_for_task(&self, namespace_index: usize, task_index: usize) {
        let task = Arc::clone(&self.tasks[namespace_index][task_index]);
        self.runner
            .external_dependency_completed_for_task(self.tokens[namespace_index], task);
    }

    /// `OnTaskCompleted()` of the fake task that was collected.
    fn on_task_completed(&self, task: &Arc<dyn Task>) {
        if let Some(&(namespace_index, id, dependent)) = self.kinds.get(&task.trace_task_id()) {
            if !dependent {
                let mut record = self.record.lock().unwrap_or_else(PoisonError::into_inner);
                record.on_task_completed_ids[namespace_index].push(id);
            }
        }
    }

    /// `RunAllTasks(namespace_index)`.
    fn run_all_tasks(&self, namespace_index: usize) {
        let token = self.tokens[namespace_index];
        self.runner.wait_for_tasks_to_finish_running(token);
        let mut completed_tasks = TaskVector::new();
        self.runner
            .collect_completed_tasks(token, &mut completed_tasks);
        for task in &completed_tasks {
            self.on_task_completed(task);
        }
    }

    /// `RunUntilIdle()`.
    fn run_until_idle(&self) {
        self.runner.run_tasks_until_idle_for_test();
        for token in self.tokens {
            let mut completed_tasks = TaskVector::new();
            self.runner
                .collect_completed_tasks(token, &mut completed_tasks);
            for task in &completed_tasks {
                self.on_task_completed(task);
            }
        }
    }

    fn run_task_ids(&self, namespace_index: usize) -> Vec<u32> {
        let record = self.record.lock().unwrap_or_else(PoisonError::into_inner);
        record.run_task_ids[namespace_index].clone()
    }

    fn on_task_completed_ids(&self, namespace_index: usize) -> Vec<u32> {
        let record = self.record.lock().unwrap_or_else(PoisonError::into_inner);
        record.on_task_completed_ids[namespace_index].clone()
    }
}

impl Drop for Harness {
    /// `TearDown()`: `StopTaskGraphRunner()` runs until idle.
    fn drop(&mut self) {
        self.runner.run_until_idle();
    }
}

#[test]
fn basic() {
    let mut h = Harness::new();
    for i in 0..NAMESPACE_COUNT {
        assert_eq!(0, h.run_task_ids(i).len());
        assert_eq!(0, h.on_task_completed_ids(i).len());
        h.schedule_tasks(i, &[info(i, 0, 0, 0, 0, 0, false)]);
    }
    for i in 0..NAMESPACE_COUNT {
        h.run_all_tasks(i);
        assert_eq!(1, h.run_task_ids(i).len());
        assert_eq!(1, h.on_task_completed_ids(i).len());
    }

    for i in 0..NAMESPACE_COUNT {
        h.schedule_tasks(i, &[info(i, 0, 0, 1, 0, 0, false)]);
    }
    for i in 0..NAMESPACE_COUNT {
        h.run_all_tasks(i);
        assert_eq!(3, h.run_task_ids(i).len());
        assert_eq!(2, h.on_task_completed_ids(i).len());
    }

    for i in 0..NAMESPACE_COUNT {
        h.schedule_tasks(i, &[info(i, 0, 0, 2, 0, 0, false)]);
    }
    for i in 0..NAMESPACE_COUNT {
        h.run_all_tasks(i);
        assert_eq!(6, h.run_task_ids(i).len());
        assert_eq!(3, h.on_task_completed_ids(i).len());
    }
}

#[test]
fn dependencies() {
    let mut h = Harness::new();
    for i in 0..NAMESPACE_COUNT {
        // 1 dependent.
        h.schedule_tasks(i, &[info(i, 0, 1, 1, 0, 0, false)]);
    }
    for i in 0..NAMESPACE_COUNT {
        h.run_all_tasks(i);
        // Check if the task ran before its dependent.
        assert_eq!(2, h.run_task_ids(i).len());
        assert_eq!(0, h.run_task_ids(i)[0]);
        assert_eq!(1, h.run_task_ids(i)[1]);
        assert_eq!(1, h.on_task_completed_ids(i).len());
        assert_eq!(0, h.on_task_completed_ids(i)[0]);
    }

    for i in 0..NAMESPACE_COUNT {
        // 2 dependents.
        h.schedule_tasks(i, &[info(i, 2, 3, 2, 0, 0, false)]);
    }
    for i in 0..NAMESPACE_COUNT {
        h.run_all_tasks(i);
        // The task should only run once.
        assert_eq!(5, h.run_task_ids(i).len());
        assert_eq!(2, h.run_task_ids(i)[2]);
        assert_eq!(3, h.run_task_ids(i)[3]);
        assert_eq!(3, h.run_task_ids(i)[4]);
        assert_eq!(2, h.on_task_completed_ids(i).len());
        assert_eq!(2, h.on_task_completed_ids(i)[1]);
    }
}

#[test]
fn external_dependency() {
    let mut h = Harness::new();
    // One task with an external dependent and one task without.
    let tasks = [
        // 1 dependent.
        info(0, 0, 1, 1, 0, 0, true),
        // 1 dependent.
        info(0, 2, 3, 1, 0, 0, false),
    ];
    h.schedule_tasks(0, &tasks);
    h.run_until_idle();

    // Only the tasks without an external dependency have run.
    assert_eq!(2, h.run_task_ids(0).len());
    assert_eq!(2, h.run_task_ids(0)[0]);
    assert_eq!(3, h.run_task_ids(0)[1]);
    assert_eq!(1, h.on_task_completed_ids(0).len());
    assert_eq!(2, h.on_task_completed_ids(0)[0]);

    h.external_dependency_completed_for_task(0, 0);
    h.run_all_tasks(0);

    assert_eq!(4, h.run_task_ids(0).len());
    assert_eq!(0, h.run_task_ids(0)[2]);
    assert_eq!(1, h.run_task_ids(0)[3]);
    assert_eq!(2, h.on_task_completed_ids(0).len());
    assert_eq!(0, h.on_task_completed_ids(0)[1]);
}

#[test]
fn categories() {
    let mut h = Harness::new();
    let category_count = u32::from(LAST_TASK_CATEGORY as u16) + 1;
    for i in 0..NAMESPACE_COUNT {
        assert_eq!(0, h.run_task_ids(i).len());
        assert_eq!(0, h.on_task_completed_ids(i).len());
        let tasks: Vec<TaskInfo> = (0..category_count)
            .map(|j| info(i, 0, 0, 0, j as u16, 0, false))
            .collect();
        h.schedule_tasks(i, &tasks);
    }
    for i in 0..NAMESPACE_COUNT {
        h.run_all_tasks(i);
        assert_eq!(category_count as usize, h.run_task_ids(i).len());
        assert_eq!(category_count as usize, h.on_task_completed_ids(i).len());
    }

    for i in 0..NAMESPACE_COUNT {
        let tasks: Vec<TaskInfo> = (0..category_count)
            .map(|j| info(i, 0, 0, 1, j as u16, 0, false))
            .collect();
        h.schedule_tasks(i, &tasks);
    }
    for i in 0..NAMESPACE_COUNT {
        h.run_all_tasks(i);
        assert_eq!(category_count as usize * 3, h.run_task_ids(i).len());
        assert_eq!(
            category_count as usize * 2,
            h.on_task_completed_ids(i).len()
        );
    }

    for i in 0..NAMESPACE_COUNT {
        let tasks: Vec<TaskInfo> = (0..category_count)
            .map(|j| info(i, 0, 0, 2, j as u16, 0, false))
            .collect();
        h.schedule_tasks(i, &tasks);
    }
    for i in 0..NAMESPACE_COUNT {
        h.run_all_tasks(i);
        assert_eq!(category_count as usize * 6, h.run_task_ids(i).len());
        assert_eq!(
            category_count as usize * 3,
            h.on_task_completed_ids(i).len()
        );
    }
}

/// `SingleThreadTaskGraphRunnerTest.Priority`, which the unit test also runs on
/// the synchronous runner.
#[test]
fn priority() {
    let mut h = Harness::new();
    for i in 0..NAMESPACE_COUNT {
        h.schedule_tasks(
            i,
            &[
                // Priority 1.
                info(i, 0, 2, 1, 0, 1, false),
                // Priority 0.
                info(i, 1, 3, 1, 0, 0, false),
            ],
        );
    }
    for i in 0..NAMESPACE_COUNT {
        h.run_all_tasks(i);
        // Check if tasks ran in order of priority.
        assert_eq!(4, h.run_task_ids(i).len());
        assert_eq!(1, h.run_task_ids(i)[0]);
        assert_eq!(3, h.run_task_ids(i)[1]);
        assert_eq!(0, h.run_task_ids(i)[2]);
        assert_eq!(2, h.run_task_ids(i)[3]);
        assert_eq!(2, h.on_task_completed_ids(i).len());
        assert_eq!(1, h.on_task_completed_ids(i)[0]);
        assert_eq!(0, h.on_task_completed_ids(i)[1]);
    }
}

#[test]
fn run_single_task_for_testing_runs_one_task() {
    let mut h = Harness::new();
    h.schedule_tasks(
        0,
        &[info(0, 0, 0, 0, 0, 0, false), info(0, 1, 0, 0, 0, 0, false)],
    );
    assert!(h.runner.run_single_task_for_testing());
    assert_eq!(1, h.run_task_ids(0).len());
    assert!(h.runner.run_single_task_for_testing());
    assert!(!h.runner.run_single_task_for_testing());
    assert_eq!(2, h.run_task_ids(0).len());
}
