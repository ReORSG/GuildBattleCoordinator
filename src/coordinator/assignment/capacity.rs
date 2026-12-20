use super::{Coordinator, Endpoint};
use crate::{
    protocol::game::privateapi::{GetGameServerCapacityRequest, GetGameServerCapacityResponse},
    rpc,
};
use std::collections::BTreeSet;

pub(super) struct Candidate {
    pub(super) endpoint: Endpoint,
    pub(super) capacity: GetGameServerCapacityResponse,
    pub(super) last: u64,
}
impl Coordinator {
    pub(super) async fn capacities(
        &self,
        endpoints: &[Endpoint],
        blocked: &BTreeSet<String>,
    ) -> Vec<Candidate> {
        let mut candidates = Vec::new();
        for endpoint in endpoints
            .iter()
            .filter(|e| e.ready && !blocked.contains(&e.instance_id))
        {
            let capacity: Result<GetGameServerCapacityResponse, _> = rpc::call(
                &self.client,
                &endpoint.url,
                "/v1/control/GetGameServerCapacity",
                GetGameServerCapacityRequest {},
                None,
                None,
            )
            .await;
            if let Ok(capacity) = capacity {
                if capacity.game_server_instance_id != endpoint.instance_id
                    || !capacity.accept_new_guild_battle
                    || capacity.available_guild_battle_count == 0
                    || capacity.total_guild_battle_thread_count == 0
                    || capacity.available_guild_battle_thread_count
                        > capacity.total_guild_battle_thread_count
                {
                    continue;
                }
                candidates.push(Candidate {
                    endpoint: endpoint.clone(),
                    capacity,
                    last: self
                        .last_assigned
                        .get(&endpoint.instance_id)
                        .copied()
                        .unwrap_or(0),
                });
            }
        }
        candidates
    }
}
pub(super) fn compare(a: &Candidate, b: &Candidate) -> std::cmp::Ordering {
    let a_cap = &a.capacity;
    let b_cap = &b.capacity;
    // Compare occupied/total without float rounding: a.occupied * b.total versus b.occupied * a.total.
    let a_use = u64::from(
        a_cap.total_guild_battle_thread_count - a_cap.available_guild_battle_thread_count,
    ) * u64::from(b_cap.total_guild_battle_thread_count);
    let b_use = u64::from(
        b_cap.total_guild_battle_thread_count - b_cap.available_guild_battle_thread_count,
    ) * u64::from(a_cap.total_guild_battle_thread_count);
    b_cap
        .available_guild_battle_thread_count
        .cmp(&a_cap.available_guild_battle_thread_count)
        .then(a_use.cmp(&b_use))
        .then(a.last.cmp(&b.last))
        .then(a.endpoint.instance_id.cmp(&b.endpoint.instance_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(id: &str, total: u32, available: u32, last: u64) -> Candidate {
        Candidate {
            endpoint: Endpoint {
                instance_id: id.into(),
                url: String::new(),
                ready: true,
            },
            capacity: GetGameServerCapacityResponse {
                total_guild_battle_thread_count: total,
                available_guild_battle_thread_count: available,
                ..Default::default()
            },
            last,
        }
    }

    #[test]
    fn capacity_order_preserves_all_tie_breakers() {
        assert!(compare(&candidate("z", 8, 3, 99), &candidate("a", 2, 2, 0)).is_lt());
        assert!(compare(&candidate("z", 4, 2, 99), &candidate("a", 8, 2, 0)).is_lt());
        assert!(compare(&candidate("z", 4, 2, 1), &candidate("a", 4, 2, 2)).is_lt());
        assert!(compare(&candidate("a", 4, 2, 1), &candidate("b", 4, 2, 1)).is_lt());
    }
}
