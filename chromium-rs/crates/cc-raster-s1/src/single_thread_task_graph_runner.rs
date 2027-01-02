// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/raster/single_thread_task_graph_runner.h` and `.cc`.
//!
//! The runner owns one worker thread. The C++ `base::Lock` and
//! `base::ConditionVariable`s are a `Mutex` and `Condvar`s here. The
//! `declare_only_used_while_idle()` hint of C++ has no effect here.

use std::io;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use crate::task::{Task, TaskGraph, TaskVector};
use crate::task_graph_runner::{NamespaceToken, TaskGraphRunner};
use crate::task_graph_work_queue::{PrioritizedTask, TaskGraphWorkQueue};

/// The data that the lock guards.
struct State {
    work_queue: TaskGraphWorkQueue,
    /// Set during shutdown. The worker returns when no task is left.
    shutdown: bool,
}

/// The data shared with the worker thread.
struct Shared {
    state: Mutex<State>,
    /// Woken when tasks are ready to run, or when shutdown starts.
    has_ready_to_run_tasks_cv: Condvar,
    /// Woken when a namespace has finished running its tasks.
    has_namespaces_with_finished_running_tasks_cv: Condvar,
    /// Woken when no more tasks are ready to run.
    is_idle_cv: Condvar,
}

/// `cc::SingleThreadTaskGraphRunner`: runs the tasks of task graphs on one
/// worker thread, ordered by category, namespace priority and task priority.
pub struct SingleThreadTaskGraphRunner {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wait<'a>(cv: &Condvar, guard: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
    cv.wait(guard).unwrap_or_else(PoisonError::into_inner)
}

/// `RunTaskWithLockAcquired`, without the run: takes the next task of the
/// first category that has ready tasks.
fn next_task(work_queue: &mut TaskGraphWorkQueue) -> Option<PrioritizedTask> {
    let category = work_queue
        .ready_to_run_namespaces()
        .iter()
        .find(|(_, namespaces)| !namespaces.is_empty())
        .map(|(category, _)| *category)?;
    Some(work_queue.get_next_task_to_run(category))
}

/// `SingleThreadTaskGraphRunner::Run()`: the loop of the worker thread.
fn run(shared: &Shared) {
    let mut guard = lock(&shared.state);
    loop {
        match next_task(&mut guard.work_queue) {
            Some(prioritized_task) => {
                let token = prioritized_task.task_namespace;
                // The lock is not held while the task runs.
                drop(guard);
                prioritized_task.task.run_on_worker_thread();
                guard = lock(&shared.state);
                guard.work_queue.complete_task(prioritized_task);
                // If the namespace has finished running all its tasks, wake the
                // origin thread.
                if guard.work_queue.has_finished_running_tasks_for_token(token) {
                    shared
                        .has_namespaces_with_finished_running_tasks_cv
                        .notify_one();
                }
            }
            None => {
                shared.is_idle_cv.notify_one();
                // Exit when shutdown is set and no more tasks are pending.
                if guard.shutdown {
                    break;
                }
                // Wait for more tasks.
                guard = wait(&shared.has_ready_to_run_tasks_cv, guard);
            }
        }
    }
}

impl Default for SingleThreadTaskGraphRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl SingleThreadTaskGraphRunner {
    /// `SingleThreadTaskGraphRunner()`. No thread runs until [`Self::start`].
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    work_queue: TaskGraphWorkQueue::new(),
                    shutdown: false,
                }),
                has_ready_to_run_tasks_cv: Condvar::new(),
                has_namespaces_with_finished_running_tasks_cv: Condvar::new(),
                is_idle_cv: Condvar::new(),
            }),
            thread: None,
        }
    }

    /// `Start(thread_name, thread_options)`. The worker thread starts running
    /// `run`. `stack_size` is the stack of the thread, if it is not the default.
    pub fn start(&mut self, thread_name: &str, stack_size: Option<usize>) -> io::Result<()> {
        let shared = Arc::clone(&self.shared);
        let mut builder = std::thread::Builder::new().name(thread_name.to_owned());
        if let Some(size) = stack_size {
            builder = builder.stack_size(size);
        }
        self.thread = Some(builder.spawn(move || run(&shared))?);
        Ok(())
    }

    /// `Shutdown()`: asks the worker to exit once no task is left, and waits for it.
    ///
    /// # Panics
    ///
    /// Panics if the worker thread panicked.
    pub fn shutdown(&mut self) {
        {
            let mut guard = lock(&self.shared.state);
            debug_assert!(!guard.work_queue.has_ready_to_run_tasks());
            debug_assert!(!guard.work_queue.has_any_namespaces());
            debug_assert!(!guard.shutdown);
            guard.shutdown = true;
            // Wake up the worker so that it knows it should exit.
            self.shared.has_ready_to_run_tasks_cv.notify_one();
        }
        if let Some(handle) = self.thread.take() {
            if let Err(payload) = handle.join() {
                std::panic::resume_unwind(payload);
            }
        }
    }
}

