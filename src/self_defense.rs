//! Non-lethal self-defense tracker, provocation detector, witness counter, and cop-vs-NPC arrest logic.

use std::collections::HashMap;

use pengvin_mod::{Host, LogLevel};

use crate::game::{self, Guid, PoolPed, REL_GROUP_COP, REL_GROUP_LAW, WEAPON_UNARMED};
use crate::hooks::{self, HookSnapshot};

/// Known GTA VI / RAGE9 head & neck bone identifiers (both lowercase `joaat32` hashes and
/// legacy RAGE bone tags) so headshots always invalidate non-lethal self-defense.
pub const HEAD_OR_NECK_BONES: &[u32] = &[
    // joaat32("skel_head")
    0x34C5_3E77,
    // joaat32("skel_neck0"), ("skel_neck1"), ("skel_neck2")
    0x216B_0232,
    0x5F05_7D66,
    0x4F97_DE8B,
    // joaat32("skel_neck_1"), ("skel_neck_2")
    0x912C_4DB2,
    0x9ABA_60CE,
    // joaat32("head"), ("neck"), ("fb_brow_centre_000")
    0x8453_3F51,
    0x3B67_65C5,
    0x4335_6968,
    // Classic RAGE bone tags (SKEL_Head = 31086, SKEL_Neck_1 = 39317, IK_Head = 12844)
    0x796E,
    0x9995,
    0x322C,
];

/// Returns true if `bone_hash` corresponds to a head or neck bone.
#[inline]
pub fn is_head_or_neck_bone(bone_hash: u32) -> bool {
    HEAD_OR_NECK_BONES.contains(&bone_hash)
}

/// How long (ms) an unprovoked aggressor remains tracked after they stop actively attacking.
const AGGRESSOR_MEMORY_MS: u64 = 45_000;
/// Grace period (ms) after an aggressor first becomes incapacitated during which the
/// incapacitating hit itself is still excused, before further hits count as executing a downed ped.
const INCAP_GRACE_MS: u64 = 1_200;
/// How long (ms) an incidental weapon-discharge crime is excused after an armed aggressor was active.
const ARMED_DEFENSE_WINDOW_MS: u64 = 3_000;
/// How long (ms) a provocation record is kept per NPC entity handle.
const PROVOCATION_MEMORY_MS: u64 = 120_000;
/// Minimum interval (ms) before re-issuing `TASK_ARREST_PED` for the same hostile NPC.
const ARREST_REISSUE_COOLDOWN_MS: u64 = 6_000;
/// If the player fires a weapon with zero active unprovoked aggressors, NPCs reacting within
/// this window are treated as defending themselves against the player (player is the aggressor).
const PLAYER_RAMPAGE_WINDOW_MS: u64 = 4_000;

#[derive(Clone, Copy, Debug)]
struct ProvokedEntry {
    last_seen_ms: u64,
}

#[derive(Clone, Copy, Debug)]
struct AggressorEntry {
    guid: Guid,
    ptr: usize,
    armed: bool,
    last_hostile_ms: u64,
    first_incapacitated_ms: Option<u64>,
    lethal_breach: bool,
    breach_reported: bool,
    last_logged_bone: u32,
}

#[derive(Clone, Copy, Debug)]
struct ArrestOrder {
    cop_guid: Guid,
    last_issued_ms: u64,
    law_comp_ready: bool,
}

/// Summary of the world around the player produced in one ped-pool pass.
#[derive(Clone, Copy, Debug)]
pub struct WorldScanStats {
    pub closest_cop_dist_m: f32,
    pub nearby_cops_90m: u32,
    pub nearby_witnesses_quiet: u32,
    pub nearby_witnesses_loud: u32,
    pub ambient_peds_120m: u32,
    pub nearby_hostile_armed: u32,
    pub active_aggressors: u32,
    pub active_arrests: u32,
    pub player_shooting: bool,
    pub player_holding_firearm: bool,
    pub weapon_silenced: bool,
    pub player_loud_shooting: bool,
    pub player_jacking: bool,
    pub game_witnesses_active: bool,
    pub law_aware_of_player: bool,
}

