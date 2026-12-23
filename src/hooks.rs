//! Low-level Win64 runtime detours for GTA VI 1.0.2.1's crime reporting and police dispatch gates.
//!
//! Safety invariants:
//! - Detours may run on ANY title thread (AI, physics, dispatch, script).
//! - Detours NEVER invoke script natives or UI/toast APIs.
//! - Detours use only lock-free atomics, a tiny `RwLock` snapshot refreshed by `tick()`,
//!   and PengVIn's guarded `host.memory().read(...)`.
//! - Every detour wraps its logic in `catch_unwind` and falls back to the original trampoline on panic.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{OnceLock, RwLock};

use pengvin_mod::{Host, LogLevel};

use crate::game::{self, INVALID_POOL_HANDLE};

/// Dispatch gate states (zero-race `Armed -> Holding -> Open`).
pub const GATE_OPEN: u32 = 0;
pub const GATE_ARMED: u32 = 1;
pub const GATE_HOLDING: u32 = 2;

/// Global host handle for guarded memory reads inside detours.
static HOOK_HOST: OnceLock<Host> = OnceLock::new();
/// Master runtime activation flag: stays FALSE during boot & loading screens and during `shutdown()`,
/// so all 5 detours pass straight through untouched until gameplay has faded in!
static HOOKS_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn set_hooks_active(active: bool) {
    HOOKS_ACTIVE.store(active, Ordering::Release);
    if !active {
        DISPATCH_GATE.store(GATE_OPEN, Ordering::Release);
    }
}

/// Local player's current 32-bit ped-only pool handle (`CCrime+0x100`).
pub static PLAYER_PED_HANDLE: AtomicU32 = AtomicU32::new(INVALID_POOL_HANDLE);
/// Local player's current 32-bit generic entity pool handle (`CCrime+0x118`, `CWantedIncident+0x2A78`).
pub static PLAYER_ENTITY_HANDLE: AtomicU32 = AtomicU32::new(INVALID_POOL_HANDLE);
/// Current dispatch gate mode (`GATE_OPEN`, `GATE_ARMED`, `GATE_HOLDING`).
pub static DISPATCH_GATE: AtomicU32 = AtomicU32::new(GATE_OPEN);
/// Set by `Incident_TriggerDispatch` when it synchronously intercepts a player dispatch.
pub static DISPATCH_TRIGGERED_BY_HOOK: AtomicBool = AtomicBool::new(false);
/// Captured `CWantedIncident*` pointer from `Incident_TriggerDispatch` (for diagnostics / release).
pub static CAPTURED_INCIDENT_PTR: AtomicUsize = AtomicUsize::new(0);

/// Feature toggles mirrored as atomics for lock-free hook reads.
pub static CFG_SELF_DEFENSE: AtomicBool = AtomicBool::new(true);
pub static CFG_REQUIRE_WITNESSES: AtomicBool = AtomicBool::new(true);
pub static CFG_RESPONSE_DELAY: AtomicBool = AtomicBool::new(true);
pub static CFG_DEBUG_LOG: AtomicBool = AtomicBool::new(false);

/// Telemetry counters observed by `tick()` and HUD.
pub static COUNT_SUPPRESSED_SELF_DEFENSE: AtomicU32 = AtomicU32::new(0);
pub static COUNT_SUPPRESSED_NO_WITNESS: AtomicU32 = AtomicU32::new(0);
pub static LAST_CRIME_HASH: AtomicU32 = AtomicU32::new(0);
pub static LAST_CRIME_SEQ: AtomicU32 = AtomicU32::new(0);
/// Set when a crime was allowed through `ReportCrime` (signals `tick()` that a real crime occurred).
pub static ALLOWED_CRIME_SEQ: AtomicU32 = AtomicU32::new(0);
/// Last allowed crime's world position captured from `CCrime+0x140` (IEEE-754 f32 bits).
static LAST_CRIME_POS_VALID: AtomicBool = AtomicBool::new(false);
static LAST_CRIME_POS_X: AtomicU32 = AtomicU32::new(0);
static LAST_CRIME_POS_Y: AtomicU32 = AtomicU32::new(0);
static LAST_CRIME_POS_Z: AtomicU32 = AtomicU32::new(0);

/// Synchronous crime-scene override active ONLY during `SET_PLAYER_WANTED_LEVEL` inside `release_hold()`
/// when the player has already fled away from the scene: rewrites `CCrime+0x140` to the saved
/// crime scene and clears the immediate-spotted bits (`+0xE0 & 0x40`, `+0x6E & 0x01`).
static OVERRIDE_CRIME_ACTIVE: AtomicBool = AtomicBool::new(false);
static OVERRIDE_CRIME_X: AtomicU32 = AtomicU32::new(0);
static OVERRIDE_CRIME_Y: AtomicU32 = AtomicU32::new(0);
static OVERRIDE_CRIME_Z: AtomicU32 = AtomicU32::new(0);

