//! What core needs from the machine: the network, storage, tasks and the time.

use std::{
    future::Future,
    path::Path,
    pin::Pin,
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use futures::{FutureExt, channel::mpsc::UnboundedSender};
use http::{HeaderMap, HeaderValue, Method, Request, StatusCode, header};
use serde::{Deserialize, Serialize};
use stremio_core::{
    models::{ctx::Ctx, streaming_server::StreamingServer},
    runtime::{ConditionalSend, Env, EnvError, EnvFuture, TryEnvFuture},
    types::remote_config::ClientInfo,
};
use tokio::sync::{mpsc, oneshot};
use url::Url;

use crate::{cache::AddonCache, runtime::Change, store::Store, timing::Timings};

type Job = Pin<Box<dyn Future<Output = ()> + Send>>;

/// Core reaches its Env through functions without a `self`, so there's one for the process.
static SHARED: OnceLock<Shared> = OnceLock::new();

pub(crate) struct Shared {
    pub tokio: tokio::runtime::Runtime,
    pub timings: Timings,
    pub http: reqwest::Client,
    store: Store,
    cache: AddonCache,
    /// Jobs that must keep their order: core's writes to storage.
    in_order: mpsc::UnboundedSender<Job>,
    changes: UnboundedSender<Change>,
    /// What's being told to a server, rather than asked.
    sending: AtomicUsize,
}

/// Core's [`Env`] on this machine.
pub enum DesktopEnv {}

impl DesktopEnv {
    /// Once, before core starts.
    pub(crate) fn init(folder: &Path, changes: UnboundedSender<Change>) -> Result<(), EnvError> {
        let tokio = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("bridge")
            .enable_all()
            .build()
            .map_err(|error| EnvError::Other(error.to_string()))?;
        let http = reqwest::Client::builder()
            .user_agent(concat!("stremio-zen/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            // An addon may work for a while, but one that never answers mustn't load for ever.
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|error| EnvError::Other(error.to_string()))?;
        let (in_order, mut jobs) = mpsc::unbounded_channel::<Job>();
        tokio.spawn(async move {
            while let Some(job) = jobs.recv().await {
                job.await;
            }
        });
        let shared = Shared {
            store: Store::new(folder.join("core")).map_err(|_| EnvError::StorageUnavailable)?,
            cache: AddonCache::new(folder.join("addons"))
                .map_err(|_| EnvError::StorageUnavailable)?,
            timings: Timings::default(),
            tokio,
            http,
            in_order,
            changes,
            sending: AtomicUsize::new(0),
        };
        SHARED
            .set(shared)
            .map_err(|_| EnvError::Other("Core has already been started".into()))
    }

    pub(crate) fn shared() -> &'static Shared {
        SHARED.get().expect("DesktopEnv::init comes first")
    }

    /// Waits, for a moment, until what core has asked to be written and sent is: before the app
    /// quits. What isn't sent by then goes with the next start's sync.
    pub(crate) fn finish(patience: Duration) {
        let shared = Self::shared();
        let (done, written) = oneshot::channel();
        let _ = shared.in_order.send(Box::pin(async {
            let _ = done.send(());
        }));
        let sent = async {
            while shared.sending.load(Ordering::Acquire) > 0 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let all = async { tokio::join!(written, sent) };
        let _ = shared
            .tokio
            .block_on(async { tokio::time::timeout(patience, all).await });
    }
}

/// Counts for as long as it's held.
struct Sending(&'static AtomicUsize);

impl Drop for Sending {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

impl Shared {
    fn sending(&'static self) -> Sending {
        self.sending.fetch_add(1, Ordering::Acquire);
        Sending(&self.sending)
    }

    /// The body of an answer: from disk when it's kept there, with a refresh behind it if it's old.
    async fn get(
        &'static self,
        method: Method,
        url: Url,
        headers: HeaderMap,
        body: Option<Vec<u8>>,
    ) -> Result<Vec<u8>, EnvError> {
        if method != Method::GET || !AddonCache::keeps(&url) {
            return self.send(method, url, headers, body).await;
        }
        if let Some(kept) = self.cache.get(url.as_str()) {
            self.timings.kept(url.host_str().unwrap_or_default());
            if !kept.fresh && self.cache.begin(url.as_str()) {
                self.tokio.spawn(async move {
                    if let Ok(body) = self.send(method, url.clone(), headers, None).await
                        && self.keep(&url, &body)
                    {
                        let _ = self.changes.unbounded_send(Change::Refreshed);
                    }
                    self.cache.end(url.as_str());
                });
            }
            return Ok(kept.body);
        }
        let body = self.send(method, url.clone(), headers, None).await?;
        self.keep(&url, &body);
        Ok(body)
    }

    /// Keeps an answer if it's JSON (an error page isn't), and says whether it's news.
    fn keep(&self, url: &Url, body: &[u8]) -> bool {
        if serde_json::from_slice::<serde::de::IgnoredAny>(body).is_err() {
            return false;
        }
        self.cache.put(url.as_str(), body).unwrap_or_else(|error| {
            tracing::warn!("an addon's answer couldn't be kept: {error}");
            false
        })
    }

    async fn send(
        &self,
        method: Method,
        url: Url,
        headers: HeaderMap,
        body: Option<Vec<u8>>,
    ) -> Result<Vec<u8>, EnvError> {
        // The host alone goes in the log: the rest of an addon's address can hold a password.
        let host = url.host_str().unwrap_or_default().to_owned();
        let started = Instant::now();
        let request = self
            .http
            .request(method, url)
            .headers(headers)
            .body(body.unwrap_or_default());
        let answer = async {
            let response = request.send().await?;
            let status = response.status();
            Ok::<_, reqwest::Error>((status, response.bytes().await?))
        }
        .await;
        let result = match answer {
            Ok((StatusCode::OK, body)) => Ok(body.to_vec()),
            Ok((status, _)) => Err(format!("Unexpected HTTP status code {}", status.as_u16())),
            Err(error) if error.is_timeout() => Err("It took too long to answer".to_owned()),
            Err(error) if error.is_connect() => Err("It can't be reached".to_owned()),
            Err(_) => Err("The connection broke".to_owned()),
        };
        let took = started.elapsed();
        self.timings.network(&host, took, result.is_ok());
        tracing::debug!(
            host,
            ms = took.as_millis() as u64,
            ok = result.is_ok(),
            "fetched"
        );
        result.map_err(EnvError::Fetch)
    }
}

fn address(uri: &http::Uri) -> Result<Url, EnvError> {
    Url::parse(&uri.to_string()).map_err(|_| EnvError::Fetch("That isn't a web address".into()))
}

fn read<T: for<'de> Deserialize<'de>>(body: &[u8]) -> Result<T, EnvError> {
    let mut json = serde_json::Deserializer::from_slice(body);
    serde_path_to_error::deserialize(&mut json).map_err(|error| EnvError::Fetch(error.to_string()))
}

impl Env for DesktopEnv {
    fn fetch<
        IN: Serialize + ConditionalSend + 'static,
        OUT: for<'de> Deserialize<'de> + ConditionalSend + 'static,
    >(
        request: Request<IN>,
    ) -> TryEnvFuture<OUT> {
        let (mut parts, body) = request.into_parts();
        // As the official web app sends it: JSON, and nothing for null or a GET.
        let body = serde_json::to_vec(&body)
            .map(|body| (parts.method != Method::GET && body != b"null").then_some(body));
        // From now, not from when it's first run: the app may be on its way out.
        let sending = (parts.method != Method::GET).then(|| Self::shared().sending());
        async move {
            let body = body?;
            if body.is_some() {
                parts
                    .headers
                    .entry(header::CONTENT_TYPE)
                    .or_insert(HeaderValue::from_static("application/json"));
            }
            let url = address(&parts.uri)?;
            let answer = Self::shared()
                .get(parts.method, url, parts.headers, body)
                .await?;
            drop(sending);
            read(&answer)
        }
        .boxed()
    }

    fn fetch_text(request: Request<()>) -> TryEnvFuture<String> {
        let (parts, ()) = request.into_parts();
        async move {
            let url = address(&parts.uri)?;
            let answer = Self::shared()
                .send(parts.method, url, parts.headers, None)
                .await?;
            String::from_utf8(answer).map_err(|error| EnvError::Fetch(error.to_string()))
        }
        .boxed()
    }

    fn get_storage<T: for<'de> Deserialize<'de> + ConditionalSend + 'static>(
        key: &str,
    ) -> TryEnvFuture<Option<T>> {
        let store = &Self::shared().store;
        let value = match store.read(key) {
            Err(error) => Err(EnvError::StorageReadError(error.to_string())),
            Ok(None) => Ok(None),
            Ok(Some(bytes)) => Ok(serde_json::from_slice(&bytes)
                .inspect_err(|error| {
                    // Most of it is synced, so losing a broken file costs less than not starting.
                    tracing::error!(key, "storage can't be read and is set aside: {error}");
                    store.set_aside(key);
                })
                .ok()),
        };
        futures::future::ready(value).boxed()
    }

    fn set_storage<T: Serialize>(key: &str, value: Option<&T>) -> TryEnvFuture<()> {
        let key = key.to_owned();
        let value = value.map(serde_json::to_vec).transpose();
        async move {
            let value = value?;
            let write = move || Self::shared().store.write(&key, value.as_deref());
            match tokio::task::spawn_blocking(write).await {
                Ok(Ok(())) => Ok(()),
                Ok(Err(error)) => Err(EnvError::StorageWriteError(error.to_string())),
                Err(error) => Err(EnvError::StorageWriteError(error.to_string())),
            }
        }
        .boxed()
    }

    fn exec_concurrent<F: Future<Output = ()> + ConditionalSend + 'static>(future: F) {
        Self::shared().tokio.spawn(future);
    }

    fn exec_sequential<F: Future<Output = ()> + ConditionalSend + 'static>(future: F) {
        let _ = Self::shared().in_order.send(Box::pin(future));
    }

    fn now() -> DateTime<Utc> {
        Utc::now()
    }

    /// Nothing is sent to anyone.
    fn flush_analytics() -> EnvFuture<'static, ()> {
        futures::future::ready(()).boxed()
    }

    fn client_info() -> ClientInfo {
        ClientInfo {
            platform: "unknown".into(),
            os: None,
            app_version: None,
            shell_version: None,
            installation_id: None,
            notification_templates: vec![],
        }
    }

    fn analytics_context(_: &Ctx, _: &StreamingServer, _: &str) -> serde_json::Value {
        serde_json::Value::Null
    }

    #[cfg(debug_assertions)]
    fn log(message: String) {
        tracing::debug!(target: "stremio_core", "{message}");
    }
}