impl Default for WorldScanStats {
    fn default() -> Self {
        Self {
            closest_cop_dist_m: f32::INFINITY,
            nearby_cops_90m: 0,
            nearby_witnesses_quiet: 0,
            nearby_witnesses_loud: 0,
            ambient_peds_120m: 0,
            nearby_hostile_armed: 0,
            active_aggressors: 0,
            active_arrests: 0,
            player_shooting: false,
            player_holding_firearm: false,
            weapon_silenced: false,
            player_loud_shooting: false,
            player_jacking: false,
            game_witnesses_active: false,
            law_aware_of_player: false,
        }
    }
}

/// Live configuration parameters consumed by `SelfDefenseTracker`.
#[derive(Clone, Copy, Debug)]
pub struct SelfDefenseConfig {
    pub self_defense_enabled: bool,
    pub cops_arrest_npcs: bool,
    pub cop_react_radius_m: f32,
    pub witness_radius_quiet_m: f32,
    pub witness_radius_loud_m: f32,
    pub debug_logging: bool,
}

/// High-level events raised on tick for HUD feedback or wanted-level enforcement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelfDefenseEvent {
    None,
    /// Player used lethal force (kill, headshot, or executing an incapacitated ped) against a
    /// tracked civilian aggressor. `excused_by_us` is true only if our `ReportCrime` detour
    /// actually suppressed a crime against that exact victim within the last few seconds.
    LethalBreach {
        stars: i32,
        reason: &'static str,
        excused_by_us: bool,
    },
    /// A patrol officer was dispatched to arrest a hostile NPC.
    CopArrestingNpc,
}

/// Returns true if a non-law NPC belongs to a hostile gang / enemy faction that should NEVER be
/// counted as a 911-calling civilian witness (`!affects_wanted` OR `Hate (5)` OR `Dislike (4)`).
#[inline]
pub fn is_hostile_faction_witness_excluded(affects_wanted: bool, rel_to_player: u32) -> bool {
    !affects_wanted || rel_to_player == 5 || rel_to_player == 4
}

/// Returns true if a non-law NPC is an enemy-faction combatant (`!affects_wanted` OR `Hate (5)`)
/// who should be excluded from civilian non-lethal self-defense aggressor tracking (so stealth-
/// killing gang hideout guards never triggers `LethalBreach`).
#[inline]
pub fn is_enemy_faction_combatant(affects_wanted: bool, rel_to_player: u32) -> bool {
    !affects_wanted || rel_to_player == 5
}

/// Tracks provocation, unprovoked aggressors, non-lethal compliance, and cop arrests.
#[derive(Default)]
pub struct SelfDefenseTracker {
    provoked: HashMap<u32, ProvokedEntry>,
    aggressors: HashMap<u32, AggressorEntry>,
    arrests: HashMap<u32, ArrestOrder>,
    last_unprovoked_player_shot_ms: u64,
    last_lethal_breach_ms: u64,
    last_armed_aggressor_ms: u64,
    /// Cached `ped_handle` of local player discovered from pool.
    player_ped_handle: u32,
    player_entity_handle: u32,
}

impl SelfDefenseTracker {
    pub fn new() -> Self {
        Self {
            player_ped_handle: game::INVALID_POOL_HANDLE,
            player_entity_handle: game::INVALID_POOL_HANDLE,
            ..Self::default()
        }
    }

    pub fn reset(&mut self) {
        self.provoked.clear();
        self.aggressors.clear();
        self.arrests.clear();
        self.last_unprovoked_player_shot_ms = 0;
        self.last_lethal_breach_ms = 0;
        self.last_armed_aggressor_ms = 0;
    }

    pub fn player_ped_handle(&self) -> u32 {
        self.player_ped_handle
    }

    pub fn player_entity_handle(&self) -> u32 {
        self.player_entity_handle
    }