/// Returns the most recent allowed crime's world coordinates captured from `CCrime+0x140`, if valid.
pub fn last_allowed_crime_pos() -> Option<[f32; 3]> {
    if !LAST_CRIME_POS_VALID.load(Ordering::Acquire) {
        return None;
    }
    let pos = [
        f32::from_bits(LAST_CRIME_POS_X.load(Ordering::Relaxed)),
        f32::from_bits(LAST_CRIME_POS_Y.load(Ordering::Relaxed)),
        f32::from_bits(LAST_CRIME_POS_Z.load(Ordering::Relaxed)),
    ];
    let non_zero = pos[0].abs() + pos[1].abs() + pos[2].abs() > 0.01;
    (non_zero && pos[0].is_finite() && pos[1].is_finite() && pos[2].is_finite()).then_some(pos)
}

/// Arms or disarms the synchronous `ReportCrime` crime-scene coordinate override.
pub fn set_crime_scene_override(pos: Option<[f32; 3]>) {
    match pos {
        Some(p) if p[0].is_finite() && p[1].is_finite() && p[2].is_finite() => {
            OVERRIDE_CRIME_X.store(p[0].to_bits(), Ordering::Relaxed);
            OVERRIDE_CRIME_Y.store(p[1].to_bits(), Ordering::Relaxed);
            OVERRIDE_CRIME_Z.store(p[2].to_bits(), Ordering::Relaxed);
            OVERRIDE_CRIME_ACTIVE.store(true, Ordering::Release);
        }
        _ => {
            OVERRIDE_CRIME_ACTIVE.store(false, Ordering::Release);
        }
    }
}

/// Most recent timestamp (monotonic ms) a self-defense crime was excused (for HUD flash).
pub static LAST_SELF_DEFENSE_MS: AtomicU64 = AtomicU64::new(0);
/// Most recent timestamp (monotonic ms) a zero-witness crime was dropped (for HUD flash).
pub static LAST_NO_WITNESS_MS: AtomicU64 = AtomicU64::new(0);
/// Most recent timestamp (monotonic ms) an automated robbery-site alarm or CCTV crime passed
/// through `ReportCrime` (prevents `dispatch.rs`'s zero-witness safety net from clearing it!).
static LAST_AUTOMATED_ALARM_MS: AtomicU64 = AtomicU64::new(0);

/// Returns true if `CCrime` came from an electronic robbery-site alarm or security camera rather
/// than a human eyewitness (verified in GTA VI 1.0.2.1: `+0x15C == 9` robbery-site alarm at
/// `0x143023934`; `+0x15D == 2` CCTV sighting at `0x143022eb1`; `+0x15D == 4` blind robbery
/// alarm at `0x1430230e9`; `+0x15D == 5` alarm + CCTV at `0x143023018`).
#[inline]
pub const fn is_automated_alarm_or_cctv(crime_source: u8, report_mode: u8) -> bool {
    crime_source == 9 || matches!(report_mode, 2 | 4 | 5)
}

/// Returns true if an automated alarm or CCTV crime was reported within the last `window_ms`.
pub fn had_recent_automated_alarm(now_ms: u64, window_ms: u64) -> bool {
    let ts = LAST_AUTOMATED_ALARM_MS.load(Ordering::Acquire);
    ts > 0 && now_ms.saturating_sub(ts) <= window_ms
}

/// Clears the recent automated-alarm timestamp (called on death, loading screen, or protagonist switch).
pub fn clear_automated_alarm() {
    LAST_AUTOMATED_ALARM_MS.store(0, Ordering::Release);
}

/// Small 4-slot lock-free ring recording `(victim_entity_handle, now_ms)` whenever OUR
/// `detour_report_crime` actually suppresses a targeted self-defense crime.
/// `LethalBreach` checks this so we NEVER manufacture synthetic wanted stars for kills
/// (such as gang hideout enemies) that vanilla GTA VI didn't report or we didn't excuse!
const EXCUSED_RING_LEN: usize = 4;
static EXCUSED_VICTIM_HANDLES: [AtomicU32; EXCUSED_RING_LEN] = [
    AtomicU32::new(INVALID_POOL_HANDLE),
    AtomicU32::new(INVALID_POOL_HANDLE),
    AtomicU32::new(INVALID_POOL_HANDLE),
    AtomicU32::new(INVALID_POOL_HANDLE),
];
static EXCUSED_VICTIM_TIMES: [AtomicU64; EXCUSED_RING_LEN] = [
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
];
static EXCUSED_RING_CURSOR: AtomicU32 = AtomicU32::new(0);

fn record_excused_victim(ent_h: u32, now_ms: u64) {
    if ent_h == INVALID_POOL_HANDLE {
        return;
    }
    let idx = (EXCUSED_RING_CURSOR.fetch_add(1, Ordering::Relaxed) as usize) % EXCUSED_RING_LEN;
    EXCUSED_VICTIM_HANDLES[idx].store(ent_h, Ordering::Relaxed);
    EXCUSED_VICTIM_TIMES[idx].store(now_ms, Ordering::Release);
}

