//! Police response-time & wanted-hold state machine (`Armed -> Holding -> Open`).
//!
//! Combines per-crime-category base delays with Leonida location/rurality scaling,
//! automatic escalation tightening, game-time countdown (pauses with the game),
//! live nearby-officer break-hold, and zero-witness cleanup.

use pengvin_mod::{Host, LogLevel};

use crate::game::{self, Guid};
use crate::hooks::{
    self, ALLOWED_CRIME_SEQ, DISPATCH_GATE, DISPATCH_TRIGGERED_BY_HOOK, GATE_ARMED, GATE_HOLDING,
    GATE_OPEN,
};
use crate::locations::{self, AreaTier, RuralityProfile};
use crate::self_defense::WorldScanStats;

/// The 6 crime categories with independent base dispatch delays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrimeCategory {
    PettyCrime,
    CommonStore,
    JewelryPawn,
    GrandTheftAuto,
    GangSpot,
    HigherEndHeist,
}

impl CrimeCategory {
    pub const fn label(self) -> &'static str {
        match self {
            Self::PettyCrime => "Petty Crime",
            Self::CommonStore => "Store Robbery",
            Self::JewelryPawn => "Jewelry / Pawn",
            Self::GrandTheftAuto => "Grand Theft Auto",
            Self::GangSpot => "Gang Shootout",
            Self::HigherEndHeist => "Major Heist",
        }
    }
}

/// Built-in presets matching common playstyles.
pub const PRESET_NAMES: &[&str] = &["Realistic", "Slow", "Fast", "Instant", "Vanilla"];

/// Base delays (seconds) for the 6 categories (`0` = instant, negative = vanilla passthrough).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CategoryDelays {
    pub petty: i32,
    pub store: i32,
    pub jewelry: i32,
    pub gta: i32,
    pub gang: i32,
    pub heist: i32,
}

impl CategoryDelays {
    pub const fn for_preset(index: u32) -> Self {
        match index {
            // Realistic (default)
            0 => Self {
                petty: 60,
                store: 45,
                jewelry: 30,
                gta: 50,
                gang: 75,
                heist: 25,
            },
            // Slow (extra breathing room everywhere)
            1 => Self {
                petty: 120,
                store: 90,
                jewelry: 60,
                gta: 100,
                gang: 150,
                heist: 45,
            },
            // Fast (brisk urban pacing, still respects rurality)
            2 => Self {
                petty: 30,
                store: 25,
                jewelry: 15,
                gta: 25,
                gang: 40,
                heist: 15,
            },
            // Instant (0s hold everywhere)
            3 => Self {
                petty: 0,
                store: 0,
                jewelry: 0,
                gta: 0,
                gang: 0,
                heist: 0,
            },
            // Vanilla (passthrough — disables hold)
            _ => Self {
                petty: -1,
                store: -1,
                jewelry: -1,
                gta: -1,
                gang: -1,
                heist: -1,
            },
        }
    }

    pub const fn base_secs(self, cat: CrimeCategory) -> i32 {
        match cat {
            CrimeCategory::PettyCrime => self.petty,
            CrimeCategory::CommonStore => self.store,
            CrimeCategory::JewelryPawn => self.jewelry,
            CrimeCategory::GrandTheftAuto => self.gta,
            CrimeCategory::GangSpot => self.gang,
            CrimeCategory::HigherEndHeist => self.heist,
        }
    }
}

/// Live response-time configuration read from PengVIn settings.
#[derive(Clone, Copy, Debug)]
pub struct DispatchConfig {
    pub enabled: bool,
    pub require_witnesses: bool,
    pub crime_scene_dispatch: bool,
    pub rural_scaling: f32,
    pub break_hold_cop_dist_m: f32,
    pub delays: CategoryDelays,
    pub vanilla_passthrough: bool,
    pub debug_logging: bool,
}

/// High-level dispatch state mirrored to the HUD overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldPhase {
    Armed,
    Holding,
    Open,
}

/// Snapshot passed to the HUD renderer.
#[derive(Clone, Copy, Debug)]
pub struct DispatchHudState {
    pub phase: HoldPhase,
    pub category: CrimeCategory,
    pub remaining_secs: f32,
    pub total_secs: f32,
    pub held_stars: i32,
    pub area_tier: AreaTier,
    pub effective_multiplier: f32,
    pub precinct_dist_m: f32,
    pub witnesses_nearby: u32,
    pub closest_cop_dist_m: f32,
    pub dist_from_scene_m: Option<f32>,
    pub searching_scene: bool,
}