    /// Runs one script-thread scan of the ped pool, updates provocation & aggressor state,
    /// tasks nearby cops to arrest hostile NPCs, and builds the atomic `HookSnapshot`.
    pub fn update(
        &mut self,
        host: &Host,
        player: Guid,
        player_pos: [f32; 3],
        player_wanted_stars: i32,
        dispatch_holding: bool,
        now_ms: u64,
        cfg: &SelfDefenseConfig,
    ) -> (WorldScanStats, HookSnapshot, SelfDefenseEvent) {
        let player_shooting = game::is_ped_shooting(host, player);
        let weapon_silenced = game::is_ped_current_weapon_silenced(host, player);
        let player_holding_firearm = game::is_ped_armed(host, player, 4);
        let mut stats = WorldScanStats {
            player_shooting,
            player_holding_firearm,
            weapon_silenced,
            player_loud_shooting: player_shooting && !weapon_silenced,
            player_jacking: game::is_ped_jacking(host, player),
            game_witnesses_active: game::are_witnesses_active(host, player),
            law_aware_of_player: game::are_any_law_peds_aware_of_ped(host, player),
            ..WorldScanStats::default()
        };
        let mut event = SelfDefenseEvent::None;

        // 1. Resolve local player's pool handles directly from memory (zero `S_ENTITY_TO_GUID`),
        //    and enumerate live nearby peds safely via `PED::GET_PED_NEARBY_PEDS`.
        let mut player_ptr = 0usize;
        if let Some((ptr, ph, eh)) = game::local_player_pool_info(host) {
            player_ptr = ptr;
            self.player_ped_handle = ph;
            self.player_entity_handle = eh;
        }
        let peds = game::scan_nearby_peds(host, player, 128);

        // Build quick guid -> PoolPed and entity_handle -> PoolPed lookups.
        let mut by_guid: HashMap<Guid, PoolPed> = HashMap::with_capacity(peds.len());
        let mut live_ent_handles: HashMap<u32, PoolPed> = HashMap::with_capacity(peds.len());
        for p in &peds {
            by_guid.insert(p.guid, *p);
            live_ent_handles.insert(p.entity_handle, *p);
        }

        // 2. Detect direct player provocation FIRST (aiming at NPC, jacking NPC's car, shooting unprovoked).
        let has_live_aggressor = self
            .aggressors
            .values()
            .any(|a| !a.lethal_breach && now_ms.saturating_sub(a.last_hostile_ms) <= 10_000);

        if stats.player_shooting && !has_live_aggressor {
            self.last_unprovoked_player_shot_ms = now_ms;
        }

        // Aiming at a non-aggressor NPC immediately makes the player the aggressor.
        if game::is_player_free_aiming(host) {
            if let Some(aimed_guid) = game::get_entity_player_is_free_aiming_at(host) {
                if let Some(ped) = by_guid.get(&aimed_guid) {
                    if ped.guid != player && !self.aggressors.contains_key(&ped.entity_handle) {
                        self.mark_provoked(ped.entity_handle, now_ms, cfg.debug_logging, host, "player aimed at NPC");
                    }
                }
            }
        }

        // Swinging first in melee combat against a non-aggressor immediately marks player as aggressor.
        if player_ptr != 0
            && game::ped_has_intelligence(host, player_ptr)
            && game::is_ped_in_melee_combat(host, player)
        {
            if let Some(melee_guid) = game::get_melee_target_for_ped(host, player) {
                if let Some(ped) = by_guid.get(&melee_guid) {
                    if ped.guid != player && !self.aggressors.contains_key(&ped.entity_handle) {
                        self.mark_provoked(
                            ped.entity_handle,
                            now_ms,
                            cfg.debug_logging,
                            host,
                            "player initiated melee",
                        );
                    }
                }
            }
        }

        // Trying to jack an NPC's car immediately makes the player the aggressor.
        if stats.player_jacking {
            if let Some(jack_guid) = game::get_jack_target(host, player) {
                if let Some(ped) = by_guid.get(&jack_guid) {
                    if ped.guid != player {
                        self.aggressors.remove(&ped.entity_handle);
                        self.mark_provoked(ped.entity_handle, now_ms, cfg.debug_logging, host, "player jacked NPC");
                    }
                }
            }
        }

        // Check who last damaged the player!
        let last_player_damager = game::get_last_entity_to_damage_entity(host, player);

        // 3. Classify nearby peds in one pass: cops, witnesses, aggressors, street shooters.
        struct CopCandidate {
            ped: PoolPed,
            pos: [f32; 3],
            busy: bool,
        }
        let mut free_cops: Vec<CopCandidate> = Vec::new();
        let mut arrest_targets: Vec<(PoolPed, [f32; 3])> = Vec::new();
        let mut quiet_witness_handles: Vec<u32> = Vec::new();
        let mut loud_witness_handles: Vec<u32> = Vec::new();
        let mut hostile_faction_handles: Vec<u32> = Vec::new();
        let mut los_checks: u32 = 0;

        for p in &peds {
            if p.guid == player || game::is_ped_a_player(host, p.guid) {
                continue;
            }
            let Some(pos) = game::entity_coords(host, p.guid) else {
                continue;
            };
            let dist = game::dist3(player_pos, pos);
            if dist > 140.0 {
                continue;
            }

            let dead = game::is_entity_dead(host, p.guid)
                || game::is_ped_dead_fast_lockfree(host, p.ptr)
                || game::entity_health(host, p.guid) <= 0;
            let incap = !dead && game::is_ped_incapacitated(host, p.guid);

            if dist <= 120.0 && !dead {
                stats.ambient_peds_120m += 1;
            }

            let is_law = is_cop_ped(host, p);

            if is_law {
                if !dead && !incap {
                    if dist < stats.closest_cop_dist_m {
                        stats.closest_cop_dist_m = dist;
                    }
                    if dist <= 90.0 {
                        stats.nearby_cops_90m += 1;
                    }
                    if cfg.cops_arrest_npcs && dist <= cfg.cop_react_radius_m + 30.0 {
                        let busy = game::is_ped_arresting_any_ped(host, p.guid);
                        free_cops.push(CopCandidate {
                            ped: *p,
                            pos,
                            busy,
                        });
                    }
                }
                continue;
            }

            // Classify relationship group so hostile gang hideouts / enemy factions aren't treated
            // as 911-calling civilian witnesses or civilian self-defense targets!
            let rel_group = game::ped_relationship_group_hash(host, p.guid);
            let affects_wanted = game::is_relationship_group_affecting_wanted_level(host, rel_group);
            let rel_to_player = game::relationship_between_peds(host, p.guid, player);
            let is_hostile_faction = is_hostile_faction_witness_excluded(affects_wanted, rel_to_player);
            let is_enemy_combatant = is_enemy_faction_combatant(affects_wanted, rel_to_player);
            if is_hostile_faction {
                hostile_faction_handles.push(p.entity_handle);
            }

            // Non-law NPC: check if player damaged them first (before they were ever an aggressor).
            let damaged_by_player = game::has_entity_been_damaged_by_entity(host, p.guid, player);
            if damaged_by_player && !is_enemy_combatant && !self.aggressors.contains_key(&p.entity_handle) {
                self.mark_provoked(
                    p.entity_handle,
                    now_ms,
                    cfg.debug_logging,
                    host,
                    "player damaged NPC first",
                );
            }

            // Check if this NPC is hostile toward the player (or shooting on the street).
            let shooting = !dead && !incap && game::is_ped_shooting(host, p.guid);
            let armed_firearm = !dead && game::is_ped_armed(host, p.guid, 4);
            let armed_any = !dead
                && (armed_firearm
                    || game::is_ped_armed(host, p.guid, 7)
                    || game::selected_ped_weapon(host, p.guid) != WEAPON_UNARMED);

            let in_combat_with_player =
                !dead && !incap && game::is_ped_in_combat(host, p.guid, player);
            let has_intel = !dead && !incap && game::ped_has_intelligence(host, p.ptr);
            let melee_targeting_player = has_intel
                && game::is_ped_in_melee_combat(host, p.guid)
                && game::get_melee_target_for_ped(host, p.guid) == Some(player);
            let ranged_targeting_player = has_intel
                && (armed_any || shooting || in_combat_with_player)
                && game::get_current_target_for_ped(host, p.guid) == Some(player);

            let targeting_player = !dead
                && !incap
                && (in_combat_with_player
                    || melee_targeting_player
                    || ranged_targeting_player
                    || last_player_damager == Some(p.guid)
                    || game::has_entity_been_damaged_by_entity(host, player, p.guid));

            if armed_firearm && (targeting_player || shooting) && dist <= 75.0 {
                stats.nearby_hostile_armed += 1;
            }

            let is_provoked = self.provoked.contains_key(&p.entity_handle);
            let player_recently_ramped = self.last_unprovoked_player_shot_ms > 0
                && now_ms.saturating_sub(self.last_unprovoked_player_shot_ms) <= PLAYER_RAMPAGE_WINDOW_MS;

            // Register or refresh unprovoked civilian aggressor (skip enemy gang-hideout factions).
            if targeting_player
                && !is_enemy_combatant
                && !is_provoked
                && !player_recently_ramped
                && dist <= 80.0
            {
                let entry = self
                    .aggressors
                    .entry(p.entity_handle)
                    .or_insert_with(|| {
                        if cfg.debug_logging {
                            host.log(
                                LogLevel::Info,
                                &format!(
                                    "aggressor tracked: ent={:#010x} armed={} dist={:.1}m",
                                    p.entity_handle, armed_any, dist
                                ),
                            );
                        }
                        AggressorEntry {
                            guid: p.guid,
                            ptr: p.ptr,
                            armed: armed_any,
                            last_hostile_ms: now_ms,
                            first_incapacitated_ms: None,
                            lethal_breach: false,
                            breach_reported: false,
                            last_logged_bone: 0,
                        }
                    });
                entry.guid = p.guid;
                entry.ptr = p.ptr;
                entry.armed |= armed_any;
                entry.last_hostile_ms = now_ms;
                if entry.armed {
                    self.last_armed_aggressor_ms = now_ms;
                }
            }

            // Audit tracked aggressors for strict non-lethal compliance!
            if cfg.self_defense_enabled {
                if let Some(entry) = self.aggressors.get_mut(&p.entity_handle) {
                    let just_incapacitated = incap && entry.first_incapacitated_ms.is_none();
                    if just_incapacitated {
                        entry.first_incapacitated_ms = Some(now_ms);
                        if cfg.debug_logging {
                            host.log(
                                LogLevel::Info,
                                &format!("aggressor {:#010x} incapacitated (non-lethal)", p.entity_handle),
                            );
                        }
                    }

                    if damaged_by_player {
                        let bone = game::get_ped_last_damage_bone(host, p.guid).unwrap_or(0);
                        if cfg.debug_logging && bone != 0 && bone != entry.last_logged_bone {
                            entry.last_logged_bone = bone;
                            host.log(
                                LogLevel::Info,
                                &format!(
                                    "player damaged aggressor {:#010x}: bone={:#010x} head={} dead={} incap={}",
                                    p.entity_handle,
                                    bone,
                                    is_head_or_neck_bone(bone),
                                    dead,
                                    incap,
                                ),
                            );
                        }

                        let hit_head = bone != 0 && is_head_or_neck_bone(bone);
                        let executed_downed = !just_incapacitated
                            && entry
                                .first_incapacitated_ms
                                .is_some_and(|t| now_ms.saturating_sub(t) > INCAP_GRACE_MS);

                        if dead || hit_head || executed_downed {
                            entry.lethal_breach = true;
                            self.last_lethal_breach_ms = now_ms;
                            if !entry.breach_reported {
                                entry.breach_reported = true;
                                let (stars, reason) = if hit_head {
                                    (2, "Headshot — lethal force")
                                } else if dead {
                                    (2, "Fatal force — self-defense void")
                                } else {
                                    (1, "Attacked incapacitated NPC")
                                };
                                let excused_by_us =
                                    hooks::was_victim_recently_excused(p.entity_handle, now_ms, 2_500);
                                if cfg.debug_logging {
                                    host.log(
                                        LogLevel::Info,
                                        &format!(
                                            "LETHAL BREACH on aggressor {:#010x}: {reason} (bone={:#010x}, excused_by_us={excused_by_us}, gang={is_hostile_faction})",
                                            p.entity_handle, bone
                                        ),
                                    );
                                }
                                if excused_by_us || !is_hostile_faction {
                                    event = SelfDefenseEvent::LethalBreach {
                                        stars,
                                        reason,
                                        excused_by_us,
                                    };
                                }
                            }
                            game::clear_entity_last_damage_entity(host, p.guid);
                        } else if incap {
                            // Clear stale damage flag on the clean non-lethal incapacitating hit so
                            // `executed_downed` only triggers if the player hits them *again* later.
                            game::clear_entity_last_damage_entity(host, p.guid);
                        }
                    } else if just_incapacitated {
                        game::clear_entity_last_damage_entity(host, p.guid);
                    }
                }
            }

            // Collect arrest candidates for nearby patrol cops:
            // - Unprovoked aggressors attacking/aiming at player, OR
            // - Any non-law NPC actively discharging a firearm on the street!
            if cfg.cops_arrest_npcs && !dead && !incap && !game::is_ped_cuffed(host, p.guid) {
                let is_active_unprovoked = self
                    .aggressors
                    .get(&p.entity_handle)
                    .is_some_and(|a| now_ms.saturating_sub(a.last_hostile_ms) <= 8_000);
                if (is_active_unprovoked && (armed_any || targeting_player)) || shooting {
                    arrest_targets.push((*p, pos));
                }
            }

            // Count conscious civilian witnesses (exclude dead, incapacitated, active aggressors,
            // and hostile gang/enemy factions who wouldn't call 911!).
            if !dead
                && !incap
                && !is_hostile_faction
                && !self.aggressors.contains_key(&p.entity_handle)
            {
                if dist <= cfg.witness_radius_loud_m {
                    stats.nearby_witnesses_loud += 1;
                    loud_witness_handles.push(p.entity_handle);
                }
                if dist <= cfg.witness_radius_quiet_m {
                    // Quiet / suppressed actions require line-of-sight beyond close earshot (12 m)
                    // so civilians outside walled gang hideouts don't see through brick walls!
                    let can_observe_quiet = if dist <= 12.0 {
                        true
                    } else if los_checks < 32 {
                        los_checks += 1;
                        game::has_entity_clear_los_to_entity(host, p.guid, player)
                    } else {
                        true
                    };
                    if can_observe_quiet {
                        stats.nearby_witnesses_quiet += 1;
                        quiet_witness_handles.push(p.entity_handle);
                    }
                }
            }
        }

        // 4. Task nearby patrol cops to arrest hostile NPCs!
        if cfg.cops_arrest_npcs && !arrest_targets.is_empty() && !free_cops.is_empty() {
            for (suspect, spos) in &arrest_targets {
                let needs_issue = self
                    .arrests
                    .get(&suspect.entity_handle)
                    .map_or(true, |ord| {
                        now_ms.saturating_sub(ord.last_issued_ms) >= ARREST_REISSUE_COOLDOWN_MS
                            && !game::is_ped_arresting_any_ped(host, ord.cop_guid)
                    });
                if !needs_issue {
                    continue;
                }

                // Pick closest non-busy officer within `cop_react_radius_m` of the suspect.
                let mut best_idx: Option<usize> = None;
                let mut best_dist = cfg.cop_react_radius_m;
                for (i, cop) in free_cops.iter().enumerate() {
                    if cop.busy {
                        continue;
                    }
                    let d = game::dist3(cop.pos, *spos);
                    if d <= best_dist {
                        best_dist = d;
                        best_idx = Some(i);
                    }
                }

                if let Some(idx) = best_idx {
                    let cop = &mut free_cops[idx];
                    let already_attached = self
                        .arrests
                        .get(&suspect.entity_handle)
                        .is_some_and(|o| o.law_comp_ready);
                    let law_ready = already_attached
                        || game::ensure_ped_has_law_component(host, suspect.ptr);
                    if law_ready {
                        game::set_can_law_arrest_ped(host, suspect.guid, true);
                        game::task_arrest_ped(host, cop.ped.guid, suspect.guid);
                        cop.busy = true;
                        self.arrests.insert(
                            suspect.entity_handle,
                            ArrestOrder {
                                cop_guid: cop.ped.guid,
                                last_issued_ms: now_ms,
                                law_comp_ready: true,
                            },
                        );
                        if matches!(event, SelfDefenseEvent::None) {
                            event = SelfDefenseEvent::CopArrestingNpc;
                        }
                        if cfg.debug_logging {
                            host.log(
                                LogLevel::Info,
                                &format!(
                                    "cop {:#010x} tasked to arrest hostile NPC {:#010x} (dist={:.1}m)",
                                    cop.ped.entity_handle, suspect.entity_handle, best_dist
                                ),
                            );
                        }
                    }
                }
            }
        }

        // 5. Prune stale/despawned entries.
        self.provoked.retain(|h, e| {
            live_ent_handles.contains_key(h)
                && now_ms.saturating_sub(e.last_seen_ms) <= PROVOCATION_MEMORY_MS
        });
        for (h, e) in &mut self.provoked {
            if live_ent_handles.contains_key(h) {
                e.last_seen_ms = now_ms;
            }
        }
        self.aggressors.retain(|h, e| {
            live_ent_handles.contains_key(h)
                && now_ms.saturating_sub(e.last_hostile_ms) <= AGGRESSOR_MEMORY_MS
        });
        self.arrests.retain(|h, ord| {
            live_ent_handles.contains_key(h) && now_ms.saturating_sub(ord.last_issued_ms) <= 30_000
        });

        // 6. Build the fast lock-free-readable snapshot for `detour_report_crime`.
        let mut excusable_aggressors = Vec::new();
        let mut active_armed_aggressor = false;
        if cfg.self_defense_enabled {
            for (&ent_h, a) in &self.aggressors {
                if a.lethal_breach {
                    continue;
                }
                let executed_window_passed = a
                    .first_incapacitated_ms
                    .is_some_and(|t| now_ms.saturating_sub(t) > INCAP_GRACE_MS);
                if !executed_window_passed {
                    excusable_aggressors.push(ent_h);
                    if a.armed && now_ms.saturating_sub(a.last_hostile_ms) <= ARMED_DEFENSE_WINDOW_MS
                    {
                        active_armed_aggressor = true;
                    }
                }
            }
        }

        // Suppress victimless weapon discharge only if armed aggressor is active AND no recent lethal breach.
        let recent_lethal = self.last_lethal_breach_ms > 0
            && now_ms.saturating_sub(self.last_lethal_breach_ms) <= 6_000;
        let active_armed_self_defense = !recent_lethal
            && (active_armed_aggressor
                || (self.last_armed_aggressor_ms > 0
                    && now_ms.saturating_sub(self.last_armed_aggressor_ms) <= ARMED_DEFENSE_WINDOW_MS
                    && !excusable_aggressors.is_empty()));

        stats.active_aggressors = excusable_aggressors.len() as u32;
        stats.active_arrests = self.arrests.len() as u32;

        let snapshot = HookSnapshot {
            excusable_aggressors,
            active_armed_self_defense,
            quiet_witness_handles,
            loud_witness_handles,
            hostile_faction_handles,
            weapon_silenced,
            player_holding_firearm,
            nearby_cops_90m: stats.nearby_cops_90m,
            game_witnesses_active: stats.game_witnesses_active,
            law_aware_of_player: stats.law_aware_of_player,
            player_currently_clean: player_wanted_stars == 0 && !dispatch_holding,
            now_ms,
        };

        (stats, snapshot, event)
    }