/// Returns true if `detour_report_crime` actually excused a targeted self-defense crime
/// against `ent_h` within the last `window_ms` milliseconds.
pub fn was_victim_recently_excused(ent_h: u32, now_ms: u64, window_ms: u64) -> bool {
    if ent_h == INVALID_POOL_HANDLE {
        return false;
    }
    for i in 0..EXCUSED_RING_LEN {
        let ts = EXCUSED_VICTIM_TIMES[i].load(Ordering::Acquire);
        if ts > 0
            && now_ms.saturating_sub(ts) <= window_ms
            && EXCUSED_VICTIM_HANDLES[i].load(Ordering::Relaxed) == ent_h
        {
            return true;
        }
    }
    false
}

/// Lightweight snapshot of self-defense & witness state updated every script tick.
#[derive(Clone, Debug, Default)]
pub struct HookSnapshot {
    /// Generic entity handles (`CCrime+0x118`) of live, non-incapacitated, unprovoked civilian
    /// aggressors against whom non-lethal self-defense is currently excused.
    pub excusable_aggressors: Vec<u32>,
    /// True if at least one active, armed unprovoked aggressor is currently engaging the player
    /// (allows suppressing incidental weapon-discharge / brandishing crimes with `victim == 0x1FFFF`
    /// while defending yourself, as long as the player hasn't recently committed a lethal violation).
    pub active_armed_self_defense: bool,
    /// Generic entity handles of conscious non-gang civilian witnesses within quiet radius
    /// (with clear LOS or within 12 m).
    pub quiet_witness_handles: Vec<u32>,
    /// Generic entity handles of conscious non-gang civilian witnesses within loud gunfire radius.
    pub loud_witness_handles: Vec<u32>,
    /// Generic entity handles of hostile gang / enemy faction peds who must not count as 911 witnesses.
    pub hostile_faction_handles: Vec<u32>,
    /// True if the player's currently equipped weapon has a suppressor/silencer attached.
    pub weapon_silenced: bool,
    /// True if the player is currently holding a firearm (`WEAPON::IS_PED_ARMED(player, 4)`).
    pub player_holding_firearm: bool,
    /// Living patrol officers within 90 m.
    pub nearby_cops_90m: u32,
    /// True if GTA VI's law system currently reports active witnesses on the player.
    pub game_witnesses_active: bool,
    /// True if any law ped is currently aware of the player.
    pub law_aware_of_player: bool,
    /// True if the player currently has 0 wanted stars and no active hold.
    pub player_currently_clean: bool,
    /// Monotonic millisecond timestamp for telemetry stamps.
    pub now_ms: u64,
}

static SNAPSHOT: OnceLock<RwLock<HookSnapshot>> = OnceLock::new();

fn snapshot_lock() -> &'static RwLock<HookSnapshot> {
    SNAPSHOT.get_or_init(|| RwLock::new(HookSnapshot::default()))
}

pub fn publish_snapshot(snap: HookSnapshot) {
    if let Ok(mut guard) = snapshot_lock().write() {
        *guard = snap;
    }
}

// ---- Original trampolines written atomically by `install_detour_into` -----

static ORIG_REPORT_CRIME: AtomicUsize = AtomicUsize::new(0);
static ORIG_CAN_SPAWN_NOW: AtomicUsize = AtomicUsize::new(0);
static ORIG_SPAWN_RESOURCES: AtomicUsize = AtomicUsize::new(0);
static ORIG_TRIGGER_DISPATCH: AtomicUsize = AtomicUsize::new(0);
static ORIG_DT8_SPAWN_ORDER: AtomicUsize = AtomicUsize::new(0);

type FnReportCrime = unsafe extern "win64" fn(*mut c_void, *mut c_void);
type FnCanSpawnNow = unsafe extern "win64" fn(*mut c_void) -> u8;
type FnSpawnResources =
    unsafe extern "win64" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> u32;
type FnTriggerDispatch = unsafe extern "win64" fn(*mut c_void, u64);
type FnDt8SpawnOrder =
    unsafe extern "win64" fn(*mut c_void, *mut c_void, *mut c_void, u32) -> *mut c_void;

/// Which hooks succeeded during `init`.
#[derive(Clone, Copy, Debug, Default)]
pub struct InstalledHooks {
    pub report_crime: bool,
    pub can_spawn_now: bool,
    pub spawn_resources: bool,
    pub trigger_dispatch: bool,
    pub dt8_spawn_order: bool,
}

impl InstalledHooks {
    pub fn dispatch_gates_ready(self) -> bool {
        self.can_spawn_now && self.spawn_resources && self.trigger_dispatch
    }
}

