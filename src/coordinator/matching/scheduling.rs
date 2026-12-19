use super::super::Coordinator;
use crate::{protocol::game::privateapi::*, rpc::Failure};

impl Coordinator {
    pub async fn match_slot(
        &self,
        target_date: u64,
        slot: i32,
        ymd: u64,
        now: u64,
    ) -> Result<(), Failure> {
        let initial: GetGuildsForBattleMatchingResponse = self
            .private(
                "GetGuildsForBattleMatching",
                GetGuildsForBattleMatchingRequest {
                    target_date,
                    start_time: Some(slot),
                },
            )
            .await?;
        let locked: std::collections::BTreeSet<_> =
            initial.candidates.iter().map(|c| c.guild_id).collect();
        if locked.len() != initial.candidates.len()
            || locked.contains(&0)
            || locked.contains(&u64::MAX)
        {
            return Err(Failure::UNAVAILABLE);
        }
        let _: SetGuildMembershipLockResponse = self
            .private(
                "SetGuildMembershipLock",
                SetGuildMembershipLockRequest {
                    guild_id: initial.candidates.into_iter().map(|c| c.guild_id).collect(),
                    locked: Some(true),
                },
            )
            .await?;
        let current: GetGuildsForBattleMatchingResponse = self
            .private(
                "GetGuildsForBattleMatching",
                GetGuildsForBattleMatchingRequest {
                    target_date,
                    start_time: Some(slot),
                },
            )
            .await?;
        let current_ids: std::collections::BTreeSet<_> =
            current.candidates.iter().map(|c| c.guild_id).collect();
        if current_ids != locked || current_ids.len() != current.candidates.len() {
            return Err(Failure::UNAVAILABLE);
        }
        let existing: GetScheduledGuildsResponse = self
            .private(
                "GetScheduledGuilds",
                GetScheduledGuildsRequest {
                    target_date,
                    start_time: Some(slot),
                },
            )
            .await?;
        if !existing.battles.is_empty() {
            return Ok(());
        }
        let mut excluded: Vec<_> = current
            .candidates
            .iter()
            .filter(|c| c.member_count == 0)
            .map(|c| c.guild_id)
            .collect();
        excluded.sort_unstable();
        let _: SaveGuildBattleExcludedGuildsResponse = self
            .private(
                "SaveGuildBattleExcludedGuilds",
                SaveGuildBattleExcludedGuildsRequest {
                    target_date,
                    start_time: Some(slot),
                    guild_id: excluded.clone(),
                },
            )
            .await?;
        let guilds: Vec<_> = current
            .candidates
            .into_iter()
            .filter(|c| c.member_count != 0)
            .map(|c| c.guild_id)
            .collect();
        if guilds.is_empty() {
            return self
                .finish_empty_slot(target_date, slot, now, excluded)
                .await;
        }
        let battles = crate::matching::pairs(guilds, ymd, slot, now)?;
        let _: SaveScheduledGuildBattlesResponse = self
            .private(
                "SaveScheduledGuildBattles",
                SaveScheduledGuildBattlesRequest {
                    target_date,
                    start_time: Some(slot),
                    battles,
                },
            )
            .await?;
        Ok(())
    }
    async fn finish_empty_slot(
        &self,
        target_date: u64,
        slot: i32,
        now: u64,
        excluded: Vec<u64>,
    ) -> Result<(), Failure> {
        let _: SetGuildMembershipLockResponse = self
            .private(
                "SetGuildMembershipLock",
                SetGuildMembershipLockRequest {
                    guild_id: excluded,
                    locked: Some(false),
                },
            )
            .await?;
        let _: SaveErrorLogResponse = self
            .private(
                "SaveErrorLog",
                SaveErrorLogRequest {
                    time: now,
                    guild_battle_id: 0,
                    error_log: format!(
                        "No populated guilds for matching; target_date={target_date}; slot={slot}"
                    ),
                },
            )
            .await?;
        let _: ClearGuildBattleExcludedGuildsResponse = self
            .private(
                "ClearGuildBattleExcludedGuilds",
                ClearGuildBattleExcludedGuildsRequest {
                    target_date,
                    start_time: Some(slot),
                },
            )
            .await?;
        Ok(())
    }
}