    fn mark_provoked(
        &mut self,
        ent_h: u32,
        now_ms: u64,
        debug: bool,
        host: &Host,
        reason: &str,
    ) {
        let inserted = !self.provoked.contains_key(&ent_h);
        self.provoked
            .insert(ent_h, ProvokedEntry { last_seen_ms: now_ms });
        if inserted && debug {
            host.log(
                LogLevel::Info,
                &format!("NPC {ent_h:#010x} marked player-provoked ({reason})"),
            );
        }
    }
}

/// Checks if a nearby ped is law enforcement via `PED::_IS_PED_A_COP` or the `LAW` / `COP`
/// relationship groups.
fn is_cop_ped(host: &Host, ped: &PoolPed) -> bool {
    if game::is_ped_a_cop(host, ped.guid) {
        return true;
    }
    let rel = game::ped_relationship_group_hash(host, ped.guid);
    rel == REL_GROUP_LAW || rel == REL_GROUP_COP
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn head_and_neck_bones_are_detected() {
        assert!(is_head_or_neck_bone(0x34C5_3E77)); // skel_head
        assert!(is_head_or_neck_bone(0x912C_4DB2)); // skel_neck_1
        assert!(is_head_or_neck_bone(0x796E));      // legacy SKEL_Head
        // Knees / calves / thighs / pelvis must NOT be treated as headshots!
        assert!(!is_head_or_neck_bone(0xAF6F_89C0)); // skel_l_calf
        assert!(!is_head_or_neck_bone(0xD1BD_2D01)); // skel_r_calf
        assert!(!is_head_or_neck_bone(0x3314_F242)); // skel_l_thigh
        assert!(!is_head_or_neck_bone(0x8133_DE19)); // skel_pelvis
    }

    #[test]
    fn hostile_gang_factions_are_excluded_from_witnesses_and_civilian_tracking() {
        // Gang hideout group with affects_wanted = false -> excluded from both witnesses & civilian tracking
        assert!(is_hostile_faction_witness_excluded(false, 3));
        assert!(is_enemy_faction_combatant(false, 3));

        // Hate (5) faction -> excluded from both
        assert!(is_hostile_faction_witness_excluded(true, 5));
        assert!(is_enemy_faction_combatant(true, 5));

        // Dislike (4) territorial gang -> never counts as a 911 witness, but non-lethal road-rage tracking still works
        assert!(is_hostile_faction_witness_excluded(true, 4));
        assert!(!is_enemy_faction_combatant(true, 4));

        // Ordinary civilians (Neutral = 3, affects_wanted = true) -> full witness + self-defense rules apply!
        assert!(!is_hostile_faction_witness_excluded(true, 3));
        assert!(!is_enemy_faction_combatant(true, 3));
    }
}
