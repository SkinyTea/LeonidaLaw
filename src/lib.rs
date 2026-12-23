//! Leonida Law — native Linux PengVIn mod (ABI v1) for GTA VI 1.0.2.1.
//!
//! Overhauls Leonida's police behavior in one cohesive package:
//! 1. Non-lethal self-defense immunity (incapacitating unprovoked aggressors is excused;
//!    headshots, fatal force, executing downed NPCs, or starting the fight still earn stars).
//! 2. Nearby patrol cops react to hostile/armed NPCs and attempt to arrest them.
//! 3. Witness-aware crime reporting (zero witnesses + zero cops nearby -> no police response).
//! 4. Per-crime-category + Leonida rural/wilderness dispatch response delays with live
//!    in-game settings (`Pause -> Settings -> PengVIn -> Mods`) and a toggleable HUD timer.

mod dispatch;
mod game;
mod hooks;
mod hud;
mod locations;
mod self_defense;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::Instant;

use pengvin_mod::actions::{ActionId, KeyChord};
use pengvin_mod::config::ConfigId;
use pengvin_mod::input::{MOD_CTRL, VK_F8};
use pengvin_mod::overlay::Overlay;
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};

use crate::dispatch::{CategoryDelays, DispatchConfig, DispatchController, PRESET_NAMES};
use crate::hud::{HUD_CORNERS, HudBanner, HudSnapshot};
use crate::self_defense::{SelfDefenseConfig, SelfDefenseEvent, SelfDefenseTracker};

static CLOCK: OnceLock<Instant> = OnceLock::new();

fn now_wall_ms() -> u64 {
    CLOCK
        .get_or_init(Instant::now)
        .elapsed()
        .as_millis() as u64
}

/// Live atomic-backed settings updated instantaneously from `Pause -> Settings -> PengVIn -> Mods`.
struct Settings {
    self_defense_enabled: AtomicBool,
    cops_arrest_npcs: AtomicBool,
    cop_react_radius: AtomicI32,

    require_witnesses: AtomicBool,
    witness_radius_quiet: AtomicI32,
    witness_radius_loud: AtomicI32,

    response_delay_enabled: AtomicBool,
    crime_scene_dispatch: AtomicBool,
    preset: AtomicU32,
    rural_scaling_bits: AtomicU64,
    break_hold_cop_dist: AtomicI32,

    delay_petty: AtomicI32,
    delay_store: AtomicI32,
    delay_jewelry: AtomicI32,
    delay_gta: AtomicI32,
    delay_gang: AtomicI32,
    delay_heist: AtomicI32,

    show_hud: AtomicBool,
    hud_corner: AtomicU32,
    debug_logging: AtomicBool,

    // Config IDs retained so preset changes & hotkey toggles sync back to PengVIn's UI.
    id_show_hud: AtomicU32,
    id_delay_petty: AtomicU32,
    id_delay_store: AtomicU32,
    id_delay_jewelry: AtomicU32,
    id_delay_gta: AtomicU32,
    id_delay_gang: AtomicU32,
    id_delay_heist: AtomicU32,
}

impl Settings {
    fn new() -> Self {
        let def = CategoryDelays::for_preset(0);
        Self {
            self_defense_enabled: AtomicBool::new(true),
            cops_arrest_npcs: AtomicBool::new(true),
            cop_react_radius: AtomicI32::new(70),
            require_witnesses: AtomicBool::new(true),
            witness_radius_quiet: AtomicI32::new(50),
            witness_radius_loud: AtomicI32::new(95),
            response_delay_enabled: AtomicBool::new(true),
            crime_scene_dispatch: AtomicBool::new(true),
            preset: AtomicU32::new(0),
            rural_scaling_bits: AtomicU64::new(1.0_f64.to_bits()),
            break_hold_cop_dist: AtomicI32::new(28),
            delay_petty: AtomicI32::new(def.petty),
            delay_store: AtomicI32::new(def.store),
            delay_jewelry: AtomicI32::new(def.jewelry),
            delay_gta: AtomicI32::new(def.gta),
            delay_gang: AtomicI32::new(def.gang),
            delay_heist: AtomicI32::new(def.heist),
            show_hud: AtomicBool::new(true),
            hud_corner: AtomicU32::new(0),
            debug_logging: AtomicBool::new(false),
            id_show_hud: AtomicU32::new(0),
            id_delay_petty: AtomicU32::new(0),
            id_delay_store: AtomicU32::new(0),
            id_delay_jewelry: AtomicU32::new(0),
            id_delay_gta: AtomicU32::new(0),
            id_delay_gang: AtomicU32::new(0),
            id_delay_heist: AtomicU32::new(0),
        }
    }