/// Installs all 5 binary-verified detours during `NativeMod::init`.
pub fn install_all(host: &Host) -> Result<InstalledHooks, String> {
    let base = host.title_base();
    let size = host.title_image_size() as usize;
    if base == 0 || size < 0x0600_0000 {
        return Err("title image not mapped".to_owned());
    }

    // Verify `GuidToPed`, `GetPedIntelligence`, lifecycle, and incident/clock read-only helpers up front.
    verify_bytes(host, base, game::RVA_GUID_TO_PED, &game::BYTES_GUID_TO_PED, "GuidToPed")?;
    verify_bytes(
        host,
        base,
        game::RVA_GET_PED_INTELLIGENCE,
        &game::BYTES_GET_PED_INTELLIGENCE,
        "GetPedIntelligence",
    )?;
    verify_bytes(
        host,
        base,
        game::RVA_PED_LIFECYCLE_READER,
        &game::BYTES_PED_LIFECYCLE_READER,
        "GetPedLifecycleState",
    )?;
    verify_bytes(
        host,
        base,
        game::RVA_GET_INCIDENT_BY_ID,
        &game::BYTES_GET_INCIDENT_BY_ID,
        "GetIncidentById",
    )?;
    verify_bytes(
        host,
        base,
        game::RVA_GET_LAW_CLOCK_MS,
        &game::BYTES_GET_LAW_CLOCK_MS,
        "GetLawClockMs",
    )?;
    verify_bytes(
        host,
        base,
        game::RVA_GET_INCIDENT_TRACKER,
        &game::BYTES_GET_INCIDENT_TRACKER,
        "GetIncidentTracker",
    )?;
    verify_bytes(
        host,
        base,
        game::RVA_CCRIME_GET_POSITION,
        &game::BYTES_CCRIME_GET_POSITION,
        "CCrime::GetPosition",
    )?;

    let _ = HOOK_HOST.set(*host);
    let _ = snapshot_lock();

    let mut installed = InstalledHooks::default();

    // SAFETY: all 5 RVAs and prologues are verified whole non-RIP-relative instructions
    // in `game_scarlett_master.exe` 1.0.2.1; trampolines are stored atomically before live jump.
    unsafe {
        installed.report_crime = host.hooks().install_detour_into(
            base + game::RVA_REPORT_CRIME,
            Some(&game::PROLOGUE_REPORT_CRIME),
            detour_report_crime as *const () as usize,
            &ORIG_REPORT_CRIME,
        );
        installed.can_spawn_now = host.hooks().install_detour_into(
            base + game::RVA_INCIDENT_CAN_SPAWN_NOW,
            Some(&game::PROLOGUE_INCIDENT_CAN_SPAWN_NOW),
            detour_can_spawn_now as *const () as usize,
            &ORIG_CAN_SPAWN_NOW,
        );
        installed.spawn_resources = host.hooks().install_detour_into(
            base + game::RVA_DISPATCH_SPAWN_RESOURCES,
            Some(&game::PROLOGUE_DISPATCH_SPAWN_RESOURCES),
            detour_spawn_resources as *const () as usize,
            &ORIG_SPAWN_RESOURCES,
        );
        installed.trigger_dispatch = host.hooks().install_detour_into(
            base + game::RVA_INCIDENT_TRIGGER_DISPATCH,
            Some(&game::PROLOGUE_INCIDENT_TRIGGER_DISPATCH),
            detour_trigger_dispatch as *const () as usize,
            &ORIG_TRIGGER_DISPATCH,
        );
        installed.dt8_spawn_order = host.hooks().install_detour_into(
            base + game::RVA_DT8_SPAWN_ORDER,
            Some(&game::PROLOGUE_DT8_SPAWN_ORDER),
            detour_dt8_spawn_order as *const () as usize,
            &ORIG_DT8_SPAWN_ORDER,
        );
    }

    // Keep `HOOKS_ACTIVE = false` until gameplay has finished loading and faded in!
    HOOKS_ACTIVE.store(false, Ordering::Release);
    DISPATCH_GATE.store(GATE_OPEN, Ordering::Release);

    host.log(
        LogLevel::Info,
        &format!(
            "hooks installed: report_crime={}, can_spawn={}, spawn_res={}, trigger_disp={}, dt8={}",
            installed.report_crime,
            installed.can_spawn_now,
            installed.spawn_resources,
            installed.trigger_dispatch,
            installed.dt8_spawn_order,
        ),
    );

    if !installed.report_crime && !installed.dispatch_gates_ready() {
        return Err("failed to install required law hooks (unsupported game build?)".to_owned());
    }

    Ok(installed)
}

/// Disables and removes all installed detours during `NativeMod::shutdown`.
pub fn uninstall_all(host: &Host) {
    HOOKS_ACTIVE.store(false, Ordering::Release);
    DISPATCH_GATE.store(GATE_OPEN, Ordering::Release);
    let base = host.title_base();
    if base == 0 {
        return;
    }
    // SAFETY: `HOOKS_ACTIVE` is false so any in-flight call immediately passes through.
    unsafe {
        if ORIG_REPORT_CRIME.load(Ordering::Acquire) != 0 {
            host.hooks().remove_detour(base + game::RVA_REPORT_CRIME);
        }
        if ORIG_CAN_SPAWN_NOW.load(Ordering::Acquire) != 0 {
            host.hooks()
                .remove_detour(base + game::RVA_INCIDENT_CAN_SPAWN_NOW);
        }
        if ORIG_SPAWN_RESOURCES.load(Ordering::Acquire) != 0 {
            host.hooks()
                .remove_detour(base + game::RVA_DISPATCH_SPAWN_RESOURCES);
        }
        if ORIG_TRIGGER_DISPATCH.load(Ordering::Acquire) != 0 {
            host.hooks()
                .remove_detour(base + game::RVA_INCIDENT_TRIGGER_DISPATCH);
        }
        if ORIG_DT8_SPAWN_ORDER.load(Ordering::Acquire) != 0 {
            host.hooks().remove_detour(base + game::RVA_DT8_SPAWN_ORDER);
        }
    }
}