impl Default for DispatchHudState {
    fn default() -> Self {
        Self {
            phase: HoldPhase::Armed,
            category: CrimeCategory::PettyCrime,
            remaining_secs: 0.0,
            total_secs: 0.0,
            held_stars: 0,
            area_tier: AreaTier::Urban,
            effective_multiplier: 1.0,
            precinct_dist_m: 0.0,
            witnesses_nearby: 0,
            closest_cop_dist_m: f32::INFINITY,
            dist_from_scene_m: None,
            searching_scene: false,
        }
    }
}

/// Short post-release window that catches asynchronously created `CWantedIncident`s
/// (from `0x1DC & 4` deferred law ticks) and anchors them to `crime_pos` in Searching mode.
#[derive(Clone, Copy, Debug)]
struct SceneAnchor {
    pos: [f32; 3],
    started_wall_ms: u64,
    until_wall_ms: u64,
    anchored_ids: [i32; 3],
}

/// Minimum distance (m) the player must have fled from the crime scene before dispatch
/// switches from immediate active pursuit to unspotted crime-scene search mode.
const FLED_SCENE_MIN_DIST_M: f32 = 45.0;

/// Stateful controller managing the wanted-hold layer and game-time dispatch countdown.
pub struct DispatchController {
    phase: HoldPhase,
    category: CrimeCategory,
    remaining_secs: f32,
    total_secs: f32,
    held_stars: i32,
    last_game_timer_ms: u32,
    clean_since_game_ms: Option<u32>,
    last_allowed_crime_seq: u32,
    police_ignored_by_us: bool,
    last_rurality: RuralityProfile,
    last_rurality_probe_ms: u64,
    /// World coordinates of the most recent witnessed crime that triggered or updated this hold.
    crime_pos: Option<[f32; 3]>,
    /// Post-release crime-scene anchoring window for escaped players.
    pending_scene_anchor: Option<SceneAnchor>,
    /// True while police were dispatched to the old crime scene in Searching mode and haven't re-spotted us.
    searching_scene: bool,
    /// One-shot flag consumed by `lib.rs` to show a HUD banner when crime-scene search dispatch fires.
    scene_dispatch_banner_pending: bool,
}

impl DispatchController {
    pub fn new() -> Self {
        Self {
            phase: HoldPhase::Armed,
            category: CrimeCategory::PettyCrime,
            remaining_secs: 0.0,
            total_secs: 0.0,
            held_stars: 0,
            last_game_timer_ms: 0,
            clean_since_game_ms: None,
            last_allowed_crime_seq: 0,
            police_ignored_by_us: false,
            last_rurality: RuralityProfile {
                tier: AreaTier::Urban,
                nearest_precinct: "Vice City",
                precinct_dist_m: 0.0,
                road_dist_m: 0.0,
                ambient_peds_120m: 10,
                raw_multiplier: 1.0,
            },
            last_rurality_probe_ms: 0,
            crime_pos: None,
            pending_scene_anchor: None,
            searching_scene: false,
            scene_dispatch_banner_pending: false,
        }
    }

    pub fn is_holding(&self) -> bool {
        self.phase == HoldPhase::Holding
    }

    pub fn take_scene_dispatch_banner(&mut self) -> bool {
        std::mem::replace(&mut self.scene_dispatch_banner_pending, false)
    }

    /// Decides whether delayed dispatch should target the saved `crime_pos` in unspotted
    /// Searching mode instead of jumping straight into active pursuit at `player_pos`.
    pub fn should_dispatch_to_crime_scene(
        crime_scene_enabled: bool,
        reason: &str,
        law_aware_of_player: bool,
        closest_cop_dist_m: f32,
        player_pos: [f32; 3],
        crime_pos: Option<[f32; 3]>,
    ) -> bool {
        if !crime_scene_enabled || reason == "officer nearby" || reason == "shutdown" {
            return false;
        }
        if law_aware_of_player || closest_cop_dist_m <= 55.0 {
            return false;
        }
        crime_pos.is_some_and(|cp| game::dist3(player_pos, cp) >= FLED_SCENE_MIN_DIST_M)
    }

    /// Picks the best crime-scene position: uses `CCrime+0x140` captured by the hook if it's
    /// plausible (within 150 m of the player), otherwise falls back to `player_pos`.
    fn capture_crime_pos(player_pos: [f32; 3]) -> [f32; 3] {
        if let Some(hook_pos) = hooks::last_allowed_crime_pos() {
            if game::dist3(player_pos, hook_pos) <= 150.0 {
                return hook_pos;
            }
        }
        player_pos
    }