    fn sync_hook_atomics(&self) {
        hooks::CFG_SELF_DEFENSE.store(self.self_defense_enabled.load(Ordering::Acquire), Ordering::Release);
        hooks::CFG_REQUIRE_WITNESSES.store(self.require_witnesses.load(Ordering::Acquire), Ordering::Release);
        hooks::CFG_RESPONSE_DELAY.store(self.response_delay_enabled.load(Ordering::Acquire), Ordering::Release);
        hooks::CFG_DEBUG_LOG.store(self.debug_logging.load(Ordering::Acquire), Ordering::Release);
    }

    fn self_defense_cfg(&self) -> SelfDefenseConfig {
        SelfDefenseConfig {
            self_defense_enabled: self.self_defense_enabled.load(Ordering::Acquire),
            cops_arrest_npcs: self.cops_arrest_npcs.load(Ordering::Acquire),
            cop_react_radius_m: self.cop_react_radius.load(Ordering::Acquire).max(10) as f32,
            witness_radius_quiet_m: self.witness_radius_quiet.load(Ordering::Acquire).max(10) as f32,
            witness_radius_loud_m: self.witness_radius_loud.load(Ordering::Acquire).max(20) as f32,
            debug_logging: self.debug_logging.load(Ordering::Acquire),
        }
    }

    fn dispatch_cfg(&self) -> DispatchConfig {
        let preset_idx = self.preset.load(Ordering::Acquire);
        DispatchConfig {
            enabled: self.response_delay_enabled.load(Ordering::Acquire),
            require_witnesses: self.require_witnesses.load(Ordering::Acquire),
            crime_scene_dispatch: self.crime_scene_dispatch.load(Ordering::Acquire),
            rural_scaling: f64::from_bits(self.rural_scaling_bits.load(Ordering::Acquire)) as f32,
            break_hold_cop_dist_m: self.break_hold_cop_dist.load(Ordering::Acquire).max(0) as f32,
            delays: CategoryDelays {
                petty: self.delay_petty.load(Ordering::Acquire),
                store: self.delay_store.load(Ordering::Acquire),
                jewelry: self.delay_jewelry.load(Ordering::Acquire),
                gta: self.delay_gta.load(Ordering::Acquire),
                gang: self.delay_gang.load(Ordering::Acquire),
                heist: self.delay_heist.load(Ordering::Acquire),
            },
            vanilla_passthrough: preset_idx == 4,
            debug_logging: self.debug_logging.load(Ordering::Acquire),
        }
    }
}

/// How long gameplay must stay live, faded in, and collision-loaded before arming hooks & HUD.
const GAMEPLAY_SETTLE_MS: u64 = 1_500;

struct RuntimeState {
    self_defense: SelfDefenseTracker,
    dispatch: DispatchController,
    last_player: game::Guid,
    last_scan_ms: u64,
    ready_since_ms: Option<u64>,
    gameplay_live: bool,
    last_stats: self_defense::WorldScanStats,
    last_seen_sd_ms: u64,
    last_seen_nw_ms: u64,
    banner: Option<HudBanner>,
}

impl RuntimeState {
    fn new() -> Self {
        Self {
            self_defense: SelfDefenseTracker::new(),
            dispatch: DispatchController::new(),
            last_player: game::INVALID_GUID,
            last_scan_ms: 0,
            ready_since_ms: None,
            gameplay_live: false,
            last_stats: self_defense::WorldScanStats::default(),
            last_seen_sd_ms: 0,
            last_seen_nw_ms: 0,
            banner: None,
        }
    }
}

struct LeonidaLawMod {
    host: Host,
    settings: Settings,
    runtime: Mutex<RuntimeState>,
    hud_snap: RwLock<HudSnapshot>,
}