fn verify_bytes(host: &Host, base: usize, rva: usize, expected: &[u8], name: &str) -> Result<(), String> {
    let mut actual = vec![0u8; expected.len()];
    if !host.memory().read(base + rva, &mut actual) || actual.as_slice() != expected {
        return Err(format!("{name} bytes at +{rva:#x} do not match GTA VI 1.0.2.1"));
    }
    Ok(())
}

/// Helper: checks whether a `CWantedIncident*` targets the local player.
/// Verified from `0x1451AD2B0` & `0x142F388A4`: `[incident + 0x2A78]` stores a 32-bit
/// **generic entity pool handle** (pool type `3` = `CPed`).
#[inline]
fn incident_is_local_player(host: &Host, incident: *mut c_void) -> bool {
    let inc_addr = incident as usize;
    if inc_addr < 0x1_0000 {
        return false;
    }
    let player_eh = PLAYER_ENTITY_HANDLE.load(Ordering::Acquire);
    if player_eh == INVALID_POOL_HANDLE {
        return false;
    }
    let Some(suspect_eh) = game::mem_read_u32(host, inc_addr + 0x2A78) else {
        return false;
    };
    suspect_eh == player_eh
}

/// Helper: returns true if the dispatch service at `svc` is a law-enforcement service
/// (leaves Fire = 3 and Ambulance = 5 completely untouched!).
#[inline]
fn is_police_dispatch_service(host: &Host, svc: *mut c_void) -> bool {
    let addr = svc as usize;
    if addr < 0x1_0000 {
        return false;
    }
    let Some(dt) = game::mem_read_u32(host, addr + 0x8) else {
        return false;
    };
    // DispatchType enum (verified in vise_game.hpp):
    // 1=PoliceAutomobile, 2=PoliceHelicopter, 3=FireDepartment, 4=SwatAutomobile,
    // 5=AmbulanceDepartment, 6=PoliceRiders, 7=PoliceRoadBlock, 8=SwatHelicopter,
    // 9=PoliceBoat, 10=OnFoot, 11=PoliceDogs, 12=Unknown12, 13=PolicePlane
    !matches!(dt, 0 | 3 | 5)
}

// ---- Detour 1: ReportCrime(CCrime* crime, CPed* witness_or_null) ----------

unsafe extern "win64" fn detour_report_crime(crime: *mut c_void, witness: *mut c_void) {
    let orig = ORIG_REPORT_CRIME.load(Ordering::Acquire);
    if orig == 0 {
        return;
    }

    let should_drop = HOOKS_ACTIVE.load(Ordering::Acquire)
        && catch_unwind(AssertUnwindSafe(|| evaluate_report_crime_drop(crime, witness)))
            .unwrap_or(false);

    if should_drop {
        return;
    }

    // SAFETY: `orig` is the relocated Win64 trampoline for `ReportCrime`.
    let f: FnReportCrime = unsafe { std::mem::transmute(orig) };
    unsafe { f(crime, witness) };
}

