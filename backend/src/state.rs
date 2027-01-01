//! Backend state module (split from relay main, behaviour unchanged).

use crate::*;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Persisted {
    pub(crate) bundles: HashMap<String, Value>,
    pub(crate) prekeys: HashMap<String, Vec<Value>>,
    pub(crate) envelopes: HashMap<String, Vec<Value>>,
    #[serde(default)]
    pub(crate) invites: HashMap<String, String>,
    #[serde(default)]
    pub(crate) history: HashMap<String, String>,
    #[serde(default)]
    pub(crate) push_subs: HashMap<String, Value>,
}

pub(crate) fn state_file() -> String {
    std::env::var("NOCTURNE_STATE_FILE").unwrap_or_else(|_| "nocturne-relay-state.json".into())
}

pub(crate) fn snapshot_json(inner: &Inner) -> Option<String> {
    // Serialize borrowed views: deep-cloning the whole state on every
    // write multiplied memory several-fold and OOM-killed the free
    // 512Mi instance (29 Dec 2026).
    #[derive(serde::Serialize)]
    struct Borrowed<'a> {
        bundles: &'a HashMap<String, Value>,
        prekeys: &'a HashMap<String, Vec<Value>>,
        envelopes: &'a HashMap<String, Vec<Value>>,
        invites: &'a HashMap<String, String>,
        history: &'a HashMap<String, String>,
        push_subs: &'a HashMap<String, Value>,
    }
    serde_json::to_string(&Borrowed {
        bundles: &inner.bundles,
        prekeys: &inner.prekeys,
        envelopes: &inner.envelopes,
        invites: &inner.invites,
        history: &inner.history,
        push_subs: &inner.push_subs,
    })
    .ok()
}

/// Hard bounds so relay memory cannot grow without limit.
pub(crate) const MAX_PREKEYS_PER_IDENTITY: usize = 60;
pub(crate) const MAX_ENVELOPES_PER_RECIPIENT: usize = 500;
pub(crate) const MAX_ENVELOPE_QUEUE_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const MAX_ONCE_INVITES_PER_IDENTITY: usize = 20;
pub(crate) const MAX_BUNDLE_BYTES: usize = 512 * 1024;
pub(crate) const MAX_HISTORY_BYTES: usize = 1_500_000;

pub(crate) fn value_bytes(v: &Value) -> usize {
    // Cheap upper-bound estimate without serializing.
    match v {
        Value::String(s) => s.len() + 2,
        Value::Array(a) => a.iter().map(value_bytes).sum::<usize>() + 2,
        Value::Object(o) => {
            o.iter()
                .map(|(k, v)| k.len() + 3 + value_bytes(v))
                .sum::<usize>()
                + 2
        }
        _ => 8,
    }
}

/// Trim state to bounds. Called on load and before persist so legacy
/// oversized state (e.g. prekey stacks appended on every app open)
/// shrinks instead of being carried forever.
pub(crate) fn enforce_bounds(inner: &mut Inner) {
    for stack in inner.prekeys.values_mut() {
        if stack.len() > MAX_PREKEYS_PER_IDENTITY {
            // Pops take from the end (newest); drop oldest from front.
            stack.drain(..stack.len() - MAX_PREKEYS_PER_IDENTITY);
        }
    }
    inner.prekeys.retain(|_, v| !v.is_empty());
    for queue in inner.envelopes.values_mut() {
        while queue.len() > MAX_ENVELOPES_PER_RECIPIENT
            || queue.iter().map(value_bytes).sum::<usize>() > MAX_ENVELOPE_QUEUE_BYTES
        {
            if queue.is_empty() {
                break;
            }
            queue.remove(0); // oldest first
        }
    }
    inner.envelopes.retain(|_, v| !v.is_empty());
}

/// Sequential writer to Postgres, set up in `main` when DATABASE_URL
/// is present. Handlers only enqueue the snapshot string, so they
/// never block on the database while holding the state lock, and
/// snapshots are written in order (bursts are coalesced to the
/// latest one).
pub(crate) static DB_WRITER: std::sync::OnceLock<tokio::sync::watch::Sender<Option<String>>> =
    std::sync::OnceLock::new();