impl TaskGraphRunner for SingleThreadTaskGraphRunner {
    fn generate_namespace_token(&self) -> NamespaceToken {
        let mut guard = lock(&self.shared.state);
        guard.work_queue.generate_namespace_token()
    }

    fn schedule_tasks(&self, token: NamespaceToken, graph: &mut TaskGraph) {
        debug_assert!(token.is_valid());
        debug_assert!(!TaskGraphWorkQueue::dependency_mismatch(graph));
        let mut guard = lock(&self.shared.state);
        debug_assert!(!guard.shutdown);
        guard.work_queue.schedule_tasks(token, graph);
        // If there is more work available, wake up the worker thread.
        if guard.work_queue.has_ready_to_run_tasks() {
            self.shared.has_ready_to_run_tasks_cv.notify_one();
        }
    }

    fn external_dependency_completed_for_task(&self, token: NamespaceToken, task: Arc<dyn Task>) {
        let mut guard = lock(&self.shared.state);
        if guard
            .work_queue
            .external_dependency_completed_for_task(token, task)
        {
            self.shared.has_ready_to_run_tasks_cv.notify_one();
        }
    }

    fn wait_for_tasks_to_finish_running(&self, token: NamespaceToken) {
        debug_assert!(token.is_valid());
        let mut guard = lock(&self.shared.state);
        // A namespace that is not in the queue has nothing to wait for.
        if guard.work_queue.get_namespace_for_token(token).is_none() {
            return;
        }
        while !guard.work_queue.has_finished_running_tasks_for_token(token) {
            guard = wait(
                &self.shared.has_namespaces_with_finished_running_tasks_cv,
                guard,
            );
        }
        // Other namespaces may have finished running too, so wake another origin
        // thread.
        self.shared
            .has_namespaces_with_finished_running_tasks_cv
            .notify_one();
    }

    fn collect_completed_tasks(&self, token: NamespaceToken, completed_tasks: &mut TaskVector) {
        debug_assert!(token.is_valid());
        let mut guard = lock(&self.shared.state);
        guard
            .work_queue
            .collect_completed_tasks(token, completed_tasks);
    }

    fn run_tasks_until_idle_for_test(&self) {
        let mut guard = lock(&self.shared.state);
        while guard.work_queue.has_ready_to_run_tasks() || guard.work_queue.num_running_tasks() > 0
        {
            guard = wait(&self.shared.is_idle_cv, guard);
        }
    }
}

#[cfg(test)]
mod tests {
    //! The tests of `cc/raster/single_thread_task_graph_runner_unittest.cc`,
    //! which run the typed tests of `cc/test/task_graph_runner_test_template.cc`
    //! (`TaskGraphRunnerTest` and `SingleThreadTaskGraphRunnerTest`) on this runner.

    use std::collections::HashMap;

    use super::*;
    use crate::task::{TaskBase, TaskGraphEdge, TaskGraphNode};
    use crate::task_category::LAST_TASK_CATEGORY;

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