impl NativeMod for LeonidaLawMod {
    const HAS_OVERLAY: bool = true;

    fn init(host: Host) -> Result<Self, String> {
        let _ = CLOCK.get_or_init(Instant::now);
        let ts = host.title_timestamp();
        if ts != 0 && ts != game::EXPECTED_TITLE_TIMESTAMP {
            host.log(
                LogLevel::Warn,
                &format!(
                    "title timestamp {ts} differs from tested 1.0.2.1 ({}); verifying hook bytes anyway",
                    game::EXPECTED_TITLE_TIMESTAMP
                ),
            );
        }

        let installed = hooks::install_all(&host)?;
        if !installed.report_crime {
            host.log(
                LogLevel::Warn,
                "ReportCrime detour unavailable; self-defense & zero-witness crime filtering degraded",
            );
        }
        if !installed.dispatch_gates_ready() {
            host.log(
                LogLevel::Warn,
                "one or more dispatch spawn gates unavailable; response-time holding may leak units",
            );
        }

        let settings = Settings::new();
        settings.sync_hook_atomics();

        host.log(
            LogLevel::Info,
            &format!(
                "Leonida Law v0.1.3 initialized (title_base={:#x}, data_dir={})",
                host.title_base(),
                host.data_dir(),
            ),
        );

        Ok(Self {
            host,
            settings,
            runtime: Mutex::new(RuntimeState::new()),
            hud_snap: RwLock::new(HudSnapshot::default()),
        })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let user = std::ptr::from_ref(self) as usize;
        let cfg = host.config();

        // --- Self-Defense & NPC Policing ---
        let id = cfg
            .register_bool(
                "self_defense_enabled",
                "Self-Defense (Non-Lethal)",
                "Excuse non-lethal force (e.g. knee/limb incapacitation) against unprovoked NPCs who pull weapons or attack you. Lethal force, headshots, or attacking first still triggers wanted levels.",
                true,
                Some(cb_self_defense),
                user,
            )
            .ok_or("failed to register self_defense_enabled")?;
        self.settings
            .self_defense_enabled
            .store(cfg.get_bool(id), Ordering::Release);

        let id = cfg
            .register_bool(
                "cops_arrest_npcs",
                "Cops Arrest Hostile NPCs",
                "Nearby patrol officers notice unprovoked NPCs pulling weapons or firing shots and attempt to arrest them.",
                true,
                Some(cb_cops_arrest_npcs),
                user,
            )
            .ok_or("failed to register cops_arrest_npcs")?;
        self.settings
            .cops_arrest_npcs
            .store(cfg.get_bool(id), Ordering::Release);

        let id = cfg
            .register_int(
                "cop_react_radius",
                "Cop Reaction Range (m)",
                "Distance within which nearby patrol officers step in to arrest hostile NPCs.",
                70,
                20,
                150,
                5,
                Some(cb_cop_react_radius),
                user,
            )
            .ok_or("failed to register cop_react_radius")?;
        self.settings
            .cop_react_radius
            .store(cfg.get_int(id) as i32, Ordering::Release);

        // --- Witness Realism ---
        let id = cfg
            .register_bool(
                "require_witnesses",
                "Require Witnesses",
                "Crimes committed with zero witnesses and zero police nearby will not trigger a wanted level.",
                true,
                Some(cb_require_witnesses),
                user,
            )
            .ok_or("failed to register require_witnesses")?;
        self.settings
            .require_witnesses
            .store(cfg.get_bool(id), Ordering::Release);

        let id = cfg
            .register_int(
                "witness_radius_quiet",
                "Quiet Witness Range (m)",
                "Maximum distance for civilians to witness non-gunfire crimes.",
                50,
                15,
                150,
                5,
                Some(cb_witness_quiet),
                user,
            )
            .ok_or("failed to register witness_radius_quiet")?;
        self.settings
            .witness_radius_quiet
            .store(cfg.get_int(id) as i32, Ordering::Release);

        let id = cfg
            .register_int(
                "witness_radius_loud",
                "Gunfire Witness Range (m)",
                "Maximum distance for civilians to hear/witness gunfire.",
                95,
                30,
                250,
                5,
                Some(cb_witness_loud),
                user,
            )
            .ok_or("failed to register witness_radius_loud")?;
        self.settings
            .witness_radius_loud
            .store(cfg.get_int(id) as i32, Ordering::Release);

        // --- Police Response Times & Rurality ---
        let id = cfg
            .register_bool(
                "response_delay_enabled",
                "Realistic Response Delays",
                "Delay police dispatch by crime category and rurality instead of instant response.",
                true,
                Some(cb_response_delay),
                user,
            )
            .ok_or("failed to register response_delay_enabled")?;
        self.settings
            .response_delay_enabled
            .store(cfg.get_bool(id), Ordering::Release);

        let id = cfg
            .register_bool(
                "crime_scene_dispatch",
                "Dispatch to Crime Scene",
                "When delayed police arrive after you have already fled the scene unseen, units investigate the original crime scene in search mode instead of homing onto your current location.",
                true,
                Some(cb_crime_scene_dispatch),
                user,
            )
            .ok_or("failed to register crime_scene_dispatch")?;
        self.settings
            .crime_scene_dispatch
            .store(cfg.get_bool(id), Ordering::Release);

        let id = cfg
            .register_choice(
                "preset",
                "Response Time Preset",
                "Applies base delays across all 6 crime categories (Realistic, Slow, Fast, Instant, Vanilla).",
                PRESET_NAMES,
                0,
                Some(cb_preset),
                user,
            )
            .ok_or("failed to register preset")?;
        self.settings
            .preset
            .store(cfg.get_choice(id), Ordering::Release);

        let id = cfg
            .register_float(
                "rural_scaling",
                "Rural / Wilderness Scaling",
                "Multiplies dispatch delay by distance to police stations, off-road distance, and sparse population (0.0 = flat delays, 1.0 = realistic, 2.0+ = extra slow sticks).",
                1.0,
                0.0,
                3.0,
                0.25,
                Some(cb_rural_scaling),
                user,
            )
            .ok_or("failed to register rural_scaling")?;
        self.settings
            .rural_scaling_bits
            .store(cfg.get_float(id).to_bits(), Ordering::Release);

        let id = cfg
            .register_int(
                "break_hold_cop_dist",
                "Break Hold If Cop Nearby (m)",
                "Releases dispatch immediately if a real officer is already within this distance (0 = disabled).",
                28,
                0,
                100,
                2,
                Some(cb_break_hold_dist),
                user,
            )
            .ok_or("failed to register break_hold_cop_dist")?;
        self.settings
            .break_hold_cop_dist
            .store(cfg.get_int(id) as i32, Ordering::Release);

        // Per-category base delays (seconds; 0 = Instant)
        let def = CategoryDelays::for_preset(0);
        let id = cfg
            .register_int(
                "delay_petty",
                "Petty Crime Delay (s)",
                "Base dispatch delay for 1-2 star petty offenses (0 = instant).",
                i64::from(def.petty),
                0,
                600,
                5,
                Some(cb_delay_petty),
                user,
            )
            .ok_or("failed to register delay_petty")?;
        self.settings.id_delay_petty.store(id, Ordering::Release);
        self.settings
            .delay_petty
            .store(cfg.get_int(id) as i32, Ordering::Release);

        let id = cfg
            .register_int(
                "delay_store",
                "Common Store Delay (s)",
                "Base dispatch delay for everyday retail / interior crimes.",
                i64::from(def.store),
                0,
                600,
                5,
                Some(cb_delay_store),
                user,
            )
            .ok_or("failed to register delay_store")?;
        self.settings.id_delay_store.store(id, Ordering::Release);
        self.settings
            .delay_store
            .store(cfg.get_int(id) as i32, Ordering::Release);

        let id = cfg
            .register_int(
                "delay_jewelry",
                "Jewelry / Pawn Delay (s)",
                "Base dispatch delay for 3-star high-value interior robberies.",
                i64::from(def.jewelry),
                0,
                600,
                5,
                Some(cb_delay_jewelry),
                user,
            )
            .ok_or("failed to register delay_jewelry")?;
        self.settings.id_delay_jewelry.store(id, Ordering::Release);
        self.settings
            .delay_jewelry
            .store(cfg.get_int(id) as i32, Ordering::Release);

        let id = cfg
            .register_int(
                "delay_gta",
                "Grand Theft Auto Delay (s)",
                "Base dispatch delay for carjacking and vehicle theft.",
                i64::from(def.gta),
                0,
                600,
                5,
                Some(cb_delay_gta),
                user,
            )
            .ok_or("failed to register delay_gta")?;
        self.settings.id_delay_gta.store(id, Ordering::Release);
        self.settings
            .delay_gta
            .store(cfg.get_int(id) as i32, Ordering::Release);

        let id = cfg
            .register_int(
                "delay_gang",
                "Gang Spot Delay (s)",
                "Base dispatch delay for shootouts near hostile armed groups.",
                i64::from(def.gang),
                0,
                600,
                5,
                Some(cb_delay_gang),
                user,
            )
            .ok_or("failed to register delay_gang")?;
        self.settings.id_delay_gang.store(id, Ordering::Release);
        self.settings
            .delay_gang
            .store(cfg.get_int(id) as i32, Ordering::Release);

        let id = cfg
            .register_int(
                "delay_heist",
                "Higher-End Heist Delay (s)",
                "Base dispatch delay for 4-6 star major crimes & heists.",
                i64::from(def.heist),
                0,
                600,
                5,
                Some(cb_delay_heist),
                user,
            )
            .ok_or("failed to register delay_heist")?;
        self.settings.id_delay_heist.store(id, Ordering::Release);
        self.settings
            .delay_heist
            .store(cfg.get_int(id) as i32, Ordering::Release);

        // --- HUD & Diagnostics ---
        let id = cfg
            .register_bool(
                "show_hud",
                "Show Dispatch HUD Widget",
                "Displays active police dispatch countdown, rurality multiplier, and self-defense status.",
                true,
                Some(cb_show_hud),
                user,
            )
            .ok_or("failed to register show_hud")?;
        self.settings.id_show_hud.store(id, Ordering::Release);
        self.settings
            .show_hud
            .store(cfg.get_bool(id), Ordering::Release);

        let id = cfg
            .register_choice(
                "hud_corner",
                "HUD Corner",
                "Screen corner for the dispatch HUD widget.",
                HUD_CORNERS,
                0,
                Some(cb_hud_corner),
                user,
            )
            .ok_or("failed to register hud_corner")?;
        self.settings
            .hud_corner
            .store(cfg.get_choice(id), Ordering::Release);

        let id = cfg
            .register_bool(
                "debug_logging",
                "Verbose Debug Log",
                "Logs crime hashes, damage bones, witness counts, rurality multipliers, and cop arrests to leonida-law.log.",
                false,
                Some(cb_debug_logging),
                user,
            )
            .ok_or("failed to register debug_logging")?;
        self.settings
            .debug_logging
            .store(cfg.get_bool(id), Ordering::Release);

        host.actions()
            .action("toggle_hud", "Toggle Dispatch HUD")
            .description("Shows or hides the Leonida Law HUD widget.")
            .default_key(KeyChord::new(VK_F8, MOD_CTRL))
            .on_trigger(on_toggle_hud, user)
            .ok_or("failed to register toggle_hud action")?;

        self.settings.sync_hook_atomics();
        Ok(())
    }

