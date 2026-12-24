//! Each task returns one message. The UI owns the only receiver.
use crate::frame;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, Weak};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};

struct Signal {
    worker: Thread,
    notified: AtomicBool,
}

impl Signal {
    fn notify(&self) {
        self.notified.store(true, Ordering::Release);
        self.worker.unpark();
    }
}

impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        self.notify();
    }
}

#[derive(Default)]
struct Workers {
    closed: bool,
    signals: Vec<Weak<Signal>>,
}

pub(super) struct Tasks<M> {
    workers: Arc<Mutex<Workers>>,
    tx: mpsc::Sender<M>,
    pub rx: mpsc::Receiver<M>,
}

/// Thread-safe handle for delivering messages to a running application from
/// child windows or background workers.
pub struct AppSender<M> {
    workers: Arc<Mutex<Workers>>,
    tx: mpsc::Sender<M>,
    hwnd: isize,
}

impl<M> Clone for AppSender<M> {
    fn clone(&self) -> Self {
        Self {
            workers: self.workers.clone(),
            tx: self.tx.clone(),
            hwnd: self.hwnd,
        }
    }
}

impl<M> AppSender<M> {
    /// Enqueue `message` and wake the target window if it is still open.
    /// Returns `false` if the receiver has been dropped.
    pub fn send(&self, message: M) -> bool {
        if self.tx.send(message).is_err() {
            return false;
        }
        if let Ok(pool) = self.workers.lock() {
            if !pool.closed && self.hwnd != 0 {
                frame::wake(self.hwnd);
            }
        }
        true
    }
}

impl<M> Tasks<M> {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            workers: Arc::default(),
            tx,
            rx,
        }
    }

    pub fn sender(&self, hwnd: isize) -> AppSender<M> {
        AppSender {
            workers: self.workers.clone(),
            tx: self.tx.clone(),
            hwnd,
        }
    }
}

impl<M: Send + 'static> Tasks<M> {
    pub fn start(
        &self,
        hwnd: isize,
        future: impl Future<Output = M> + Send + 'static,
    ) -> std::io::Result<()> {
        let workers = self.workers.clone();
        let tx = self.tx.clone();
        thread::Builder::new()
            .name("ningora-task".into())
            .spawn(move || {
                let signal = Arc::new(Signal {
                    worker: thread::current(),
                    notified: AtomicBool::new(false),
                });
                {
                    let Ok(mut pool) = workers.lock() else {
                        return;
                    };
                    if pool.closed {
                        return;
                    }
                    pool.signals.retain(|s| s.strong_count() != 0);
                    pool.signals.push(Arc::downgrade(&signal));
                }
                let waker = Waker::from(signal.clone());
                let mut cx = Context::from_waker(&waker);
                let mut future = std::pin::pin!(future);
                loop {
                    if workers.lock().map_or(true, |pool| pool.closed) {
                        return;
                    }
                    match future.as_mut().poll(&mut cx) {
                        Poll::Ready(message) => {
                            // Serialize the last wake with scene teardown. No task
                            // holds the lock across user code or a blocking wait.
                            if tx.send(message).is_ok() {
                                if let Ok(pool) = workers.lock() {
                                    if !pool.closed && hwnd != 0 {
                                        frame::wake(hwnd);
                                    }
                                }
                            }
                            return;
                        }
                        Poll::Pending => {
                            // User code inside poll can consume the thread's
                            // unpark token. Remember wakes independently.
                            while !signal.notified.swap(false, Ordering::Acquire) {
                                thread::park();
                            }
                        }
                    }
                }
            })?;
        Ok(())
    }
}

impl<M> Drop for Tasks<M> {
    fn drop(&mut self) {
        if let Ok(mut pool) = self.workers.lock() {
            pool.closed = true;
            for signal in pool.signals.drain(..).filter_map(|s| s.upgrade()) {
                signal.notify();
            }
        }
    }
}