fn evaluate_report_crime_drop(crime: *mut c_void, witness: *mut c_void) -> bool {
    let Some(host) = HOOK_HOST.get() else {
        return false;
    };
    let crime_addr = crime as usize;
    if crime_addr < 0x1_0000 {
        return false;
    }
    let player_h = PLAYER_PED_HANDLE.load(Ordering::Acquire);
    if player_h == INVALID_POOL_HANDLE {
        return false;
    }

    // Read suspect ped pool handle (+0x100), crime hash (+0xC0), victim generic handle (+0x118).
    let Some(suspect_h) = game::mem_read_u32(host, crime_addr + 0x100) else {
        return false;
    };
    if suspect_h != player_h {
        // Never suppress crimes committed by NPCs!
        return false;
    }

    // Synchronous crime-scene override during `release_hold()` when the player already fled:
    // anchor `CCrime+0x140` (`m_vCrimePos`) to the saved crime scene and clear immediate-spotted
    // bits (`+0xE0 & 0x40`, `+0x6E & 0x01`) while keeping `+0xE0 & 0x08` so the incident spawns!
    if OVERRIDE_CRIME_ACTIVE.load(Ordering::Acquire) {
        let pos = [
            f32::from_bits(OVERRIDE_CRIME_X.load(Ordering::Relaxed)),
            f32::from_bits(OVERRIDE_CRIME_Y.load(Ordering::Relaxed)),
            f32::from_bits(OVERRIDE_CRIME_Z.load(Ordering::Relaxed)),
        ];
        let _ = game::mem_write_vec3(host, crime_addr + 0x140, pos);
        if let Some(flags) = game::mem_read_u8(host, crime_addr + 0xE0) {
            let _ = game::mem_write_u8(host, crime_addr + 0xE0, flags & !0x40);
        }
        if let Some(spot_b) = game::mem_read_u8(host, crime_addr + 0x6E) {
            let _ = game::mem_write_u8(host, crime_addr + 0x6E, spot_b & !0x01);
        }
        return false;
    }

    let crime_hash = game::mem_read_u32(host, crime_addr + 0xC0).unwrap_or(0);
    let victim_h = game::mem_read_u32(host, crime_addr + 0x118).unwrap_or(INVALID_POOL_HANDLE);
    let has_victim = (victim_h & 0x1_FFFF) != INVALID_POOL_HANDLE;
    let crime_source = game::mem_read_u8(host, crime_addr + 0x15C).unwrap_or(0);
    let report_mode = game::mem_read_u8(host, crime_addr + 0x15D).unwrap_or(0);
    let is_automated_alarm = is_automated_alarm_or_cctv(crime_source, report_mode);

    LAST_CRIME_HASH.store(crime_hash, Ordering::Relaxed);
    LAST_CRIME_SEQ.fetch_add(1, Ordering::Relaxed);

    let Ok(snap) = snapshot_lock().read() else {
        return false;
    };

    if is_automated_alarm {
        LAST_AUTOMATED_ALARM_MS.store(snap.now_ms, Ordering::Release);
        if CFG_DEBUG_LOG.load(Ordering::Relaxed) {
            host.log(
                LogLevel::Info,
                &format!(
                    "alarm/cctv: bypassing zero-witness filter for crime {crime_hash:#010x} (source={crime_source}, mode={report_mode})"
                ),
            );
        }
    }

    let victim_dead_now = has_victim
        && game::resolve_ped_ptr_from_entity_handle(host, victim_h)
            .is_some_and(|ptr| game::is_ped_dead_fast_lockfree(host, ptr));

    // 1. Non-lethal Self-Defense filter
    if CFG_SELF_DEFENSE.load(Ordering::Relaxed) {
        if has_victim {
            if snap.excusable_aggressors.contains(&victim_h) && !victim_dead_now {
                record_excused_victim(victim_h, snap.now_ms);
                COUNT_SUPPRESSED_SELF_DEFENSE.fetch_add(1, Ordering::Relaxed);
                LAST_SELF_DEFENSE_MS.store(snap.now_ms, Ordering::Relaxed);
                if CFG_DEBUG_LOG.load(Ordering::Relaxed) {
                    host.log(
                        LogLevel::Info,
                        &format!(
                            "self-defense: excused targeted crime {crime_hash:#010x} against aggressor {victim_h:#010x}"
                        ),
                    );
                }
                return true;
            }
        } else if snap.active_armed_self_defense && !is_automated_alarm {
            // Victimless crime (e.g., firearm discharge / brandishing / disturbing the peace)
            // while actively defending against a live armed unprovoked aggressor.
            COUNT_SUPPRESSED_SELF_DEFENSE.fetch_add(1, Ordering::Relaxed);
            LAST_SELF_DEFENSE_MS.store(snap.now_ms, Ordering::Relaxed);
            if CFG_DEBUG_LOG.load(Ordering::Relaxed) {
                host.log(
                    LogLevel::Info,
                    &format!(
                        "self-defense: excused incidental weapon crime {crime_hash:#010x} during armed defense"
                    ),
                );
            }
            return true;
        }
    }

    // 2. Witness-Aware / Dead-Witness / Gang-Hideout / Sole-Victim Suppression
    //    (Never suppress automated robbery-site alarms or CCTV reports!)
    if CFG_REQUIRE_WITNESSES.load(Ordering::Relaxed) && !is_automated_alarm {
        // 2a. Dead men tell no tales: never let an already-dead/dying explicit witness report a crime!
        if !witness.is_null() && game::is_ped_dead_fast_lockfree(host, witness as usize) {
            COUNT_SUPPRESSED_NO_WITNESS.fetch_add(1, Ordering::Relaxed);
            LAST_NO_WITNESS_MS.store(snap.now_ms, Ordering::Relaxed);
            if CFG_DEBUG_LOG.load(Ordering::Relaxed) {
                host.log(
                    LogLevel::Info,
                    &format!(
                        "no-witness: dropped crime {crime_hash:#010x} (explicit witness {witness:?} is dead/dying)"
                    ),
                );
            }
            return true;
        }

        // 2b. Synchronous surviving-civilian witness check (handles Focus Mode one-shots where the
        //     victim was the sole witness in the previous 150 ms scan, silenced kills behind walls,
        //     and gang hideouts where only hostile gang members are nearby).
        if snap.player_currently_clean && snap.nearby_cops_90m == 0 && !snap.law_aware_of_player {
            let witness_eh = if witness.is_null() {
                None
            } else {
                game::pool_handles_from_ped_ptr(host, witness as usize).map(|(_, eh)| eh)
            };
            let witness_is_victim = has_victim && witness_eh == Some(victim_h);
            let witness_is_hostile_faction = witness_eh
                .is_some_and(|eh| snap.hostile_faction_handles.contains(&eh));
            let victim_is_hostile_faction = has_victim
                && snap.hostile_faction_handles.contains(&victim_h);

            let witness_pool = if snap.player_holding_firearm && !snap.weapon_silenced {
                &snap.loud_witness_handles
            } else {
                &snap.quiet_witness_handles
            };

            let surviving_witnesses = count_surviving_witnesses(
                witness_pool,
                has_victim.then_some(victim_h),
                victim_dead_now,
                |h| {
                    game::resolve_ped_ptr_from_entity_handle(host, h)
                        .is_some_and(|ptr| game::is_ped_dead_fast_lockfree(host, ptr))
                },
            );

            let witness_not_a_civilian = witness.is_null()
                || witness_is_hostile_faction
                || (witness_is_victim && victim_dead_now);

            if surviving_witnesses == 0
                && witness_not_a_civilian
                && (!snap.game_witnesses_active
                    || victim_dead_now
                    || witness_is_hostile_faction
                    || victim_is_hostile_faction)
            {
                COUNT_SUPPRESSED_NO_WITNESS.fetch_add(1, Ordering::Relaxed);
                LAST_NO_WITNESS_MS.store(snap.now_ms, Ordering::Relaxed);
                if CFG_DEBUG_LOG.load(Ordering::Relaxed) {
                    host.log(
                        LogLevel::Info,
                        &format!(
                            "no-witness: dropped crime {crime_hash:#010x} (victim={victim_h:#010x} dead={victim_dead_now} gang_v={victim_is_hostile_faction} gang_w={witness_is_hostile_faction} silenced={} surviving=0)",
                            snap.weapon_silenced
                        ),
                    );
                }
                return true;
            }
        }
    }

    // Crime passed through! Capture its exact world position (`CCrime+0x140`) & notify tick().
    if let Some(pos) = game::mem_read_vec3(host, crime_addr + 0x140) {
        if pos[0].abs() + pos[1].abs() + pos[2].abs() > 0.01 {
            LAST_CRIME_POS_X.store(pos[0].to_bits(), Ordering::Relaxed);
            LAST_CRIME_POS_Y.store(pos[1].to_bits(), Ordering::Relaxed);
            LAST_CRIME_POS_Z.store(pos[2].to_bits(), Ordering::Relaxed);
            LAST_CRIME_POS_VALID.store(true, Ordering::Release);
        }
    }
    ALLOWED_CRIME_SEQ.fetch_add(1, Ordering::Release);
    false
}

