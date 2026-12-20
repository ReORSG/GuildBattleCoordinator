use super::{BTreeSet, Coordinator, Endpoint, Failure};
use crate::protocol::game::privateapi::*;
impl Coordinator {
    pub async fn retry_unassigned(
        &mut self,
        ids: &BTreeSet<u64>,
        endpoints: &[Endpoint],
        now: u64,
    ) -> Result<RetryUnassignedGuildBattleAssignmentResponse, Failure> {
        let state: GetGuildBattleCoordinationStateResponse = self
            .private(
                "GetGuildBattleCoordinationState",
                GetGuildBattleCoordinationStateRequest {},
            )
            .await?;
        let pending = requested_pending(state, ids)?;
        let outcome = self
            .assign_pending(pending, endpoints, &BTreeSet::new(), now)
            .await?;
        Ok(RetryUnassignedGuildBattleAssignmentResponse {
            assigned_guild_battle_id: outcome.assigned,
            unassigned_guild_battle_id: outcome.unassigned,
        })
    }
}
fn requested_pending(
    state: GetGuildBattleCoordinationStateResponse,
    ids: &BTreeSet<u64>,
) -> Result<Vec<u64>, Failure> {
    let mut pending = Vec::new();
    for entry in state.battles {
        if entry.status != 0 || entry.has_assignment {
            continue;
        }
        let id = entry.battle.ok_or(Failure::UNAVAILABLE)?.guild_battle_id;
        if ids.contains(&id) {
            pending.push(id);
        }
    }
    Ok(pending)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_filters_by_requested_scheduled_unassigned_battles_in_database_order() {
        let make = |id, status, has_assignment| GuildBattleCoordinationState {
            battle: Some(ScheduledGuildBattle {
                guild_battle_id: id,
                guild_id: vec![1, 2],
            }),
            status,
            has_assignment,
            ..Default::default()
        };
        let state = GetGuildBattleCoordinationStateResponse {
            battles: vec![
                make(3, 0, false),
                make(5, 0, true),
                make(7, 1, false),
                make(1, 0, false),
                make(9, 0, false),
            ],
        };
        assert_eq!(
            requested_pending(state, &BTreeSet::from([1, 3, 5, 7])).unwrap(),
            [3, 1]
        );
    }
}