    fn tick(&self, _frame: u32, _dt: f64, player_ready: bool) {
        let now_ms = now_wall_ms();

        // Never run ped scans, road-node queries, or active detours during boot / loading screens!
        // `player_ready` (`PLAYER_PED != 0`) flips true while the loading screen is still black.
        if !player_ready
            || game::is_loading_screen_active(&self.host)
            || game::is_load_scene_active(&self.host)
        {
            hooks::set_hooks_active(false);
            hooks::clear_automated_alarm();
            hooks::PLAYER_PED_HANDLE.store(game::INVALID_POOL_HANDLE, Ordering::Release);
            hooks::PLAYER_ENTITY_HANDLE.store(game::INVALID_POOL_HANDLE, Ordering::Release);
            if let Ok(mut rt) = self.runtime.lock() {
                if rt.gameplay_live {
                    rt.gameplay_live = false;
                    rt.self_defense.reset();
                    rt.dispatch.force_release_on_shutdown(&self.host);
                }
                rt.ready_since_ms = None;
            }
            if let Ok(mut snap) = self.hud_snap.write() {
                snap.ready = false;
            }
            return;
        }

        let Some(player) = game::player_ped_id(&self.host) else {
            return;
        };

        let Ok(mut rt) = self.runtime.lock() else {
            return;
        };

        // Wait until the screen has actually faded in and collision around the player has loaded,
        // and stayed stable for `GAMEPLAY_SETTLE_MS`, before arming hooks & showing the HUD.
        if !rt.gameplay_live {
            let faded_in = game::is_screen_faded_in(&self.host);
            let coll_ready = game::has_collision_loaded_around_entity(&self.host, player);
            if !faded_in || !coll_ready {
                rt.ready_since_ms = None;
                drop(rt);
                if let Ok(mut snap) = self.hud_snap.write() {
                    snap.ready = false;
                }
                return;
            }
            let since = *rt.ready_since_ms.get_or_insert(now_ms);
            if now_ms.saturating_sub(since) < GAMEPLAY_SETTLE_MS {
                return;
            }
            rt.gameplay_live = true;
            rt.last_scan_ms = 0;
            hooks::set_hooks_active(true);
            self.host.log(
                LogLevel::Info,
                "gameplay live & faded in — Leonida Law hooks armed",
            );
        }

        let Some(player_pos) = game::entity_coords(&self.host, player) else {
            return;
        };

        let sd_cfg = self.settings.self_defense_cfg();
        let disp_cfg = self.settings.dispatch_cfg();

        // Reset trackers cleanly on protagonist switch / save reload.
        if rt.last_player != player {
            rt.last_player = player;
            rt.self_defense.reset();
            hooks::clear_automated_alarm();
            rt.last_scan_ms = 0;
        }

        let live_stars = game::get_player_wanted_level(&self.host, player);

        // Scan nearby peds every ~150 ms (or immediately on first ready tick) via `GET_PED_NEARBY_PEDS`.
        if rt.last_scan_ms == 0 || now_ms.saturating_sub(rt.last_scan_ms) >= 150 {
            rt.last_scan_ms = now_ms;
            let holding = rt.dispatch.is_holding();
            let (stats, hook_snap, sd_event) = rt.self_defense.update(
                &self.host,
                player,
                player_pos,
                live_stars,
                holding,
                now_ms,
                &sd_cfg,
            );
            rt.last_stats = stats;

            let ph = rt.self_defense.player_ped_handle();
            if ph != game::INVALID_POOL_HANDLE {
                hooks::PLAYER_PED_HANDLE.store(ph, Ordering::Release);
            }
            let eh = rt.self_defense.player_entity_handle();
            if eh != game::INVALID_POOL_HANDLE {
                hooks::PLAYER_ENTITY_HANDLE.store(eh, Ordering::Release);
            }
            hooks::publish_snapshot(hook_snap);

            match sd_event {
                SelfDefenseEvent::LethalBreach {
                    stars,
                    reason,
                    excused_by_us,
                } => {
                    let civilian_witnesses = if stats.player_holding_firearm && !stats.weapon_silenced {
                        stats.nearby_witnesses_loud
                    } else {
                        stats.nearby_witnesses_quiet
                    };
                    let witnessed = !disp_cfg.require_witnesses
                        || civilian_witnesses > 0
                        || stats.nearby_cops_90m > 0
                        || stats.game_witnesses_active
                        || stats.law_aware_of_player;
                    if witnessed || live_stars > 0 {
                        rt.banner = Some(HudBanner {
                            text: reason,
                            color: [1.0, 0.32, 0.28, 1.0],
                            until_ms: now_ms + 4_500,
                        });
                    }
                    // ONLY restore wanted stars if OUR self-defense hook actually suppressed a
                    // crime against that exact victim! Never manufacture synthetic wanted levels
                    // for kills (e.g. gang hideout enemies) that vanilla GTA VI didn't report.
                    if excused_by_us && witnessed && live_stars < stars {
                        game::set_player_wanted_level(&self.host, player, stars);
                    }
                }
                SelfDefenseEvent::CopArrestingNpc => {
                    rt.banner = Some(HudBanner {
                        text: "PATROL OFFICER ARRESTING HOSTILE NPC",
                        color: [0.32, 0.72, 1.0, 1.0],
                        until_ms: now_ms + 4_000,
                    });
                }
                SelfDefenseEvent::None => {}
            }
        }

        // Surface hook-side self-defense & zero-witness banners.
        let hook_sd_ms = hooks::LAST_SELF_DEFENSE_MS.load(Ordering::Relaxed);
        if hook_sd_ms > rt.last_seen_sd_ms {
            rt.last_seen_sd_ms = hook_sd_ms;
            rt.banner = Some(HudBanner {
                text: "SELF-DEFENSE EXCUSED (NON-LETHAL)",
                color: [0.36, 0.90, 0.58, 1.0],
                until_ms: now_ms + 3_500,
            });
        }
        let hook_nw_ms = hooks::LAST_NO_WITNESS_MS.load(Ordering::Relaxed);
        if hook_nw_ms > rt.last_seen_nw_ms {
            rt.last_seen_nw_ms = hook_nw_ms;
            rt.banner = Some(HudBanner {
                text: "NO WITNESSES — UNREPORTED",
                color: [0.68, 0.78, 0.90, 1.0],
                until_ms: now_ms + 3_500,
            });
        }

        // Advance dispatch response-time & wanted-hold controller every frame (smooth game-time timer).
        let last_stats = rt.last_stats;
        let disp_hud = rt.dispatch.tick(
            &self.host,
            player,
            player_pos,
            now_ms,
            &last_stats,
            &disp_cfg,
        );
        if rt.dispatch.take_scene_dispatch_banner() {
            rt.banner = Some(HudBanner {
                text: "POLICE DISPATCHED TO CRIME SCENE",
                color: [0.24, 0.82, 0.88, 1.0],
                until_ms: now_ms + 4_500,
            });
        }

        let hud_out = HudSnapshot {
            ready: true,
            dispatch: disp_hud,
            banner: rt.banner,
            active_aggressors: last_stats.active_aggressors,
            active_arrests: last_stats.active_arrests,
            now_ms,
        };
        drop(rt);

        if let Ok(mut snap) = self.hud_snap.write() {
            *snap = hud_out;
        }
    }