// ---- Detour 2: CWantedIncident::CanSpawnNow -------------------------------

unsafe extern "win64" fn detour_can_spawn_now(incident: *mut c_void) -> u8 {
    let orig = ORIG_CAN_SPAWN_NOW.load(Ordering::Acquire);
    if orig == 0 {
        return 1;
    }

    let block = HOOKS_ACTIVE.load(Ordering::Acquire)
        && CFG_RESPONSE_DELAY.load(Ordering::Relaxed)
        && DISPATCH_GATE.load(Ordering::Acquire) == GATE_HOLDING
        && catch_unwind(AssertUnwindSafe(|| {
            HOOK_HOST
                .get()
                .is_some_and(|h| incident_is_local_player(h, incident))
        }))
        .unwrap_or(false);

    if block {
        return 0;
    }

    let f: FnCanSpawnNow = unsafe { std::mem::transmute(orig) };
    unsafe { f(incident) }
}

// ---- Detour 3: CDispatchService::SpawnNewResourcesForIncident -------------

unsafe extern "win64" fn detour_spawn_resources(
    service: *mut c_void,
    incident: *mut c_void,
    arg3: *mut c_void,
    arg4: *mut c_void,
) -> u32 {
    let orig = ORIG_SPAWN_RESOURCES.load(Ordering::Acquire);
    if orig == 0 {
        return 0;
    }

    let block = HOOKS_ACTIVE.load(Ordering::Acquire)
        && CFG_RESPONSE_DELAY.load(Ordering::Relaxed)
        && DISPATCH_GATE.load(Ordering::Acquire) == GATE_HOLDING
        && catch_unwind(AssertUnwindSafe(|| {
            HOOK_HOST.get().is_some_and(|h| {
                is_police_dispatch_service(h, service) && incident_is_local_player(h, incident)
            })
        }))
        .unwrap_or(false);

    if block {
        return 0;
    }

    let f: FnSpawnResources = unsafe { std::mem::transmute(orig) };
    unsafe { f(service, incident, arg3, arg4) }
}

// ---- Detour 4: Incident_TriggerDispatch (zero-race Armed -> Holding) ------