    /// Classifies the current incident into one of the 6 crime categories using live world context.
    pub fn classify_crime(
        wanted_stars: i32,
        inside_interior: bool,
        player_jacking: bool,
        nearby_hostile_armed: u32,
    ) -> CrimeCategory {
        if wanted_stars >= 4 {
            CrimeCategory::HigherEndHeist
        } else if inside_interior && wanted_stars >= 3 {
            CrimeCategory::JewelryPawn
        } else if inside_interior {
            CrimeCategory::CommonStore
        } else if player_jacking {
            CrimeCategory::GrandTheftAuto
        } else if nearby_hostile_armed >= 2 {
            CrimeCategory::GangSpot
        } else {
            CrimeCategory::PettyCrime
        }
    }

    /// Computes effective dispatch delay (seconds) for a category and rurality profile.
    pub fn compute_delay_secs(
        cat: CrimeCategory,
        rurality: &RuralityProfile,
        cfg: &DispatchConfig,
    ) -> Option<f32> {
        if !cfg.enabled || cfg.vanilla_passthrough {
            return None;
        }
        let base = cfg.delays.base_secs(cat);
        if base < 0 {
            return None; // Vanilla passthrough
        }
        if base == 0 {
            return Some(0.0); // Instant
        }
        Some(locations::apply_rural_scaling(
            base as f32,
            rurality,
            cfg.rural_scaling,
        ))
    }

