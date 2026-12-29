// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/transcript_sender_rate_limiter.h`
//! and `.cc`: sends transcription updates at most once per minimum delay, and
//! keeps a bounded queue of the updates that wait.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromeos_ash_s10::boca_interfaces::TranscriptSender;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};

/// `media::SpeechRecognitionResult::is_final`. The result type is a parameter of
/// [`TranscriptSenderRateLimiter`], so the rate limiter reads the flag through
/// this trait.
pub trait FinalResult {
    /// Returns `is_final` of the result.
    fn is_final(&self) -> bool;
}

/// `TranscriptSenderRateLimiter::Options`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// Least time between two sends.
    pub min_send_delay: TimeDelta,
    /// Most updates that wait in the queue. Zero means no limit.
    pub max_queue_size: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            min_send_delay: TimeDelta::from_secs(1),
            max_queue_size: 10,
        }
    }
}

struct TranscriptData<R> {
    transcript: R,
    language: String,
}

struct Inner<R> {
    sender: Rc<dyn TranscriptSender<R>>,
    options: Options,
    transcript_data_queue: VecDeque<TranscriptData<R>>,
    last_sent_time: Time,
    /// The pending `OneShotTimer` task, if it is running.
    send_timer: Option<TaskId>,
    /// The queue that runs the timer and gives the time (`base::Time::Now()`).
    queue: TaskQueue,
}

/// `ash::babelorca::TranscriptSenderRateLimiter`. The C++ timer is a task posted
/// on `queue`, which is also the source of the time.
pub struct TranscriptSenderRateLimiter<R> {
    inner: Rc<RefCell<Inner<R>>>,
}

impl<R: Clone + FinalResult + 'static> TranscriptSenderRateLimiter<R> {
    /// Uses the default [`Options`].
    pub fn new(sender: Box<dyn TranscriptSender<R>>, queue: TaskQueue) -> Self {
        Self::with_options(sender, Options::default(), queue)
    }

    pub fn with_options(
        sender: Box<dyn TranscriptSender<R>>,
        options: Options,
        queue: TaskQueue,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                sender: Rc::from(sender),
                options,
                transcript_data_queue: VecDeque::new(),
                last_sent_time: Time::default(),
                send_timer: None,
                queue,
            })),
        }
    }

    /// Queues `transcript` and sends it now, or when the minimum delay has passed.
    /// A partial result replaces the last queued result when that one is not final.
    pub fn send(&self, transcript: &R, language: &str) {
        let transcript_data = TranscriptData {
            transcript: transcript.clone(),
            language: language.to_owned(),
        };
        let delay = {
            let mut inner = self.inner.borrow_mut();
            let replace = inner
                .transcript_data_queue
                .back()
                .is_some_and(|back| !back.transcript.is_final());
            if inner.transcript_data_queue.is_empty() || !replace {
                inner.transcript_data_queue.push_back(transcript_data);
                if inner.options.max_queue_size > 0
                    && inner.transcript_data_queue.len() > inner.options.max_queue_size
                {
                    inner.transcript_data_queue.pop_front();
                }
            } else if let Some(back) = inner.transcript_data_queue.back_mut() {
                *back = transcript_data;
            }
            if inner.is_timer_running() {
                return;
            }
            let now = inner.queue.now();
            let time_elapsed = now - inner.last_sent_time;
            if time_elapsed >= inner.options.min_send_delay {
                None
            } else {
                Some(inner.options.min_send_delay - time_elapsed)
            }
        };
        match delay {
            None => do_send(&self.inner),
            Some(delay) => start_timer(&self.inner, delay),
        }
    }
}

impl<R> Drop for TranscriptSenderRateLimiter<R> {
    fn drop(&mut self) {
        // The C++ OneShotTimer stops when it is destroyed.
        let id = self.inner.borrow_mut().send_timer.take();
        if let Some(id) = id {
            // The queue is taken out of the borrow, so that cancelling does not
            // hold it.
            let queue = self.inner.borrow().queue.clone();
            queue.cancel(id);
        }
    }
}

