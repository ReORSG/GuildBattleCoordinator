mod assignment;
pub mod matching;

use crate::rpc::{self, Failure};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
#[derive(Clone, serde::Deserialize)]
pub struct Endpoint {
    pub instance_id: String,
    pub url: String,
    pub ready: bool,
}
pub struct Coordinator {
    pub client: reqwest::Client,
    pub private_url: String,
    missing_since: BTreeMap<String, Instant>,
    last_assigned: BTreeMap<String, u64>,
    pub missing_grace: Duration,
}

impl Coordinator {
    pub fn new(client: reqwest::Client, private_url: String) -> Self {
        Self {
            client,
            private_url,
            missing_since: BTreeMap::new(),
            last_assigned: BTreeMap::new(),
            missing_grace: Duration::from_secs(15),
        }
    }
    async fn private<Q: prost::Message, R: prost::Message + Default>(
        &self,
        method: &str,
        request: Q,
    ) -> Result<R, Failure> {
        rpc::call(
            &self.client,
            &self.private_url,
            &format!("/v1/private/{method}"),
            request,
            None,
            None,
        )
        .await
    }
}
