use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

type Job = Box<dyn FnOnce() + Send>;

static BUSY: AtomicUsize = AtomicUsize::new(0);

pub fn is_busy() -> bool {
    BUSY.load(Ordering::SeqCst) > 0
}

pub fn spawn(job: impl FnOnce() + Send + 'static) {
    BUSY.fetch_add(1, Ordering::SeqCst);
    thread::spawn(move || {
        job();
        BUSY.fetch_sub(1, Ordering::SeqCst);
    });
}

pub struct Workers {
    jobs: Sender<Job>,
}

impl Workers {
    pub fn start(count: usize) -> Self {
        let (jobs, incoming) = channel::<Job>();
        let incoming = Arc::new(Mutex::new(incoming));
        for _ in 0..count {
            let incoming = incoming.clone();
            thread::spawn(move || {
                loop {
                    let job = incoming
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .recv();
                    let Ok(job) = job else {
                        return;
                    };
                    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                    super::cache::save();
                    BUSY.fetch_sub(1, Ordering::SeqCst);
                    drop(outcome);
                }
            });
        }
        Self { jobs }
    }

    fn run(&self, job: Job) {
        BUSY.fetch_add(1, Ordering::SeqCst);
        if self.jobs.send(job).is_err() {
            BUSY.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

pub struct Later<T> {
    state: State<T>,
}

enum State<T> {
    Idle(Box<dyn FnOnce() -> T + Send>),
    Queued(Receiver<T>),
    Ready(T),
    Failed,
}

impl<T: Send + 'static> Later<T> {
    pub fn new(job: impl FnOnce() -> T + Send + 'static) -> Self {
        Self {
            state: State::Idle(Box::new(job)),
        }
    }

    pub fn request(&mut self, workers: &Workers) {
        if !matches!(self.state, State::Idle(_)) {
            return;
        }
        let (sender, receiver) = channel();
        if let State::Idle(job) = std::mem::replace(&mut self.state, State::Queued(receiver)) {
            workers.run(Box::new(move || {
                let _ = sender.send(job());
            }));
        }
    }

    pub fn adopt(&mut self) -> Result<bool, ()> {
        let State::Queued(receiver) = &self.state else {
            return Ok(false);
        };
        match receiver.try_recv() {
            Ok(value) => {
                self.state = State::Ready(value);
                Ok(true)
            }
            Err(TryRecvError::Empty) => Ok(false),
            Err(TryRecvError::Disconnected) => {
                self.state = State::Failed;
                Err(())
            }
        }
    }

    pub fn wait(&mut self) -> Result<(), ()> {
        if let State::Queued(receiver) = &self.state {
            self.state = receiver.recv().map_or(State::Failed, State::Ready);
        }
        match self.state {
            State::Failed => Err(()),
            _ => Ok(()),
        }
    }

    pub fn is_queued(&self) -> bool {
        matches!(self.state, State::Queued(_))
    }

    pub fn get(&self) -> Option<&T> {
        match &self.state {
            State::Ready(value) => Some(value),
            _ => None,
        }
    }

    pub fn get_mut(&mut self) -> Option<&mut T> {
        match &mut self.state {
            State::Ready(value) => Some(value),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_is_only_built_after_it_is_asked_for() {
        let workers = Workers::start(1);
        let mut piece = Later::new(|| 7);
        assert_eq!(piece.adopt(), Ok(false));
        assert!(piece.get().is_none());
        piece.request(&workers);
        assert!(piece.is_queued());
        piece.wait().unwrap();
        assert_eq!(piece.get(), Some(&7));
    }

    #[test]
    fn a_failed_piece_is_reported_and_the_worker_goes_on() {
        let workers = Workers::start(1);
        let mut broken: Later<u8> = Later::new(|| panic!("expected by the test"));
        broken.request(&workers);
        assert_eq!(broken.wait(), Err(()));
        let mut next = Later::new(|| 1);
        next.request(&workers);
        next.wait().unwrap();
        assert_eq!(next.get(), Some(&1));
    }
}