    fn overlay(&self, surface: &Overlay) {
        if !self.settings.show_hud.load(Ordering::Acquire) {
            return;
        }
        let Ok(snap) = self.hud_snap.read() else {
            return;
        };
        let corner = self.settings.hud_corner.load(Ordering::Acquire);
        hud::draw(surface, &snap, corner);
    }

    fn shutdown(&self) {
        if let Ok(mut rt) = self.runtime.lock() {
            rt.dispatch.force_release_on_shutdown(&self.host);
        }
        hooks::uninstall_all(&self.host);
        self.host.log(LogLevel::Info, "Leonida Law stopped cleanly");
    }
}

declare_mod!(LeonidaLawMod);

// ---- C-ABI Config & Hotkey Callbacks (all wrapped in `catch_unwind`) ------

unsafe fn from_user<'a>(user: usize) -> Option<&'a LeonidaLawMod> {
    if user == 0 {
        None
    } else {
        // SAFETY: `user` is the stable heap address of `LeonidaLawMod` passed from `register`.
        Some(unsafe { &*(user as *const LeonidaLawMod) })
    }
}

unsafe extern "C" fn cb_self_defense(user: usize, _id: ConfigId, val: bool) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.self_defense_enabled.store(val, Ordering::Release);
            m.settings.sync_hook_atomics();
        }
    }));
}