pub(crate) static PERSISTENCE_MODE: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
pub(crate) static DB_LAST_WRITE_OK: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Set once the stored snapshot has been read (or confirmed absent).
/// Until then persist() must NOT write to Postgres: a transient load
/// failure at boot once started the relay empty and the first client
/// mutation overwrote the good stored state (1 Jan 2027, v54).
pub(crate) static DB_LOAD_OK: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub(crate) fn persist(inner: &Inner) {
    let Some(json) = snapshot_json(inner) else {
        return;
    };
    // Local file is always written too: it is the dev fallback and a
    // same-instance safety net if a database write fails.
    let _ = std::fs::write(state_file(), &json);
    if !DB_LOAD_OK.load(std::sync::atomic::Ordering::Relaxed) {
        return; // never overwrite stored state we failed to read
    }
    if let Some(tx) = DB_WRITER.get() {
        // Watch channel keeps only the newest snapshot: a slow writer
        // can never accumulate an unbounded queue of full-state copies.
        let _ = tx.send(Some(json));
    }
}

/// TLS unless explicitly disabled or the database is on this machine.
/// Neon and Render's external URLs require TLS; Render's internal
/// URL and local dev databases do not offer it.
pub(crate) fn database_use_tls(url: &str) -> bool {
    if url.contains("sslmode=disable") {
        return false;
    }
    let host = url
        .split("://")
        .nth(1)
        .unwrap_or("")
        .rsplit('@')
        .next()
        .unwrap_or("")
        .split(['/', ':', '?'])
        .next()
        .unwrap_or("");
    !matches!(host, "localhost" | "127.0.0.1" | "::1" | "") && !host.ends_with(".internal")
}

pub(crate) async fn connect_database(
    url: &str,
) -> Result<tokio_postgres::Client, Box<dyn std::error::Error + Send + Sync>> {
    if database_use_tls(url) {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let config = rustls::ClientConfig::builder_with_provider(
            #[allow(deprecated)] // ring provider; aws-lc not vendored
            rustls::crypto::ring::default_provider().into(),
        )
        .with_safe_default_protocol_versions()
        .expect("rustls protocol versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
        let tls = tokio_postgres_rustls::MakeRustlsConnect::new(config);
        let (client, connection) = tokio_postgres::connect(url, tls).await?;
        tokio::spawn(async move {
            if let Err(e) = connection.await {
                eprintln!("nocturne-relay: database connection closed: {e}");
            }
        });
        Ok(client)
    } else {
        let (client, connection) = tokio_postgres::connect(url, tokio_postgres::NoTls).await?;
        tokio::spawn(async move {
            if let Err(e) = connection.await {
                eprintln!("nocturne-relay: database connection closed: {e}");
            }
        });
        Ok(client)
    }
}

pub(crate) const DB_CREATE_TABLE: &str = "CREATE TABLE IF NOT EXISTS nocturne_relay_state (\
    id INTEGER PRIMARY KEY, state TEXT NOT NULL, updated_at TIMESTAMPTZ NOT NULL DEFAULT now())";
pub(crate) const DB_UPSERT: &str = "INSERT INTO nocturne_relay_state (id, state) VALUES (1, $1) \
    ON CONFLICT (id) DO UPDATE SET state = EXCLUDED.state, updated_at = now()";

pub(crate) async fn database_load(url: &str) -> Option<Persisted> {
    for attempt in 0..6 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_secs(2 * attempt)).await;
        }
        let loaded = database_load_once(url).await;
        if DB_LOAD_OK.load(std::sync::atomic::Ordering::Relaxed) {
            return loaded;
        }
        eprintln!(
            "nocturne-relay: database load attempt {} failed, retrying",
            attempt + 1
        );
    }
    eprintln!("nocturne-relay: database load failed after retries; DB writes disabled this boot");
    None
}

