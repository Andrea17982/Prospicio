//! Motore dei controlli: esiti, limiti di frequenza e riconoscimento delle risposte.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use memchr::memmem;
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::net::{Net, NetError, Reply, Request};

pub const PARALLEL: usize = 48;
const SAME_HOST_PAUSE: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reason {
    Blocked,
    RateLimited,
    Timeout,
    Network,
    Unexpected,
    /// Il sito risponde "presente" anche per nomi inventati.
    Unreliable,
}

/// `Unverifiable` non viene mai trasformato in `NotFound`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Found,
    NotFound,
    Unverifiable(Reason),
}

/// Segnale atteso: codice di stato e, se indicata, una stringa nella risposta.
pub struct Signal<'a> {
    pub status: u16,
    pub text: &'a str,
}

fn contains(body: &[u8], text: &str) -> bool {
    memmem::find(body, text.as_bytes()).is_some()
}

pub fn classify(reply: &Result<Reply, NetError>, present: &Signal, absent: &Signal) -> Outcome {
    let reply = match reply {
        Ok(r) => r,
        Err(NetError::Timeout) => return Outcome::Unverifiable(Reason::Timeout),
        Err(_) => return Outcome::Unverifiable(Reason::Network),
    };
    let has = |s: &Signal| reply.status == s.status && (s.text.is_empty() || contains(&reply.body, s.text));
    let distinct = present.status != absent.status;
    let absent_text = !absent.text.is_empty() && contains(&reply.body, absent.text);
    // Una risposta tagliata può nascondere la stringa di assenza: decide solo il codice.
    let conclusive = !reply.truncated || distinct;
    if has(present) && (distinct || !present.text.is_empty()) && !absent_text && conclusive {
        return Outcome::Found;
    }
    let absent_is_clear = distinct || !absent.text.is_empty();
    if has(absent) && absent_is_clear && (present.text.is_empty() || !has(present)) {
        return Outcome::NotFound;
    }
    Outcome::Unverifiable(match reply.status {
        429 => Reason::RateLimited,
        401 | 403 | 503 => Reason::Blocked,
        _ => Reason::Unexpected,
    })
}

pub async fn check(net: &Net, req: Request<'_>, present: &Signal<'_>, absent: &Signal<'_>) -> Outcome {
    classify(&net.send(req).await, present, absent)
}

/// Una richiesta alla volta per host, con una breve pausa tra l'una e l'altra.
#[derive(Clone, Default)]
pub struct HostGate(Arc<Mutex<HashMap<String, Arc<Semaphore>>>>);

impl HostGate {
    pub async fn run<T>(&self, host: &str, work: impl Future<Output = T>) -> T {
        let gate = self
            .0
            .lock()
            .unwrap()
            .entry(host.to_string())
            .or_insert_with(|| Arc::new(Semaphore::new(1)))
            .clone();
        let _permit = gate.acquire().await.expect("semaforo mai chiuso");
        let out = work.await;
        // La pausa serve solo se qualcuno sta aspettando lo stesso host.
        if Arc::strong_count(&gate) > 2 {
            tokio::time::sleep(SAME_HOST_PAUSE).await;
        }
        out
    }
}

/// Esegue i lavori con al massimo [`PARALLEL`] siti insieme. Annullare il future li interrompe.
pub async fn run_all<F>(jobs: Vec<F>)
where
    F: Future<Output = ()> + Send + 'static,
{
    let limit = Arc::new(Semaphore::new(PARALLEL));
    let mut set = JoinSet::new();
    for job in jobs {
        let limit = limit.clone();
        set.spawn(async move {
            let _permit = limit.acquire().await.expect("semaforo mai chiuso");
            job.await;
        });
    }
    while set.join_next().await.is_some() {}
}
