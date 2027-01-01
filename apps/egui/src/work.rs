//! Slow work, done beside the window so that it never stops answering.
//!
//! The engine goes along to the other thread and comes back with the result. Until then an empty
//! one is in its place, and nothing that changes the study is offered.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use bondsmith_engine::EngineCore;

use crate::app::BondSmith;

/// What to do in the window with the result.
pub type Done = Box<dyn FnOnce(&mut BondSmith) + Send>;
type Job = Box<dyn FnOnce(&mut EngineCore) -> Done + Send>;

/// Work that takes less than this is waited for, so that nothing flickers.
const SHORT: Duration = Duration::from_millis(60);

#[derive(Default)]
pub struct Work {
    now: Option<Running>,
    waiting: VecDeque<(String, Job)>,
    /// The engine that stands in for the one at work.
    spare: Option<Box<EngineCore>>,
}

struct Running {
    what: String,
    since: Instant,
    back: Receiver<(Box<EngineCore>, Result<Done, String>)>,
}

impl std::fmt::Debug for Work {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Work").field("now", &self.now.as_ref().map(|r| &r.what)).finish_non_exhaustive()
    }
}

impl BondSmith {
    /// What is being done beside the window, and for how long already.
    #[must_use]
    pub fn working(&self) -> Option<(&str, Duration)> {
        self.work.now.as_ref().map(|r| (r.what.as_str(), r.since.elapsed()))
    }

    /// Do this with the engine beside the window, after what was asked before.
    pub fn work(
        &mut self,
        what: impl Into<String>,
        job: impl FnOnce(&mut EngineCore) -> Done + Send + 'static,
    ) {
        self.work.waiting.push_back((what.into(), Box::new(job)));
        self.collect(SHORT);
    }

    /// Wait until all work is done. For tests and pictures; a window should never wait.
    pub fn finish(&mut self) {
        while self.work.now.is_some() || !self.work.waiting.is_empty() {
            self.collect(Duration::from_secs(1));
        }
    }

    /// Take in what is done, and start what comes next.
    pub(crate) fn collect(&mut self, patience: Duration) {
        let until = Instant::now() + patience;
        loop {
            if self.work.now.is_none() {
                let Some((what, job)) = self.work.waiting.pop_front() else { return };
                self.start(what, job);
            }
            let Some(running) = &self.work.now else { return };
            let back = running.back.recv_timeout(until.saturating_duration_since(Instant::now()));
            match back {
                Err(RecvTimeoutError::Timeout) => return,
                // The thread always sends the engine back, also after a panic.
                Err(RecvTimeoutError::Disconnected) => {
                    self.work.now = None;
                    self.error = Some("The work was lost. Please open the study again.".into());
                }
                Ok((engine, result)) => {
                    self.work.now = None;
                    self.work.spare = Some(Box::new(std::mem::replace(&mut self.engine, *engine)));
                    match result {
                        Ok(done) => done(self),
                        Err(e) => self.error = Some(e),
                    }
                }
            }
        }
    }

    fn start(&mut self, what: String, job: Job) {
        let spare = self.work.spare.take().unwrap_or_else(|| {
            let mut empty = EngineCore::new();
            empty.new_empty_study();
            Box::new(empty)
        });
        let mut engine = Box::new(std::mem::replace(&mut self.engine, *spare));
        let (send, back) = channel();
        let ctx = self.ctx.clone();
        let label = what.clone();
        std::thread::spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| job(&mut engine)))
                .map_err(|_| format!("{label} failed because of an error in the program."));
            let _ = send.send((engine, result));
            ctx.request_repaint();
        });
        self.work.now = Some(Running { what, since: Instant::now(), back });
    }
}