async fn database_load_once(url: &str) -> Option<Persisted> {
    let client = match connect_database(url).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("nocturne-relay: could not connect to DATABASE_URL ({e}); falling back to local state file");
            return None;
        }
    };
    if let Err(e) = client.batch_execute(DB_CREATE_TABLE).await {
        eprintln!(
            "nocturne-relay: could not create state table ({e}); falling back to local state file"
        );
        return None;
    }
    match client
        .query_opt("SELECT state FROM nocturne_relay_state WHERE id = 1", &[])
        .await
    {
        Ok(Some(row)) => {
            let raw: String = row.get(0);
            match serde_json::from_str::<Persisted>(&raw) {
                Ok(saved) => {
                    DB_LAST_WRITE_OK.store(true, std::sync::atomic::Ordering::Relaxed);
                    DB_LOAD_OK.store(true, std::sync::atomic::Ordering::Relaxed);
                    Some(saved)
                }
                Err(e) => {
                    eprintln!("nocturne-relay: stored database state did not parse ({e})");
                    None
                }
            }
        }
        Ok(None) => {
            DB_LOAD_OK.store(true, std::sync::atomic::Ordering::Relaxed);
            None
        }
        Err(e) => {
            eprintln!("nocturne-relay: could not read database state ({e})");
            None
        }
    }
}

pub(crate) fn spawn_database_writer(url: String) {
    let (tx, mut rx) = tokio::sync::watch::channel::<Option<String>>(None);
    if DB_WRITER.set(tx).is_err() {
        return;
    }
    tokio::spawn(async move {
        let mut client: Option<tokio_postgres::Client> = None;
        while rx.changed().await.is_ok() {
            // Debounce bursts: wait briefly, then take only the newest.
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            let json = rx.borrow_and_update().clone();
            let Some(json) = json else { continue };
            let mut written = false;
            // Retry with backoff: during a deploy the database
            // connection can close and an immediate reconnect can
            // fail transiently; without retries the snapshot (and
            // the health flag) would stay unsaved until the next
            // unrelated state change.
            for attempt in 0..8 {
                if attempt > 0 {
                    tokio::time::sleep(std::time::Duration::from_secs(
                        (1u64 << attempt.min(4)).min(15),
                    ))
                    .await;
                }
                if client.is_none() {
                    match connect_database(&url).await {
                        Ok(c) => {
                            if c.batch_execute(DB_CREATE_TABLE).await.is_ok() {
                                client = Some(c);
                            }
                        }
                        Err(e) => {
                            eprintln!(
                                "nocturne-relay: database connect failed (attempt {}): {e}",
                                attempt + 1
                            )
                        }
                    }
                }
                if let Some(c) = &client {
                    match c.execute(DB_UPSERT, &[&json]).await {
                        Ok(_) => {
                            written = true;
                            break;
                        }
                        Err(e) => {
                            eprintln!(
                                "nocturne-relay: database state write failed (attempt {}): {e}",
                                attempt + 1
                            );
                            client = None; // reconnect next attempt
                        }
                    }
                }
            }
            DB_LAST_WRITE_OK.store(written, std::sync::atomic::Ordering::Relaxed);
            if !written {
                eprintln!("nocturne-relay: WARNING state snapshot not saved to database; local file copy kept");
            }
        }
    });
}

#[derive(Default)]
pub(crate) struct Inner {
    pub(crate) bundles: HashMap<String, Value>,
    pub(crate) prekeys: HashMap<String, Vec<Value>>,
    pub(crate) envelopes: HashMap<String, Vec<Value>>,
    pub(crate) invites: HashMap<String, String>,
    pub(crate) history: HashMap<String, String>,
    pub(crate) push_subs: HashMap<String, Value>,
    /// recipient_id -> live delivery channel
    pub(crate) live: HashMap<String, broadcast::Sender<String>>,
    /// rate-limit buckets: key -> (count, window start). Memory only.
    pub(crate) rate: HashMap<String, (u32, Instant)>,
}

pub(crate) type Shared = Arc<Mutex<Inner>>;
