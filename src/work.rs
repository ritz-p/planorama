use crate::generation::budget::{Failure, Limit};
use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

std::thread_local! {
    static REMAINING: Cell<usize> = const { Cell::new(usize::MAX) };
    static LIMITED: Cell<bool> = const { Cell::new(false) };
    static FAILURE: Cell<Option<Failure>> = const { Cell::new(None) };
    static SEARCH_REMAINING: Cell<usize> = const { Cell::new(usize::MAX) };
}

pub(crate) fn with_search_budget<T>(remaining: &mut usize, run: impl FnOnce() -> T) -> T {
    struct Restore<'a>(&'a mut usize, usize);
    impl Drop for Restore<'_> {
        fn drop(&mut self) {
            *self.0 = SEARCH_REMAINING.replace(self.1);
        }
    }
    let previous = SEARCH_REMAINING.replace(*remaining);
    let _restore = Restore(remaining, previous);
    run()
}

pub(crate) async fn search_work(amount: usize) {
    if limited() {
        let remaining = SEARCH_REMAINING.get();
        Limit::Routing.check(amount, remaining).await;
        SEARCH_REMAINING.set(remaining - amount);
    }
}

pub(crate) fn limited() -> bool {
    LIMITED.get()
}

impl Limit {
    pub(crate) async fn check(self, used: usize, maximum: usize) {
        std::future::poll_fn(|_| {
            if LIMITED.get() && used > maximum {
                FAILURE.set(Some(Failure::Limit(self)));
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await
    }
}

pub(crate) async fn checkpoint() {
    check_memory(0).await;
    std::future::poll_fn(|_| {
        REMAINING.with(|remaining| match remaining.get() {
            0 => Poll::Pending,
            usize::MAX => Poll::Ready(()),
            units => {
                remaining.set(units - 1);
                Poll::Ready(())
            }
        })
    })
    .await
}

pub(crate) async fn check_memory(additional: u64) {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = additional;
    std::future::poll_fn(|_| {
        #[cfg(target_arch = "wasm32")]
        if LIMITED.get() && !crate::generation::memory::available(additional) {
            FAILURE.set(Some(crate::Error::MemoryLimit.into()));
            return Poll::Pending;
        }
        Poll::Ready(())
    })
    .await
}

pub(crate) async fn check_allocation(succeeded: bool) {
    std::future::poll_fn(|_| {
        if succeeded {
            Poll::Ready(())
        } else {
            FAILURE.set(Some(crate::Error::MemoryLimit.into()));
            Poll::Pending
        }
    })
    .await
}

pub(crate) async fn filled_vec<T: Clone>(value: T, length: usize) -> Vec<T> {
    if !limited() {
        return vec![value; length];
    }
    check_memory((length as u64).saturating_mul(std::mem::size_of::<T>() as u64)).await;
    let mut values = Vec::new();
    check_allocation(values.try_reserve_exact(length).is_ok()).await;
    values.resize(length, value);
    values
}

pub(crate) fn step<F: Future + ?Sized>(
    future: Pin<&mut F>,
    units: usize,
    limited: bool,
) -> Result<Poll<F::Output>, Failure> {
    struct Restore(usize, bool, Option<Failure>);
    impl Drop for Restore {
        fn drop(&mut self) {
            REMAINING.set(self.0);
            LIMITED.set(self.1);
            FAILURE.set(self.2);
        }
    }
    let _restore = Restore(
        REMAINING.replace(units),
        LIMITED.replace(limited),
        FAILURE.replace(None),
    );
    let result = future.poll(&mut Context::from_waker(Waker::noop()));
    match FAILURE.get() {
        Some(failure) => Err(failure),
        None => Ok(result),
    }
}

pub(crate) fn complete<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    match step(future.as_mut(), usize::MAX, false).expect("synchronous work has no browser budget")
    {
        Poll::Ready(output) => output,
        Poll::Pending => unreachable!("unlimited work completes synchronously"),
    }
}

pub(crate) fn unlimited() -> bool {
    !limited() && REMAINING.get() == usize::MAX
}
