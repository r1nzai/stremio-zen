//! How long each addon takes, so that a slow one can be seen.

use std::{
    collections::{BTreeMap, VecDeque},
    sync::Mutex,
    time::Duration,
};

const KEPT: usize = 50;

#[derive(Default)]
pub struct Timings(Mutex<BTreeMap<String, Host>>);

#[derive(Default)]
struct Host {
    network: VecDeque<Duration>,
    failed: usize,
    from_disk: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HostTiming {
    pub host: String,
    /// Requests that went to the network, of the last 50.
    pub requests: usize,
    pub median: Duration,
    pub slowest: Duration,
    pub failed: usize,
    /// Answered from disk without waiting.
    pub from_disk: usize,
}

impl Timings {
    pub fn network(&self, host: &str, took: Duration, ok: bool) {
        let mut hosts = self.0.lock().expect("timings");
        let entry = hosts.entry(host.to_owned()).or_default();
        if entry.network.len() == KEPT {
            entry.network.pop_front();
        }
        entry.network.push_back(took);
        entry.failed += usize::from(!ok);
    }

    pub fn from_disk(&self, host: &str) {
        let mut hosts = self.0.lock().expect("timings");
        hosts.entry(host.to_owned()).or_default().from_disk += 1;
    }

    /// The slowest first.
    pub fn report(&self) -> Vec<HostTiming> {
        let hosts = self.0.lock().expect("timings");
        let mut report: Vec<_> = hosts
            .iter()
            .map(|(host, entry)| {
                let mut times: Vec<_> = entry.network.iter().copied().collect();
                times.sort();
                HostTiming {
                    host: host.clone(),
                    requests: times.len(),
                    median: times.get(times.len() / 2).copied().unwrap_or_default(),
                    slowest: times.last().copied().unwrap_or_default(),
                    failed: entry.failed,
                    from_disk: entry.from_disk,
                }
            })
            .collect();
        report.sort_by_key(|timing| std::cmp::Reverse(timing.median));
        report
    }
}
