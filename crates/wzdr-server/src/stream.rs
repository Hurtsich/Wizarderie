//! Broadcast pump from `Store::subscribe()` to SSE clients and `lead/wait`.

use std::sync::Arc;

use tokio::sync::broadcast;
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
