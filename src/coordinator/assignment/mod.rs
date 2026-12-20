mod capacity;
mod reconcile;
mod retry;
use super::{Coordinator, Endpoint};
use crate::{
    protocol::game::privateapi::*,
    rpc::{self, Failure},
};
use capacity::compare;
use std::collections::BTreeSet;
#[derive(Default)]
struct AssignmentOutcome {
    assigned: Vec<u64>,
    unassigned: Vec<u64>,
}

impl Coordinator {
    async fn preload(
        &self,
        endpoint: &Endpoint,
        battles: Vec<ScheduledGuildBattle>,
    ) -> Result<(), Failure> {
        let expected: BTreeSet<_> = battles.iter().map(|b| b.guild_battle_id).collect();
        let response: StartGuildBattlePreloadResponse = rpc::call(
            &self.client,
            &endpoint.url,
            "/v1/control/StartGuildBattlePreload",
            StartGuildBattlePreloadRequest { battles },
            None,
            None,
        )
        .await?;
        let accepted: BTreeSet<_> = response.accepted_guild_battle_id.into_iter().collect();
        if accepted != expected {
            return Err(Failure::UNAVAILABLE);
        }
        Ok(())
    }
    async fn assign_pending(
        &mut self,
        pending: Vec<u64>,
        endpoints: &[Endpoint],
        blocked: &BTreeSet<String>,
        now: u64,
    ) -> Result<AssignmentOutcome, Failure> {
        if pending.is_empty() {
            return Ok(AssignmentOutcome::default());
        }
        let mut candidates = self.capacities(endpoints, blocked).await;
        let mut outcome = AssignmentOutcome::default();
        // Preserve the DB's StartAt/ID order. Never resend a previously observed capacity after a failed preload.
        for id in pending {
            candidates.sort_by(compare);
            let Some(candidate) = candidates.first() else {
                outcome.unassigned.push(id);
                continue;
            };
            let response: AssignScheduledGuildBattlesResponse = self
                .private(
                    "AssignScheduledGuildBattles",
                    AssignScheduledGuildBattlesRequest {
                        game_server_instance_id: candidate.endpoint.instance_id.clone(),
                        guild_battle_id: vec![id],
                    },
                )
                .await?;
            if response.battles.is_empty() {
                continue;
            }
            if response.battles.len() != 1 || response.battles[0].guild_battle_id != id {
                return Err(Failure::UNAVAILABLE);
            }
            outcome.assigned.push(id);
            self.last_assigned
                .insert(candidate.endpoint.instance_id.clone(), now);
            // Refresh only acknowledged owners. A failed preload excludes this endpoint for the round.
            let candidate = candidates.remove(0);
            if self
                .preload(&candidate.endpoint, response.battles)
                .await
                .is_ok()
            {
                candidates.extend(
                    self.capacities(std::slice::from_ref(&candidate.endpoint), &BTreeSet::new())
                        .await,
                );
            }
        }
        Ok(outcome)
    }
}