impl<R> Inner<R> {
    /// `OneShotTimer::IsRunning()`. The timer is cleared when it fires.
    fn is_timer_running(&self) -> bool {
        self.send_timer.is_some()
    }
}

fn start_timer<R: Clone + FinalResult + 'static>(inner: &Rc<RefCell<Inner<R>>>, delay: TimeDelta) {
    let weak: Weak<RefCell<Inner<R>>> = Rc::downgrade(inner);
    let (queue, old) = {
        let mut borrowed = inner.borrow_mut();
        (borrowed.queue.clone(), borrowed.send_timer.take())
    };
    if let Some(old) = old {
        queue.cancel(old);
    }
    let id = queue.post_delayed(delay, move || {
        if let Some(inner) = weak.upgrade() {
            // The timer has fired, so there is nothing left to cancel.
            inner.borrow_mut().send_timer = None;
            do_send(&inner);
        }
    });
    inner.borrow_mut().send_timer = Some(id);
}

/// `TranscriptSenderRateLimiter::DoSend()`. The borrow ends before the sender
/// runs, so the sender may call back into the limiter.
fn do_send<R: Clone + FinalResult + 'static>(inner: &Rc<RefCell<Inner<R>>>) {
    let (data, has_more, sender_ptr) = {
        let mut borrowed = inner.borrow_mut();
        let now = borrowed.queue.now();
        borrowed.last_sent_time = now;
        let Some(data) = borrowed.transcript_data_queue.pop_front() else {
            return;
        };
        let has_more = !borrowed.transcript_data_queue.is_empty();
        (data, has_more, Rc::clone(&borrowed.sender))
    };
    sender_ptr.send_transcription_update(&data.transcript, &data.language);
    if has_more {
        let delay = inner.borrow().options.min_send_delay;
        start_timer(inner, delay);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const LANGUAGE1: &str = "fr";
    const LANGUAGE2: &str = "en";

    /// Stands in for `media::SpeechRecognitionResult`.
    #[derive(Clone, Debug, PartialEq)]
    struct Transcript {
        text: String,
        is_final: bool,
    }

    impl Transcript {
        fn new(text: &str, is_final: bool) -> Self {
            Self {
                text: text.to_owned(),
                is_final,
            }
        }
    }

    impl FinalResult for Transcript {
        fn is_final(&self) -> bool {
            self.is_final
        }
    }

    /// `FakeTranscriptSender`: keeps the last update. The state is shared with the
    /// test, since the limiter owns the sender.
    #[derive(Clone, Default)]
    struct FakeSender {
        last: Rc<RefCell<Option<(Transcript, String)>>>,
    }

    impl FakeSender {
        fn clear(&self) {
            *self.last.borrow_mut() = None;
        }
        fn transcript(&self) -> Option<Transcript> {
            self.last.borrow().as_ref().map(|(t, _)| t.clone())
        }
        fn language(&self) -> Option<String> {
            self.last.borrow().as_ref().map(|(_, l)| l.clone())
        }
    }

    impl TranscriptSender<Transcript> for FakeSender {
        fn send_transcription_update(&self, transcript: &Transcript, language: &str) {
            *self.last.borrow_mut() = Some((transcript.clone(), language.to_owned()));
        }
    }

    fn limiter(
        options: Options,
        queue: &TaskQueue,
    ) -> (TranscriptSenderRateLimiter<Transcript>, FakeSender) {
        let sender = FakeSender::default();
        let limiter = TranscriptSenderRateLimiter::with_options(
            Box::new(sender.clone()),
            options,
            queue.clone(),
        );
        (limiter, sender)
    }

    fn min_delay() -> TimeDelta {
        Options::default().min_send_delay
    }

    fn advance(queue: &TaskQueue, delta: TimeDelta) {
        queue.fast_forward_by(delta);
    }

    #[test]
    fn send_first_transcript_immediately() {
        let queue = TaskQueue::default();
        let (limiter, sender) = limiter(Options::default(), &queue);
        let transcript = Transcript::new("transcript", false);
        limiter.send(&transcript, LANGUAGE1);
        assert_eq!(sender.transcript(), Some(transcript));
        assert_eq!(sender.language().as_deref(), Some(LANGUAGE1));
    }

    #[test]
    fn send_immediately_if_after_min_delay() {
        let queue = TaskQueue::default();
        let (limiter, sender) = limiter(Options::default(), &queue);
        let transcript1 = Transcript::new("transcript1", false);
        limiter.send(&transcript1, LANGUAGE1);
        // Advance time by the delay, then send a new transcript.
        advance(&queue, min_delay());
        let transcript2 = Transcript::new("transcript2", true);
        limiter.send(&transcript2, LANGUAGE1);
        assert_eq!(sender.transcript(), Some(transcript2));
        assert_eq!(sender.language().as_deref(), Some(LANGUAGE1));
    }

    #[test]
    fn overwrite_pending_transcript_if_not_final() {
        let queue = TaskQueue::default();
        let (limiter, sender) = limiter(Options::default(), &queue);
        let transcript1 = Transcript::new("transcript1", false);
        limiter.send(&transcript1, LANGUAGE1);
        sender.clear();
        advance(&queue, TimeDelta::from_millis(100));
        let transcript2 = Transcript::new("transcript2", false);
        limiter.send(&transcript2, LANGUAGE1);
        advance(&queue, TimeDelta::from_millis(100));
        let transcript3 = Transcript::new("transcript3", false);
        limiter.send(&transcript3, LANGUAGE2);
        assert_eq!(sender.transcript(), None);
        assert_eq!(sender.language(), None);
        advance(&queue, min_delay() - TimeDelta::from_millis(200));
        assert_eq!(sender.transcript(), Some(transcript3));
        assert_eq!(sender.language().as_deref(), Some(LANGUAGE2));
    }

    #[test]
    fn queue_new_transcripts() {
        let queue = TaskQueue::default();
        let (limiter, sender) = limiter(Options::default(), &queue);
        let transcript1 = Transcript::new("transcript1", false);
        limiter.send(&transcript1, LANGUAGE1);
        sender.clear();
        let transcript2 = Transcript::new("transcript2", true);
        limiter.send(&transcript2, LANGUAGE1);
        let transcript3 = Transcript::new("transcript3", true);
        limiter.send(&transcript3, LANGUAGE2);
        advance(&queue, min_delay());
        assert_eq!(sender.transcript(), Some(transcript2));
        assert_eq!(sender.language().as_deref(), Some(LANGUAGE1));
        advance(&queue, min_delay());
        assert_eq!(sender.transcript(), Some(transcript3));
        assert_eq!(sender.language().as_deref(), Some(LANGUAGE2));
    }

    #[test]
    fn drop_old_transcripts_if_reached_capacity() {
        let queue = TaskQueue::default();
        let options = Options {
            max_queue_size: 2,
            ..Options::default()
        };
        let (limiter, sender) = limiter(options, &queue);
        let transcript1 = Transcript::new("transcript1", false);
        limiter.send(&transcript1, LANGUAGE1);
        sender.clear();
        let transcript2 = Transcript::new("transcript2", true);
        limiter.send(&transcript2, LANGUAGE1);
        let transcript3 = Transcript::new("transcript3", true);
        limiter.send(&transcript3, LANGUAGE1);
        let transcript4 = Transcript::new("transcript4", true);
        limiter.send(&transcript4, LANGUAGE1);
        advance(&queue, min_delay());
        assert_eq!(sender.transcript(), Some(transcript3));
        advance(&queue, min_delay());
        assert_eq!(sender.transcript(), Some(transcript4));
        sender.clear();
        advance(&queue, min_delay());
        assert_eq!(sender.transcript(), None);
    }
}
