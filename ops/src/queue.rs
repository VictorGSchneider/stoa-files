use crate::{Choice, Hooks, Job, Progress, Report};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

pub type JobId = u64;

#[derive(Debug)]
pub enum OpEvent {
    Started {
        id: JobId,
        verb: &'static str,
        items: usize,
    },
    Progress {
        id: JobId,
        progress: Progress,
    },
    /// The job waits for `Queue::resolve`.
    Conflict {
        id: JobId,
        src: PathBuf,
        dst: PathBuf,
        dir: bool,
    },
    Done {
        id: JobId,
        report: Report,
    },
}

/// Runs jobs one after another on its own thread.
pub struct Queue {
    jobs: Sender<(JobId, Job)>,
    answers: Sender<(Choice, bool)>,
    cancel: Arc<AtomicU64>,
    next: AtomicU64,
}

impl Queue {
    pub fn start() -> (Queue, Receiver<OpEvent>) {
        let (jobs, job_rx) = channel::<(JobId, Job)>();
        let (answers, ans_rx) = channel();
        let (ev_tx, ev_rx) = channel();
        let cancel = Arc::new(AtomicU64::new(0));
        let c = cancel.clone();
        std::thread::spawn(move || {
            for (id, job) in job_rx {
                let items = match &job {
                    Job::Copy { sources, .. } | Job::Move { sources, .. } | Job::Trash(sources) => {
                        sources.len()
                    }
                    Job::Undo(u) => u.made.len() + u.moved.len() + u.trashed.len(),
                };
                let _ = ev_tx.send(OpEvent::Started {
                    id,
                    verb: job.verb(),
                    items,
                });
                let mut h = Worker {
                    id,
                    events: &ev_tx,
                    answers: &ans_rx,
                    cancel: &c,
                    last: None,
                };
                let report = crate::run(&job, &mut h);
                let _ = ev_tx.send(OpEvent::Done { id, report });
            }
        });
        let q = Queue {
            jobs,
            answers,
            cancel,
            next: AtomicU64::new(1),
        };
        (q, ev_rx)
    }

    pub fn push(&self, job: Job) -> JobId {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let _ = self.jobs.send((id, job));
        id
    }

    /// The answer to the conflict on screen.
    pub fn resolve(&self, choice: Choice, all: bool) {
        let _ = self.answers.send((choice, all));
    }

    /// Stops job `id`, running or still waiting its turn.
    pub fn cancel(&self, id: JobId) {
        self.cancel.store(id, Ordering::Relaxed);
    }
}

struct Worker<'a> {
    id: JobId,
    events: &'a Sender<OpEvent>,
    answers: &'a Receiver<(Choice, bool)>,
    cancel: &'a AtomicU64,
    last: Option<Instant>,
}

impl Hooks for Worker<'_> {
    /// At most 20 a second, and always the last one.
    fn progress(&mut self, p: &Progress) {
        let end = p.done_items == p.total_items;
        if end
            || self
                .last
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(50))
        {
            self.last = Some(Instant::now());
            let _ = self.events.send(OpEvent::Progress {
                id: self.id,
                progress: p.clone(),
            });
        }
    }

    fn conflict(&mut self, src: &Path, dst: &Path, dir: bool) -> (Choice, bool) {
        while self.answers.try_recv().is_ok() {}
        let _ = self.events.send(OpEvent::Conflict {
            id: self.id,
            src: src.to_path_buf(),
            dst: dst.to_path_buf(),
            dir,
        });
        loop {
            match self.answers.recv_timeout(Duration::from_millis(100)) {
                Ok(a) => return a,
                Err(RecvTimeoutError::Timeout) if !self.cancelled() => {}
                Err(_) => return (Choice::Cancel, false),
            }
        }
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) == self.id
    }
}
