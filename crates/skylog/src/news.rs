//! Tells a task of the window that something happened on another thread. The
//! task sleeps until then: nobody has to ask in every frame.

use std::{
    future, mem,
    sync::{Mutex, PoisonError},
    task::{Poll, Waker},
};

#[derive(Default)]
pub(crate) struct News(Mutex<State>);

#[derive(Default)]
struct State {
    /// Whether something happened that `come` has not told yet.
    came: bool,
    /// Of the task that waits.
    waker: Option<Waker>,
}

impl News {
    /// Something happened. Called on any thread, and does next to nothing.
    pub fn tell(&self) {
        let waker = {
            let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            state.came = true;
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// Waits until something happened since the last time. All that happened
    /// until then counts once. For one task only.
    pub async fn come(&self) {
        future::poll_fn(|cx| {
            let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if mem::take(&mut state.came) {
                Poll::Ready(())
            } else {
                state.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        })
        .await;
    }
}