unsafe extern "win64" fn detour_trigger_dispatch(incident: *mut c_void, arg2: u64) {
    let orig = ORIG_TRIGGER_DISPATCH.load(Ordering::Acquire);
    if orig == 0 {
        return;
    }

    let block = HOOKS_ACTIVE.load(Ordering::Acquire)
        && CFG_RESPONSE_DELAY.load(Ordering::Relaxed)
        && catch_unwind(AssertUnwindSafe(|| {
            let Some(host) = HOOK_HOST.get() else {
                return false;
            };
            if !incident_is_local_player(host, incident) {
                return false;
            }
            let state = DISPATCH_GATE.load(Ordering::Acquire);
            if state == GATE_ARMED {
                // Zero-race transition Armed -> Holding right on the synchronous dispatch call!
                if DISPATCH_GATE
                    .compare_exchange(GATE_ARMED, GATE_HOLDING, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
                {
                    CAPTURED_INCIDENT_PTR.store(incident as usize, Ordering::Release);
                    DISPATCH_TRIGGERED_BY_HOOK.store(true, Ordering::Release);
                }
                true
            } else if state == GATE_HOLDING {
                CAPTURED_INCIDENT_PTR.store(incident as usize, Ordering::Release);
                true
            } else {
                false
            }
        }))
        .unwrap_or(false);

    if block {
        return;
    }

    let f: FnTriggerDispatch = unsafe { std::mem::transmute(orig) };
    unsafe { f(incident, arg2) };
}

// ---- Detour 5: DT2/DT8 Existing-Order Spawner -----------------------------

unsafe extern "win64" fn detour_dt8_spawn_order(
    incident: *mut c_void,
    suspect: *mut c_void,
    service: *mut c_void,
    arg4: u32,
) -> *mut c_void {
    let orig = ORIG_DT8_SPAWN_ORDER.load(Ordering::Acquire);
    if orig == 0 {
        return std::ptr::null_mut();
    }

    let block = HOOKS_ACTIVE.load(Ordering::Acquire)
        && CFG_RESPONSE_DELAY.load(Ordering::Relaxed)
        && DISPATCH_GATE.load(Ordering::Acquire) == GATE_HOLDING
        && catch_unwind(AssertUnwindSafe(|| {
            HOOK_HOST.get().is_some_and(|h| {
                is_police_dispatch_service(h, service) && incident_is_local_player(h, incident)
            })
        }))
        .unwrap_or(false);

    if block {
        return std::ptr::null_mut();
    }

    let f: FnDt8SpawnOrder = unsafe { std::mem::transmute(orig) };
    unsafe { f(incident, suspect, service, arg4) }
}

/// Counts still-alive civilian witnesses from `handles`, excluding the just-killed victim
/// and any ped whose lock-free lifecycle state already flipped dead/dying since the last tick.
fn count_surviving_witnesses<F>(
    handles: &[u32],
    victim_h: Option<u32>,
    victim_dead_now: bool,
    mut is_dead: F,
) -> usize
where
    F: FnMut(u32) -> bool,
{
    handles
        .iter()
        .filter(|&&h| {
            if victim_dead_now && victim_h == Some(h) {
                return false;
            }
            !is_dead(h)
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sole_victim_killed_in_focus_mode_leaves_zero_surviving_witnesses() {
        let victim = 0x0046_0012;
        let bystander = 0x0046_0099;

        // Only the victim was in range before the Focus Mode headshot: 0 survivors!
        assert_eq!(
            count_surviving_witnesses(&[victim], Some(victim), true, |_| false),
            0
        );
        // Same victim, still alive (non-fatal shot): still counts as a living witness!
        assert_eq!(
            count_surviving_witnesses(&[victim], Some(victim), false, |_| false),
            1
        );
        // Victim + living bystander: 1 surviving witness!
        assert_eq!(
            count_surviving_witnesses(&[victim, bystander], Some(victim), true, |_| false),
            1
        );
        // Victim + bystander who also just died before tick() refreshed: 0 survivors!
        assert_eq!(
            count_surviving_witnesses(&[victim, bystander], Some(victim), true, |h| h == bystander),
            0
        );
    }

    #[test]
    fn excused_victim_ring_tracks_recent_window_only() {
        let h1 = 0x0046_0123;
        let h2 = 0x0046_0456;
        record_excused_victim(h1, 10_000);
        assert!(was_victim_recently_excused(h1, 11_500, 2_500));
        assert!(!was_victim_recently_excused(h1, 13_000, 2_500));
        assert!(!was_victim_recently_excused(h2, 11_500, 2_500));
    }

    #[test]
    fn electronic_robbery_alarms_and_cctv_are_recognized() {
        // Primary robbery-site alarm (+0x15C == 9)
        assert!(is_automated_alarm_or_cctv(9, 0));
        // Security CCTV sighting (+0x15D == 2), blind robbery alarm (4), alarm + CCTV (5)
        assert!(is_automated_alarm_or_cctv(0, 2));
        assert!(is_automated_alarm_or_cctv(0, 4));
        assert!(is_automated_alarm_or_cctv(0, 5));
        // Normal ambient / witnessless script crimes (0, 0) or (0, 3) must NOT be exempt!
        assert!(!is_automated_alarm_or_cctv(0, 0));
        assert!(!is_automated_alarm_or_cctv(0, 3));
        assert!(!is_automated_alarm_or_cctv(2, 0));
    }
}