    fn task_info(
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

    /// What the fake tasks record: the run ids and the completed ids of each
    /// namespace.
    #[derive(Default)]
    struct Record {
        run_task_ids: [Vec<u32>; NAMESPACE_COUNT],
        on_task_completed_ids: [Vec<u32>; NAMESPACE_COUNT],
    }

    /// `TaskGraphRunnerTestBase::FakeTaskImpl`, and the dependent task that does
    /// nothing when it completes.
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

    /// The fixture of `TaskGraphRunnerTest`: the runner, with a token and the
    /// tasks for each namespace.
    struct Fixture {
        runner: SingleThreadTaskGraphRunner,
        tokens: [NamespaceToken; NAMESPACE_COUNT],
        tasks: [TaskVector; NAMESPACE_COUNT],
        dependents: [TaskVector; NAMESPACE_COUNT],
        record: Arc<Mutex<Record>>,
        /// The namespace, id and dependent flag of each fake task, by trace id.
        /// `OnTaskCompleted` of the fake tasks is looked up here.
        kinds: HashMap<u64, (usize, u32, bool)>,
    }

    impl Fixture {
        fn new() -> Self {
            let mut runner = SingleThreadTaskGraphRunner::new();
            runner
                .start("SingleThreadTaskGraphRunnerTestDelegate", None)
                .expect("the test thread starts");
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
                new_graph
                    .nodes
                    .push(TaskGraphNode::with_external_dependency(
                        Arc::clone(&new_task),
                        it.category,
                        it.priority,
                        if it.has_external_dependency { 1 } else { 0 },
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
        fn external_dependency_completed_for_task(
            &self,
            namespace_index: usize,
            task_index: usize,
        ) {
            self.runner.external_dependency_completed_for_task(
                self.tokens[namespace_index],
                Arc::clone(&self.tasks[namespace_index][task_index]),
            );
        }

        /// `OnTaskCompleted()` of each completed task. Dependent tasks do nothing.
        fn on_completed(&self, completed: TaskVector) {
            for task in completed {
                let Some(&(namespace_index, id, dependent)) = self.kinds.get(&task.trace_task_id())
                else {
                    continue;
                };
                if !dependent {
                    let mut record = self.record.lock().unwrap_or_else(PoisonError::into_inner);
                    record.on_task_completed_ids[namespace_index].push(id);
                }
            }
        }

        /// `RunAllTasks(namespace_index)`.
        fn run_all_tasks(&self, namespace_index: usize) {
            self.runner
                .wait_for_tasks_to_finish_running(self.tokens[namespace_index]);
            let mut completed = TaskVector::new();
            self.runner
                .collect_completed_tasks(self.tokens[namespace_index], &mut completed);
            self.on_completed(completed);
        }

        /// `RunUntilIdle()`.
        fn run_until_idle(&self) {
            self.runner.run_tasks_until_idle_for_test();
            for token in self.tokens {
                let mut completed = TaskVector::new();
                self.runner.collect_completed_tasks(token, &mut completed);
                self.on_completed(completed);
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

    impl Drop for Fixture {
        /// `TearDown()` and the delegate's destructor: shut the runner down before
        /// the tasks go.
        fn drop(&mut self) {
            self.runner.shutdown();
        }
    }

    #[test]
    fn basic() {
        let mut f = Fixture::new();
        for i in 0..NAMESPACE_COUNT {
            assert_eq!(f.run_task_ids(i).len(), 0);
            assert_eq!(f.on_task_completed_ids(i).len(), 0);
            f.schedule_tasks(i, &[task_info(i, 0, 0, 0, 0, 0, false)]);
        }
        for i in 0..NAMESPACE_COUNT {
            f.run_all_tasks(i);
            assert_eq!(f.run_task_ids(i).len(), 1);
            assert_eq!(f.on_task_completed_ids(i).len(), 1);
        }
        for i in 0..NAMESPACE_COUNT {
            f.schedule_tasks(i, &[task_info(i, 0, 0, 1, 0, 0, false)]);
        }
        for i in 0..NAMESPACE_COUNT {
            f.run_all_tasks(i);
            assert_eq!(f.run_task_ids(i).len(), 3);
            assert_eq!(f.on_task_completed_ids(i).len(), 2);
        }
        for i in 0..NAMESPACE_COUNT {
            f.schedule_tasks(i, &[task_info(i, 0, 0, 2, 0, 0, false)]);
        }
        for i in 0..NAMESPACE_COUNT {
            f.run_all_tasks(i);
            assert_eq!(f.run_task_ids(i).len(), 6);
            assert_eq!(f.on_task_completed_ids(i).len(), 3);
        }
    }

    #[test]
    fn dependencies() {
        let mut f = Fixture::new();
        for i in 0..NAMESPACE_COUNT {
            // 1 dependent.
            f.schedule_tasks(i, &[task_info(i, 0, 1, 1, 0, 0, false)]);
        }
        for i in 0..NAMESPACE_COUNT {
            f.run_all_tasks(i);
            // Check if the task ran before its dependent.
            assert_eq!(f.run_task_ids(i).len(), 2);
            assert_eq!(f.run_task_ids(i)[0], 0);
            assert_eq!(f.run_task_ids(i)[1], 1);
            assert_eq!(f.on_task_completed_ids(i).len(), 1);
            assert_eq!(f.on_task_completed_ids(i)[0], 0);
        }
        for i in 0..NAMESPACE_COUNT {
            // 2 dependents.
            f.schedule_tasks(i, &[task_info(i, 2, 3, 2, 0, 0, false)]);
        }
        for i in 0..NAMESPACE_COUNT {
            f.run_all_tasks(i);
            // The task should only run once.
            assert_eq!(f.run_task_ids(i).len(), 5);
            assert_eq!(f.run_task_ids(i)[2], 2);
            assert_eq!(f.run_task_ids(i)[3], 3);
            assert_eq!(f.run_task_ids(i)[4], 3);
            assert_eq!(f.on_task_completed_ids(i).len(), 2);
            assert_eq!(f.on_task_completed_ids(i)[1], 2);
        }
    }

    #[test]
    fn external_dependency() {
        let mut f = Fixture::new();
        // One task with an external dependent, and one without.
        let tasks = [
            task_info(0, 0, 1, 1, 0, 0, true),
            task_info(0, 2, 3, 1, 0, 0, false),
        ];
        f.schedule_tasks(0, &tasks);
        f.run_until_idle();

        // Only the task without an external dependency has run.
        assert_eq!(f.run_task_ids(0).len(), 2);
        assert_eq!(f.run_task_ids(0)[0], 2);
        assert_eq!(f.run_task_ids(0)[1], 3);
        assert_eq!(f.on_task_completed_ids(0).len(), 1);
        assert_eq!(f.on_task_completed_ids(0)[0], 2);

        f.external_dependency_completed_for_task(0, 0);
        f.run_all_tasks(0);
        assert_eq!(f.run_task_ids(0).len(), 4);
        assert_eq!(f.run_task_ids(0)[2], 0);
        assert_eq!(f.run_task_ids(0)[3], 1);
        assert_eq!(f.on_task_completed_ids(0).len(), 2);
        assert_eq!(f.on_task_completed_ids(0)[1], 0);
    }

    #[test]
    fn categories() {
        let mut f = Fixture::new();
        let category_count = LAST_TASK_CATEGORY as u16 + 1;
        for i in 0..NAMESPACE_COUNT {
            assert_eq!(f.run_task_ids(i).len(), 0);
            assert_eq!(f.on_task_completed_ids(i).len(), 0);
            let tasks: Vec<TaskInfo> = (0..category_count)
                .map(|j| task_info(i, 0, 0, 0, j, 0, false))
                .collect();
            f.schedule_tasks(i, &tasks);
        }
        for i in 0..NAMESPACE_COUNT {
            f.run_all_tasks(i);
            assert_eq!(f.run_task_ids(i).len(), category_count as usize);
            assert_eq!(f.on_task_completed_ids(i).len(), category_count as usize);
        }
        for i in 0..NAMESPACE_COUNT {
            let tasks: Vec<TaskInfo> = (0..category_count)
                .map(|j| task_info(i, 0, 0, 1, j, 0, false))
                .collect();
            f.schedule_tasks(i, &tasks);
        }
        for i in 0..NAMESPACE_COUNT {
            f.run_all_tasks(i);
            assert_eq!(f.run_task_ids(i).len(), category_count as usize * 3);
            assert_eq!(
                f.on_task_completed_ids(i).len(),
                category_count as usize * 2
            );
        }
        for i in 0..NAMESPACE_COUNT {
            let tasks: Vec<TaskInfo> = (0..category_count)
                .map(|j| task_info(i, 0, 0, 2, j, 0, false))
                .collect();
            f.schedule_tasks(i, &tasks);
        }
        for i in 0..NAMESPACE_COUNT {
            f.run_all_tasks(i);
            assert_eq!(f.run_task_ids(i).len(), category_count as usize * 6);
            assert_eq!(
                f.on_task_completed_ids(i).len(),
                category_count as usize * 3
            );
        }
    }

    #[test]
    fn priority() {
        let mut f = Fixture::new();
        for i in 0..NAMESPACE_COUNT {
            let tasks = [
                task_info(i, 0, 2, 1, 0, 1, false), // Priority 1.
                task_info(i, 1, 3, 1, 0, 0, false), // Priority 0.
            ];
            f.schedule_tasks(i, &tasks);
        }
        for i in 0..NAMESPACE_COUNT {
            f.run_all_tasks(i);
            // The tasks ran in the order of their priority.
            assert_eq!(f.run_task_ids(i).len(), 4);
            assert_eq!(f.run_task_ids(i)[0], 1);
            assert_eq!(f.run_task_ids(i)[1], 3);
            assert_eq!(f.run_task_ids(i)[2], 0);
            assert_eq!(f.run_task_ids(i)[3], 2);
            assert_eq!(f.on_task_completed_ids(i).len(), 2);
            assert_eq!(f.on_task_completed_ids(i)[0], 1);
            assert_eq!(f.on_task_completed_ids(i)[1], 0);
        }
    }
}
