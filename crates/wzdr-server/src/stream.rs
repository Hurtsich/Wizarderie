//! Broadcast pump from `Store::subscribe()` to SSE clients and `lead/wait`, and the comments of an
//! SSE stream.

use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use axum::response::sse::Event as SseEvent;
use tokio::sync::broadcast;
use tokio::time::{Instant, Sleep};
use tokio_stream::Stream;
use wzdr_core::model::Event;
use wzdr_store::Store;

const BROADCAST_CAPACITY: usize = 1024;

/// Spawns one background thread draining `Store::subscribe()` into a Tokio broadcast channel.
/// Exits when the store is dropped and its subscriber channel closes.
pub(crate) fn spawn_pump(store: Arc<Store>) -> broadcast::Sender<Event> {
    let rx = store.subscribe();
    let (tx, _rx) = broadcast::channel(BROADCAST_CAPACITY);
    let tx_clone = tx.clone();
    let _ = std::thread::Builder::new().name("wzdr-sse-pump".into()).spawn(move || {
        while let Ok(event) = rx.recv() {
            let _ = tx_clone.send(event);
        }
    });
    tx
}

/// How long after the last event of the stream each trailing comment leaves.
///
/// A WebKit 2.52 page keeps the end of an event that reached it in two network reads until the next
/// bytes arrive, and holds a comment that lands while the page is busy the same way: hence a short
/// series, each one a separate write (`docs/decisions/2026-12-11-sse-trailing-comments.md`).
pub(crate) const TRAILING_COMMENTS: [Duration; 4] = [
    Duration::from_millis(20),
    Duration::from_millis(100),
    Duration::from_millis(500),
    Duration::from_millis(2500),
];
/// Once the trailing comments are out, one comment every `KEEPALIVE` while the stream is idle.
pub(crate) const KEEPALIVE: Duration = Duration::from_secs(15);

/// An SSE stream with its comments: the trailing ones after each burst of events, then the keep-alive.
pub(crate) struct Commented<S> {
    inner: S,
    trailing: &'static [Duration],
    keepalive: Duration,
    timer: Pin<Box<Sleep>>,
    /// When the last event left.
    last: Instant,
    /// How many trailing comments have followed it; `trailing.len()` once the keep-alive took over.
    sent: usize,
    /// When the next comment is due, and whether `timer` is set on it.
    due: Instant,
    armed: bool,
}

/// `inner` followed by `TRAILING_COMMENTS` after each burst, and by a keep-alive every `KEEPALIVE`.
pub(crate) fn commented<S>(inner: S) -> Commented<S> {
    Commented::new(inner, &TRAILING_COMMENTS, KEEPALIVE)
}

impl<S> Commented<S> {
    fn new(inner: S, trailing: &'static [Duration], keepalive: Duration) -> Commented<S> {
        let now = Instant::now();
        Commented {
            inner,
            trailing,
            keepalive,
            timer: Box::pin(tokio::time::sleep_until(now + keepalive)),
            last: now,
            sent: trailing.len(),
            due: now + keepalive,
            armed: true,
        }
    }
}

impl<S> Stream for Commented<S>
where
    S: Stream<Item = Result<SseEvent, Infallible>> + Unpin,
{
    type Item = Result<SseEvent, Infallible>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        match Pin::new(&mut this.inner).poll_next(cx) {
            Poll::Ready(Some(item)) => {
                // The series starts again after each event; the timer is set once the burst is over.
                this.last = Instant::now();
                this.sent = 0;
                this.due =
                    this.trailing.first().map_or(this.last + this.keepalive, |d| this.last + *d);
                this.armed = false;
                return Poll::Ready(Some(item));
            }
            Poll::Ready(None) => return Poll::Ready(None),
            Poll::Pending => {}
        }
        if !this.armed {
            this.timer.as_mut().reset(this.due);
            this.armed = true;
        }
        if this.timer.as_mut().poll(cx).is_pending() {
            return Poll::Pending;
        }
        this.sent = (this.sent + 1).min(this.trailing.len());
        this.due = match this.trailing.get(this.sent) {
            Some(after) => this.last + *after,
            None => Instant::now() + this.keepalive,
        };
        this.armed = false;
        Poll::Ready(Some(Ok(SseEvent::default().comment(""))))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::sync::mpsc;
    use tokio::time::Instant;
    use tokio_stream::StreamExt;
    use tokio_stream::wrappers::ReceiverStream;

    use super::{Commented, SseEvent};

    const TRAILING: [Duration; 3] =
        [Duration::from_millis(40), Duration::from_millis(120), Duration::from_millis(300)];
    const KEEPALIVE: Duration = Duration::from_secs(1);
    /// What a loaded machine may add to a timer; under `KEEPALIVE`, so that a comment too many or
    /// one missing shows where the keep-alive takes over.
    const LATE: Duration = Duration::from_millis(400);

    /// The next item: whether it is a comment, and how long after `since` it came.
    async fn next<S>(stream: &mut S, since: Instant) -> (bool, Duration)
    where
        S: tokio_stream::Stream<Item = Result<SseEvent, std::convert::Infallible>> + Unpin,
    {
        let Some(Ok(item)) = stream.next().await else {
            panic!("the stream ended");
        };
        // An event carries a `data` field; a comment built by `comment("")` is `:\n\n` alone.
        (!format!("{item:?}").contains("data"), since.elapsed())
    }

    fn assert_at(what: &str, got: (bool, Duration), comment: bool, at: Duration) {
        assert_eq!(got.0, comment, "{what}: comment or event");
        assert!(got.1 >= at && got.1 < at + LATE, "{what}: due at {at:?}, came at {:?}", got.1);
    }

    #[tokio::test]
    async fn t09c_comments_trail_the_last_event_then_keep_alive() {
        let (tx, rx) = mpsc::channel(8);
        let mut stream = Commented::new(ReceiverStream::new(rx), &TRAILING, KEEPALIVE);

        // Before any event: nothing but the keep-alive.
        let start = Instant::now();
        assert_at("first keep-alive", next(&mut stream, start).await, true, KEEPALIVE);

        // After an event: one comment at each delay counted from the event, none in the same instant.
        tx.send(Ok(SseEvent::default().data("one"))).await.unwrap();
        let event = Instant::now();
        assert_at("event one", next(&mut stream, event).await, false, Duration::ZERO);
        assert_at("first trailing", next(&mut stream, event).await, true, TRAILING[0]);

        // A new event starts the series again.
        tx.send(Ok(SseEvent::default().data("two"))).await.unwrap();
        let event = Instant::now();
        assert_at("event two", next(&mut stream, event).await, false, Duration::ZERO);
        for (i, after) in TRAILING.iter().enumerate() {
            assert_at(&format!("trailing {i}"), next(&mut stream, event).await, true, *after);
        }

        // Then the keep-alive, counted from the last comment.
        let last = Instant::now();
        assert_at(
            "keep-alive",
            next(&mut stream, last).await,
            true,
            KEEPALIVE - Duration::from_millis(5),
        );
        let last = Instant::now();
        assert_at(
            "keep-alive again",
            next(&mut stream, last).await,
            true,
            KEEPALIVE - Duration::from_millis(5),
        );

        drop(tx);
        assert!(stream.next().await.is_none(), "the stream ends with its source");
    }
}