unsafe extern "C" fn cb_cops_arrest_npcs(user: usize, _id: ConfigId, val: bool) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.cops_arrest_npcs.store(val, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_cop_react_radius(user: usize, _id: ConfigId, val: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.cop_react_radius.store(val as i32, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_require_witnesses(user: usize, _id: ConfigId, val: bool) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.require_witnesses.store(val, Ordering::Release);
            m.settings.sync_hook_atomics();
        }
    }));
}

unsafe extern "C" fn cb_witness_quiet(user: usize, _id: ConfigId, val: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.witness_radius_quiet.store(val as i32, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_witness_loud(user: usize, _id: ConfigId, val: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.witness_radius_loud.store(val as i32, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_response_delay(user: usize, _id: ConfigId, val: bool) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.response_delay_enabled.store(val, Ordering::Release);
            m.settings.sync_hook_atomics();
        }
    }));
}

unsafe extern "C" fn cb_crime_scene_dispatch(user: usize, _id: ConfigId, val: bool) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.crime_scene_dispatch.store(val, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_preset(user: usize, _id: ConfigId, idx: u32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.preset.store(idx, Ordering::Release);
            if idx < 4 {
                let d = CategoryDelays::for_preset(idx);
                let cfg = m.host.config();
                m.settings.delay_petty.store(d.petty, Ordering::Release);
                m.settings.delay_store.store(d.store, Ordering::Release);
                m.settings.delay_jewelry.store(d.jewelry, Ordering::Release);
                m.settings.delay_gta.store(d.gta, Ordering::Release);
                m.settings.delay_gang.store(d.gang, Ordering::Release);
                m.settings.delay_heist.store(d.heist, Ordering::Release);

                let _ = cfg.set_int(m.settings.id_delay_petty.load(Ordering::Acquire), i64::from(d.petty));
                let _ = cfg.set_int(m.settings.id_delay_store.load(Ordering::Acquire), i64::from(d.store));
                let _ = cfg.set_int(m.settings.id_delay_jewelry.load(Ordering::Acquire), i64::from(d.jewelry));
                let _ = cfg.set_int(m.settings.id_delay_gta.load(Ordering::Acquire), i64::from(d.gta));
                let _ = cfg.set_int(m.settings.id_delay_gang.load(Ordering::Acquire), i64::from(d.gang));
                let _ = cfg.set_int(m.settings.id_delay_heist.load(Ordering::Acquire), i64::from(d.heist));
            }
            let name = PRESET_NAMES.get(idx as usize).copied().unwrap_or("Custom");
            m.host.toast(&format!("Leonida Law preset: {name}"), 2500);
        }
    }));
}

