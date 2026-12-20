use super::{BTreeSet, Coordinator, Endpoint, Failure};
use crate::protocol::game::privateapi::*;
use std::time::Instant;
impl Coordinator {
    pub async fn reconcile(
        &mut self,
        endpoints: &[Endpoint],
        now: u64,
    ) -> Result<Vec<u64>, Failure> {
        let state: GetGuildBattleCoordinationStateResponse = self
            .private(
                "GetGuildBattleCoordinationState",
                GetGuildBattleCoordinationStateRequest {},
            )
            .await?;
        let mut pending = Vec::new();
        let mut blocked = BTreeSet::new();
        let present: BTreeSet<_> = endpoints.iter().map(|e| e.instance_id.clone()).collect();
        self.missing_since
            .retain(|instance, _| !present.contains(instance));
        for entry in state.battles {
            if entry.status != 0 {
                return Err(Failure::UNAVAILABLE);
            }
            let battle = entry.battle.ok_or(Failure::UNAVAILABLE)?;
            if !entry.has_assignment {
                pending.push(battle.guild_battle_id);
                continue;
            }
            if let Some(endpoint) = endpoints
                .iter()
                .find(|e| e.instance_id == entry.game_server_instance_id)
            {
                if !endpoint.ready || self.preload(endpoint, vec![battle]).await.is_err() {
                    blocked.insert(endpoint.instance_id.clone());
                }
            } else {
                let since = self
                    .missing_since
                    .entry(entry.game_server_instance_id.clone())
                    .or_insert_with(Instant::now);
                if since.elapsed() < self.missing_grace {
                    continue;
                }
                let response: ReleaseScheduledGuildBattleAssignmentsResponse = self
                    .private(
                        "ReleaseScheduledGuildBattleAssignments",
                        ReleaseScheduledGuildBattleAssignmentsRequest {
                            game_server_instance_id: entry.game_server_instance_id,
                            guild_battle_id: vec![battle.guild_battle_id],
                        },
                    )
                    .await?;
                pending.extend(response.released_guild_battle_id);
            }
        }
        Ok(self
            .assign_pending(pending, endpoints, &blocked, now)
            .await?
            .unassigned)
    }
}
