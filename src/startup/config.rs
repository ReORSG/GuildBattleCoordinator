use crate::{
    coordinator::{Coordinator, Endpoint},
    transport::Error,
};
use std::{collections::BTreeSet, sync::Arc, time::Duration};
use tokio::sync::Mutex;

use super::operations::{self, Listener, Operations};
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    internal_ca: String,
    internal_identity: String,
    private_url: String,
    endpoints: Vec<Endpoint>,
    kubernetes: Option<crate::discovery::Kubernetes>,
    reconcile_seconds: u64,
    operations: Option<Listener>,
}

pub(super) struct EndpointSource {
    endpoints: Vec<Endpoint>,
    kubernetes: Option<crate::discovery::Kubernetes>,
}

impl EndpointSource {
    pub async fn discover(&self) -> Result<Vec<Endpoint>, Error> {
        match &self.kubernetes {
            Some(kubernetes) => kubernetes.endpoints().await,
            None => Ok(self.endpoints.clone()),
        }
    }
}

pub(super) fn unix_micros(now: time::OffsetDateTime) -> Result<u64, std::num::TryFromIntError> {
    // UNIX microseconds = UNIX nanoseconds / 1,000.
    u64::try_from(now.unix_timestamp_nanos() / 1000)
}
pub async fn run() -> Result<(), Error> {
    let path = std::env::args()
        .nth(1)
        .ok_or("configuration JSON path required")?;
    let config: Config = serde_json::from_slice(&tokio::fs::read(path).await?)?;
    if config.reconcile_seconds == 0 || config.reconcile_seconds > 30 {
        return Err("reconcile interval must be 1..30 seconds".into());
    }
    if config.kubernetes.is_some() && !config.endpoints.is_empty() {
        return Err("choose Kubernetes or development endpoints".into());
    }
    let client =
        crate::transport::internal_client(&config.internal_ca, &config.internal_identity).await?;
    let state = Operations {
        coordinator: Arc::new(Mutex::new(Coordinator::new(client, config.private_url))),
        endpoints: Arc::new(EndpointSource {
            endpoints: config.endpoints,
            kubernetes: config.kubernetes,
        }),
    };
    let listener = async {
        match config.operations {
            Some(listener) => operations::serve(listener, state.clone()).await,
            None => std::future::pending().await,
        }
    };
    tokio::select! {
        result = listener => result,
        result = reconcile_periodically(&state, config.reconcile_seconds) => result,
        signal = tokio::signal::ctrl_c() => { signal?; Ok(()) }
    }
}

async fn reconcile_periodically(state: &Operations, seconds: u64) -> Result<(), Error> {
    let mut completed = BTreeSet::new();
    let mut interval = tokio::time::interval(Duration::from_secs(seconds));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        let now = time::OffsetDateTime::now_utc().to_offset(time::UtcOffset::from_hms(9, 0, 0)?);
        let micros = unix_micros(now)?;
        let mut coordinator = state.coordinator.lock().await;
        // YYYYMMDD = year * 10000 + month * 100 + day.
        let ymd = now.year() as u64 * 10_000
            + u64::from(u8::from(now.month())) * 100
            + u64::from(now.day());
        completed.retain(|(date, _)| *date == ymd);
        for (slot, (hour, minute)) in [(11, 30), (12, 15), (13, 0), (21, 0), (22, 0), (23, 0)]
            .into_iter()
            .enumerate()
        {
            let start = now
                .date()
                .with_hms(hour, minute, 0)?
                .assume_offset(now.offset());
            let remaining = (start - now).whole_seconds();
            if (0..=300).contains(&remaining) && !completed.contains(&(ymd, slot)) {
                match coordinator
                    .match_slot(micros, slot as i32, ymd, micros)
                    .await
                {
                    Ok(()) => {
                        completed.insert((ymd, slot));
                    }
                    Err(_) => {
                        eprintln!("GuildBattle matching failed; slot={slot}");
                    }
                }
            }
        }
        let endpoints = match state.endpoints.discover().await {
            Ok(endpoints) => endpoints,
            // A discovery outage is not proof that every owner disappeared.
            Err(_) => {
                eprintln!("EndpointSlice discovery failed");
                continue;
            }
        };
        match coordinator.reconcile(&endpoints, micros).await {
            Ok(unassigned) if !unassigned.is_empty() => {
                eprintln!(
                    "GuildBattle capacity unavailable; unassigned={}",
                    unassigned.len()
                );
            }
            Ok(_) => {}
            Err(_) => {
                eprintln!("GuildBattle reconciliation failed");
            }
        }
    }
}