unsafe extern "C" fn cb_rural_scaling(user: usize, _id: ConfigId, val: f64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.rural_scaling_bits.store(val.to_bits(), Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_break_hold_dist(user: usize, _id: ConfigId, val: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.break_hold_cop_dist.store(val as i32, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_delay_petty(user: usize, _id: ConfigId, val: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.delay_petty.store(val as i32, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_delay_store(user: usize, _id: ConfigId, val: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.delay_store.store(val as i32, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_delay_jewelry(user: usize, _id: ConfigId, val: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.delay_jewelry.store(val as i32, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_delay_gta(user: usize, _id: ConfigId, val: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.delay_gta.store(val as i32, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_delay_gang(user: usize, _id: ConfigId, val: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.delay_gang.store(val as i32, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_delay_heist(user: usize, _id: ConfigId, val: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.delay_heist.store(val as i32, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_show_hud(user: usize, _id: ConfigId, val: bool) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.show_hud.store(val, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_hud_corner(user: usize, _id: ConfigId, idx: u32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.hud_corner.store(idx, Ordering::Release);
        }
    }));
}

unsafe extern "C" fn cb_debug_logging(user: usize, _id: ConfigId, val: bool) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            m.settings.debug_logging.store(val, Ordering::Release);
            m.settings.sync_hook_atomics();
        }
    }));
}

unsafe extern "C" fn on_toggle_hud(user: usize, _id: ActionId) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(m) = unsafe { from_user(user) } {
            let next = !m.settings.show_hud.load(Ordering::Acquire);
            m.settings.show_hud.store(next, Ordering::Release);
            let cfg_id = m.settings.id_show_hud.load(Ordering::Acquire);
            if cfg_id != 0 {
                let _ = m.host.config().set_bool(cfg_id, next);
            }
            m.host.toast(
                if next {
                    "Leonida Law HUD: ON"
                } else {
                    "Leonida Law HUD: OFF"
                },
                2000,
            );
        }
    }));
}