    /// Steps the dispatch controller on the title's script thread (`tick`).
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        host: &Host,
        player: Guid,
        player_pos: [f32; 3],
        now_wall_ms: u64,
        stats: &WorldScanStats,
        cfg: &DispatchConfig,
    ) -> DispatchHudState {
        let game_ms = game::game_timer_ms(host);
        let dt_game_s = if self.last_game_timer_ms > 0 && game_ms >= self.last_game_timer_ms {
            let delta = game_ms - self.last_game_timer_ms;
            // Clamp to avoid huge jumps on save loads or teleports.
            (delta.min(1_000) as f32) / 1000.0
        } else {
            0.0
        };
        self.last_game_timer_ms = game_ms;

        // Refresh location / rurality profile every ~1.2 s (road-node + jurisdiction query).
        if self.last_rurality_probe_ms == 0
            || now_wall_ms.saturating_sub(self.last_rurality_probe_ms) >= 1_200
        {
            self.last_rurality_probe_ms = now_wall_ms;
            let road_dist = game::closest_road_distance(host, player_pos);
            let juris = game::jurisdiction_at_coords(host, player_pos);
            self.last_rurality = locations::evaluate_rurality(
                player_pos,
                road_dist,
                stats.ambient_peds_120m,
                juris,
            );
        }

        let live_stars = game::get_player_wanted_level(host, player);
        let player_dead = game::is_entity_dead(host, player) || game::entity_health(host, player) <= 0;
        let inside_interior = game::interior_from_entity(host, player) != 0;
        let hook_triggered = DISPATCH_TRIGGERED_BY_HOOK.swap(false, std::sync::atomic::Ordering::AcqRel);
        let allowed_seq = ALLOWED_CRIME_SEQ.load(std::sync::atomic::Ordering::Acquire);
        let new_crime_allowed = allowed_seq != self.last_allowed_crime_seq;
        self.last_allowed_crime_seq = allowed_seq;

        // Disabled or vanilla passthrough: release any active hold immediately and keep gate open.
        if !cfg.enabled || cfg.vanilla_passthrough {
            if self.phase == HoldPhase::Holding {
                self.release_hold(
                    host,
                    player,
                    player_pos,
                    now_wall_ms,
                    stats,
                    cfg,
                    "mod disabled/vanilla",
                );
            }
            self.phase = HoldPhase::Open;
            self.pending_scene_anchor = None;
            DISPATCH_GATE.store(GATE_OPEN, std::sync::atomic::Ordering::Release);
            return self.build_hud(player_pos, stats, cfg);
        }

        // Dying during a hold cleanly drops the hold without restoring stars on respawn!
        if player_dead {
            if self.phase == HoldPhase::Holding {
                self.drop_hold_on_death(host, player, cfg.debug_logging);
            }
            self.phase = HoldPhase::Armed;
            self.crime_pos = None;
            self.pending_scene_anchor = None;
            self.searching_scene = false;
            DISPATCH_GATE.store(GATE_ARMED, std::sync::atomic::Ordering::Release);
            return self.build_hud(player_pos, stats, cfg);
        }

        // Safety net for zero-witness crimes that bypassed `ReportCrime` (e.g. direct script wanted):
        // if the player wasn't wanted/holding yet, has 0 witnesses, 0 cops nearby, and no recent
        // electronic robbery alarm/CCTV trigger, absolve cleanly!
        let witnesses_now = if stats.player_loud_shooting {
            stats.nearby_witnesses_loud
        } else {
            stats.nearby_witnesses_quiet
        };
        let recent_alarm = hooks::had_recent_automated_alarm(now_wall_ms, 15_000);
        if cfg.require_witnesses
            && self.phase == HoldPhase::Armed
            && (live_stars > 0 || hook_triggered)
            && !recent_alarm
            && witnesses_now == 0
            && !stats.game_witnesses_active
            && !stats.law_aware_of_player
            && stats.nearby_cops_90m == 0
        {
            game::clear_player_wanted_level(host, player);
            game::absolve_ped_from_witnesses(host, player);
            DISPATCH_GATE.store(GATE_ARMED, std::sync::atomic::Ordering::Release);
            if cfg.debug_logging {
                host.log(
                    LogLevel::Info,
                    "no-witness safety net: cleared unwitnessed wanted level (0 witnesses, 0 cops)",
                );
            }
            return self.build_hud(player_pos, stats, cfg);
        }

        match self.phase {
            HoldPhase::Armed => {
                // Keep gate armed so synchronous `Incident_TriggerDispatch` transitions cleanly.
                let gate_now = DISPATCH_GATE.load(std::sync::atomic::Ordering::Acquire);
                if gate_now == GATE_OPEN {
                    DISPATCH_GATE.store(GATE_ARMED, std::sync::atomic::Ordering::Release);
                }

                // Trigger hold as soon as wanted stars rise OR the synchronous hook caught dispatch.
                if live_stars > 0 || hook_triggered || gate_now == GATE_HOLDING {
                    let stars = live_stars.max(1);
                    let cat = Self::classify_crime(
                        stars,
                        inside_interior,
                        stats.player_jacking,
                        stats.nearby_hostile_armed,
                    );

                    // Check "Break Hold If Cop Nearby" right away!
                    let cop_right_here = cfg.break_hold_cop_dist_m > 0.0
                        && stats.closest_cop_dist_m <= cfg.break_hold_cop_dist_m;

                    match Self::compute_delay_secs(cat, &self.last_rurality, cfg) {
                        Some(delay) if delay > 0.0 && !cop_right_here => {
                            let scene_pos = Self::capture_crime_pos(player_pos);
                            self.phase = HoldPhase::Holding;
                            self.category = cat;
                            self.total_secs = delay;
                            self.remaining_secs = delay;
                            self.held_stars = stars;
                            self.clean_since_game_ms = None;
                            self.crime_pos = Some(scene_pos);
                            self.pending_scene_anchor = None;
                            self.searching_scene = false;
                            DISPATCH_GATE.store(GATE_HOLDING, std::sync::atomic::Ordering::Release);

                            // Hold wanted level so existing street cops don't swarm before timer expires.
                            self.apply_wanted_hold(host, player);

                            if cfg.debug_logging {
                                host.log(
                                    LogLevel::Info,
                                    &format!(
                                        "HOLD started: {} ({}★) at ({:.0}, {:.0}, {:.0}), delay={:.1}s, area={} ({:.2}x, {:.0}m to {}, road={:.0}m, peds={})",
                                        cat.label(),
                                        stars,
                                        scene_pos[0],
                                        scene_pos[1],
                                        scene_pos[2],
                                        delay,
                                        self.last_rurality.tier.label(),
                                        self.effective_mult(cfg),
                                        self.last_rurality.precinct_dist_m,
                                        self.last_rurality.nearest_precinct,
                                        self.last_rurality.road_dist_m,
                                        self.last_rurality.ambient_peds_120m,
                                    ),
                                );
                            }
                        }
                        _ => {
                            // Instant (0s) or officer already on scene -> open dispatch immediately!
                            self.phase = HoldPhase::Open;
                            self.category = cat;
                            self.held_stars = stars;
                            self.remaining_secs = 0.0;
                            self.total_secs = 0.0;
                            self.crime_pos = Some(Self::capture_crime_pos(player_pos));
                            self.pending_scene_anchor = None;
                            self.searching_scene = false;
                            DISPATCH_GATE.store(GATE_OPEN, std::sync::atomic::Ordering::Release);
                            if hook_triggered || gate_now == GATE_HOLDING {
                                self.trigger_all_player_incidents(host, player);
                            }
                            if cfg.debug_logging {
                                host.log(
                                    LogLevel::Info,
                                    &format!(
                                        "INSTANT dispatch: {} (cop_nearby={})",
                                        cat.label(),
                                        cop_right_here
                                    ),
                                );
                            }
                        }
                    }
                }
            }

            HoldPhase::Holding => {
                // Keep gate held.
                DISPATCH_GATE.store(GATE_HOLDING, std::sync::atomic::Ordering::Release);

                // Track any star escalation & keep wanted cleared during hold.
                if live_stars > 0 {
                    if live_stars > self.held_stars {
                        self.held_stars = live_stars;
                    }
                    self.apply_wanted_hold(host, player);
                }

                // Automatic escalation tightening AND fresh sighting update if another witnessed crime occurs!
                if new_crime_allowed || live_stars > 0 {
                    let witnessed_fresh_crime = !cfg.require_witnesses
                        || recent_alarm
                        || witnesses_now > 0
                        || stats.game_witnesses_active
                        || stats.law_aware_of_player
                        || stats.nearby_cops_90m > 0;
                    if witnessed_fresh_crime {
                        let fresh_pos = Self::capture_crime_pos(player_pos);
                        self.crime_pos = Some(fresh_pos);
                    }

                    let probe_stars = self.held_stars.max(live_stars);
                    let new_cat = Self::classify_crime(
                        probe_stars,
                        inside_interior,
                        stats.player_jacking,
                        stats.nearby_hostile_armed,
                    );
                    if let Some(new_delay) = Self::compute_delay_secs(new_cat, &self.last_rurality, cfg) {
                        if new_delay < self.remaining_secs {
                            if cfg.debug_logging {
                                host.log(
                                    LogLevel::Info,
                                    &format!(
                                        "ESCALATION tightened: {} -> {} ({:.1}s -> {:.1}s)",
                                        self.category.label(),
                                        new_cat.label(),
                                        self.remaining_secs,
                                        new_delay
                                    ),
                                );
                            }
                            self.category = new_cat;
                            self.remaining_secs = new_delay;
                            if new_delay < self.total_secs {
                                self.total_secs = new_delay.max(1.0);
                            }
                        }
                    }
                }

                // Check "Break Hold If Cop Nearby" every frame.
                if cfg.break_hold_cop_dist_m > 0.0
                    && stats.closest_cop_dist_m <= cfg.break_hold_cop_dist_m
                {
                    self.release_hold(
                        host,
                        player,
                        player_pos,
                        now_wall_ms,
                        stats,
                        cfg,
                        "officer nearby",
                    );
                    return self.build_hud(player_pos, stats, cfg);
                }

                // Advance game-time countdown (pauses automatically when game is paused!).
                self.remaining_secs = (self.remaining_secs - dt_game_s).max(0.0);
                if self.remaining_secs <= 0.0 {
                    self.release_hold(
                        host,
                        player,
                        player_pos,
                        now_wall_ms,
                        stats,
                        cfg,
                        "countdown expired",
                    );
                }
            }

            HoldPhase::Open => {
                DISPATCH_GATE.store(GATE_OPEN, std::sync::atomic::Ordering::Release);
                if self.police_ignored_by_us {
                    game::set_all_police_ignore_ped(host, player, false);
                    self.police_ignored_by_us = false;
                }

                // Maintain the short post-release crime-scene anchor window (catches deferred incident
                // creation 1-3 frames after `SET_PLAYER_WANTED_LEVEL`), unless a real cop spots us
                // or we commit a fresh crime!
                self.maintain_scene_anchor(
                    host,
                    player,
                    now_wall_ms,
                    live_stars,
                    new_crime_allowed,
                    stats,
                    cfg.debug_logging,
                );

                if live_stars == 0 {
                    self.pending_scene_anchor = None;
                    let since = *self.clean_since_game_ms.get_or_insert(game_ms);
                    if game_ms.saturating_sub(since) >= 3_000 {
                        self.phase = HoldPhase::Armed;
                        self.held_stars = 0;
                        self.crime_pos = None;
                        self.searching_scene = false;
                        self.clean_since_game_ms = None;
                        DISPATCH_GATE.store(GATE_ARMED, std::sync::atomic::Ordering::Release);
                        if cfg.debug_logging {
                            host.log(LogLevel::Info, "wanted cleared -> dispatch gate re-armed");
                        }
                    }
                } else {
                    self.clean_since_game_ms = None;
                    self.held_stars = live_stars;
                    // Once the initial anchor window ends, mirror real spotted/pursuit transitions to HUD.
                    if self.pending_scene_anchor.is_none() && self.searching_scene {
                        let evasion = game::evasion_state_for_ped(host, player);
                        if evasion == 1 || stats.law_aware_of_player || stats.closest_cop_dist_m <= 45.0 {
                            self.searching_scene = false;
                        }
                    }
                }
            }
        }

        self.build_hud(player_pos, stats, cfg)
    }

    /// Cleanly releases any active hold during `NativeMod::shutdown`.
    pub fn force_release_on_shutdown(&mut self, host: &Host) {
        hooks::set_crime_scene_override(None);
        DISPATCH_GATE.store(GATE_OPEN, std::sync::atomic::Ordering::Release);
        if self.phase == HoldPhase::Holding || self.police_ignored_by_us {
            if host.natives().on_script_thread() {
                if let Some(player) = game::player_ped_id(host) {
                    if self.police_ignored_by_us {
                        game::set_all_police_ignore_ped(host, player, false);
                        self.police_ignored_by_us = false;
                    }
                    let stars = self.held_stars.clamp(1, 6);
                    if self.phase == HoldPhase::Holding && game::get_player_wanted_level(host, player) < stars {
                        game::set_player_wanted_level(host, player, stars);
                    }
                    self.trigger_all_player_incidents(host, player);
                }
            }
        }
        self.pending_scene_anchor = None;
        self.searching_scene = false;
        self.phase = HoldPhase::Open;
    }

    fn apply_wanted_hold(&mut self, host: &Host, player: Guid) {
        game::clear_player_wanted_level(host, player);
        game::set_all_police_ignore_ped(host, player, true);
        self.police_ignored_by_us = true;
    }

    fn drop_hold_on_death(&mut self, host: &Host, player: Guid, debug: bool) {
        hooks::clear_automated_alarm();
        if self.police_ignored_by_us {
            game::set_all_police_ignore_ped(host, player, false);
            self.police_ignored_by_us = false;
        }
        self.held_stars = 0;
        self.remaining_secs = 0.0;
        self.total_secs = 0.0;
        self.crime_pos = None;
        self.pending_scene_anchor = None;
        self.searching_scene = false;
        if debug {
            host.log(LogLevel::Info, "HOLD dropped: player died during countdown");
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn release_hold(
        &mut self,
        host: &Host,
        player: Guid,
        player_pos: [f32; 3],
        now_wall_ms: u64,
        stats: &WorldScanStats,
        cfg: &DispatchConfig,
        reason: &str,
    ) {
        let stars = self.held_stars.clamp(1, 6);
        self.phase = HoldPhase::Open;
        self.remaining_secs = 0.0;
        self.clean_since_game_ms = None;

        // 1. Open dispatch gates BEFORE restoring stars so dispatch fires immediately.
        DISPATCH_GATE.store(GATE_OPEN, std::sync::atomic::Ordering::Release);

        // 2. Stop hiding player from patrol cops.
        if self.police_ignored_by_us {
            game::set_all_police_ignore_ped(host, player, false);
            self.police_ignored_by_us = false;
        }

        let dispatch_to_scene = Self::should_dispatch_to_crime_scene(
            cfg.crime_scene_dispatch,
            reason,
            stats.law_aware_of_player,
            stats.closest_cop_dist_m,
            player_pos,
            self.crime_pos,
        );

        if dispatch_to_scene {
            let scene_pos = self.crime_pos.unwrap_or(player_pos);
            let fled_dist = game::dist3(player_pos, scene_pos);

            // 3a. Rewrite the synthetic `SET_PLAYER_WANTED_LEVEL` crime to `scene_pos` with
            //     immediate-spotted bits cleared so the incident is born at the crime scene!
            let cur = game::get_player_wanted_level(host, player);
            if cur < stars {
                hooks::set_crime_scene_override(Some(scene_pos));
                game::set_player_wanted_level(host, player, stars);
                hooks::set_crime_scene_override(None);
            }

            let mut anchor = SceneAnchor {
                pos: scene_pos,
                started_wall_ms: now_wall_ms,
                until_wall_ms: now_wall_ms.saturating_add(4_500),
                anchored_ids: [-1; 3],
            };
            self.anchor_player_incidents(host, player, &mut anchor, cfg.debug_logging);
            self.pending_scene_anchor = Some(anchor);
            self.searching_scene = true;
            self.scene_dispatch_banner_pending = true;

            if cfg.debug_logging {
                host.log(
                    LogLevel::Info,
                    &format!(
                        "HOLD released ({reason}): dispatched {stars}★ to CRIME SCENE ({:.0}, {:.0}, {:.0}) in Searching mode (player fled {:.0}m away)",
                        scene_pos[0], scene_pos[1], scene_pos[2], fled_dist
                    ),
                );
            }
        } else {
            // 3b. Player is still at/near the scene or spotted by a nearby officer: active pursuit!
            let cur = game::get_player_wanted_level(host, player);
            if cur < stars {
                game::set_player_wanted_level(host, player, stars);
            }
            self.trigger_all_player_incidents(host, player);
            self.pending_scene_anchor = None;
            self.searching_scene = false;

            if cfg.debug_logging {
                host.log(
                    LogLevel::Info,
                    &format!("HOLD released ({reason}): restored {stars}★ in active pursuit"),
                );
            }
        }
    }

    /// Triggers & anchors all active regional `CWantedIncident`s for the player to `anchor.pos`.
    fn anchor_player_incidents(
        &self,
        host: &Host,
        player: Guid,
        anchor: &mut SceneAnchor,
        debug: bool,
    ) {
        let player_eh = hooks::PLAYER_ENTITY_HANDLE.load(std::sync::atomic::Ordering::Acquire);
        for slot in 0..3 {
            let inc_id = game::wanted_incident_for_ped(host, player, slot as i32, true);
            if inc_id < 0 {
                continue;
            }
            let first_time = anchor.anchored_ids[slot] != inc_id;
            if first_time {
                game::immediately_report_incident(host, inc_id);
                let ok = game::anchor_wanted_incident_to_crime_scene(
                    host,
                    inc_id,
                    anchor.pos,
                    player_eh,
                    true,
                );
                anchor.anchored_ids[slot] = inc_id;
                if debug {
                    host.log(
                        LogLevel::Info,
                        &format!(
                            "anchored wanted incident slot={slot} id={inc_id} to crime scene ({:.0}, {:.0}, {:.0}) [mem_ok={ok}]",
                            anchor.pos[0], anchor.pos[1], anchor.pos[2]
                        ),
                    );
                }
            } else {
                // Re-anchor only if the engine drifted the incident back toward the player or flipped to Spotted.
                let drifted = game::wanted_incident_position(host, inc_id, true)
                    .is_some_and(|p| game::dist3(p, anchor.pos) > 12.0);
                let re_spotted = game::evasion_state_for_ped(host, player) == 1;
                if drifted || re_spotted {
                    let _ = game::anchor_wanted_incident_to_crime_scene(
                        host,
                        inc_id,
                        anchor.pos,
                        player_eh,
                        drifted,
                    );
                }
            }
        }
        hooks::CAPTURED_INCIDENT_PTR.store(0, std::sync::atomic::Ordering::Release);
    }

    #[allow(clippy::too_many_arguments)]
    fn maintain_scene_anchor(
        &mut self,
        host: &Host,
        player: Guid,
        now_wall_ms: u64,
        live_stars: i32,
        new_crime_allowed: bool,
        stats: &WorldScanStats,
        debug: bool,
    ) {
        let Some(mut anchor) = self.pending_scene_anchor else {
            return;
        };

        // Cancel immediately if the window expired, a fresh crime happened, a real patrol officer
        // got close / spotted the player, OR stars cleared after the incident had time to materialize.
        let any_anchored = anchor.anchored_ids.iter().any(|&id| id >= 0);
        let past_spawn_grace = now_wall_ms.saturating_sub(anchor.started_wall_ms) >= 800;
        let stars_genuinely_cleared = live_stars == 0 && (any_anchored || past_spawn_grace);
        let real_cop_contact = stats.closest_cop_dist_m <= 45.0
            || (stats.law_aware_of_player && stats.closest_cop_dist_m <= 90.0);
        if now_wall_ms >= anchor.until_wall_ms
            || stars_genuinely_cleared
            || new_crime_allowed
            || real_cop_contact
        {
            if real_cop_contact || new_crime_allowed {
                self.searching_scene = false;
            }
            self.pending_scene_anchor = None;
            return;
        }

        self.anchor_player_incidents(host, player, &mut anchor, debug);
        self.pending_scene_anchor = Some(anchor);
    }

    /// Triggers immediate dispatch across all 3 `CWantedComp` regional incident slots (`0, 1, 2`).
    fn trigger_all_player_incidents(&self, host: &Host, player: Guid) {
        for slot in 0..3 {
            let inc_id = game::wanted_incident_for_ped(host, player, slot, true);
            if inc_id >= 0 {
                game::immediately_report_incident(host, inc_id);
            }
        }
        hooks::CAPTURED_INCIDENT_PTR.store(0, std::sync::atomic::Ordering::Release);
    }

    fn effective_mult(&self, cfg: &DispatchConfig) -> f32 {
        1.0 + (self.last_rurality.raw_multiplier - 1.0) * cfg.rural_scaling.clamp(0.0, 3.0)
    }

    fn build_hud(
        &self,
        player_pos: [f32; 3],
        stats: &WorldScanStats,
        cfg: &DispatchConfig,
    ) -> DispatchHudState {
        let witnesses = if stats.player_loud_shooting {
            stats.nearby_witnesses_loud
        } else {
            stats.nearby_witnesses_quiet
        };
        let dist_from_scene_m = self.crime_pos.map(|cp| game::dist3(player_pos, cp));
        DispatchHudState {
            phase: self.phase,
            category: self.category,
            remaining_secs: self.remaining_secs,
            total_secs: self.total_secs,
            held_stars: self.held_stars,
            area_tier: self.last_rurality.tier,
            effective_multiplier: self.effective_mult(cfg),
            precinct_dist_m: self.last_rurality.precinct_dist_m,
            witnesses_nearby: witnesses,
            closest_cop_dist_m: stats.closest_cop_dist_m,
            dist_from_scene_m,
            searching_scene: self.searching_scene,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escalation_classification_prioritizes_heists_and_interiors() {
        assert_eq!(
            DispatchController::classify_crime(4, false, false, 0),
            CrimeCategory::HigherEndHeist
        );
        assert_eq!(
            DispatchController::classify_crime(3, true, false, 0),
            CrimeCategory::JewelryPawn
        );
        assert_eq!(
            DispatchController::classify_crime(1, true, false, 0),
            CrimeCategory::CommonStore
        );
        assert_eq!(
            DispatchController::classify_crime(1, false, true, 0),
            CrimeCategory::GrandTheftAuto
        );
        assert_eq!(
            DispatchController::classify_crime(2, false, false, 3),
            CrimeCategory::GangSpot
        );
        assert_eq!(
            DispatchController::classify_crime(1, false, false, 0),
            CrimeCategory::PettyCrime
        );
    }

    #[test]
    fn rural_scaling_amplifies_wilderness_delays_and_preserves_vanilla() {
        let wild = RuralityProfile {
            tier: AreaTier::Wilderness,
            nearest_precinct: "Ambrosia PD",
            precinct_dist_m: 3500.0,
            road_dist_m: 220.0,
            ambient_peds_120m: 0,
            raw_multiplier: 3.5,
        };
        let cfg = DispatchConfig {
            enabled: true,
            require_witnesses: true,
            crime_scene_dispatch: true,
            rural_scaling: 1.0,
            break_hold_cop_dist_m: 28.0,
            delays: CategoryDelays::for_preset(0),
            vanilla_passthrough: false,
            debug_logging: false,
        };
        let delay = DispatchController::compute_delay_secs(CrimeCategory::PettyCrime, &wild, &cfg)
            .expect("should hold");
        assert!((delay - 210.0).abs() < 0.5, "got {delay}");

        let vanilla = DispatchConfig {
            vanilla_passthrough: true,
            ..cfg
        };
        assert_eq!(
            DispatchController::compute_delay_secs(CrimeCategory::PettyCrime, &wild, &vanilla),
            None
        );
    }

    #[test]
    fn crime_scene_dispatch_triggers_only_when_player_fled_unspotted() {
        let scene = [100.0, 200.0, 10.0];
        let fled = [420.0, 200.0, 10.0]; // 320m away
        let lingering = [115.0, 205.0, 10.0]; // 16m away

        assert!(DispatchController::should_dispatch_to_crime_scene(
            true,
            "countdown expired",
            false,
            250.0,
            fled,
            Some(scene),
        ));
        // Still standing at the crime scene -> active pursuit
        assert!(!DispatchController::should_dispatch_to_crime_scene(
            true,
            "countdown expired",
            false,
            250.0,
            lingering,
            Some(scene),
        ));
        // Real cop spotted the player -> active pursuit
        assert!(!DispatchController::should_dispatch_to_crime_scene(
            true,
            "countdown expired",
            true,
            250.0,
            fled,
            Some(scene),
        ));
        assert!(!DispatchController::should_dispatch_to_crime_scene(
            true,
            "officer nearby",
            false,
            25.0,
            fled,
            Some(scene),
        ));
        // Setting disabled -> vanilla active pursuit
        assert!(!DispatchController::should_dispatch_to_crime_scene(
            false,
            "countdown expired",
            false,
            250.0,
            fled,
            Some(scene),
        ));
    }
}
