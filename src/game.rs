//! Binary-verified GTA VI 1.0.2.1 (`game_scarlett_master.exe`, PE timestamp `1794606036`)
//! RVAs, prologue signatures, native hashes, typed wrappers, and guarded pool/ECS helpers.

use pengvin_mod::Host;

/// 16-byte GTA VI script entity/ped handle (`scrGuid`).
pub type Guid = [u64; 2];

pub const INVALID_GUID: Guid = [0, 0];

/// Sentinel for an invalid 32-bit pool handle in RAGE9.
pub const INVALID_POOL_HANDLE: u32 = 0x1_FFFF;

/// `joaat32("LAW")` and `joaat32("COP")` relationship group hashes.
pub const REL_GROUP_LAW: u32 = 0x11CA_4541;
pub const REL_GROUP_COP: u32 = 0xA49E_591C;

/// `joaat32("WEAPON_UNARMED")`.
pub const WEAPON_UNARMED: u32 = 0xA271_9263;

/// Expected build timestamp of Xbox Series GTA VI 1.0.2.1 (`game_scarlett_master.exe`).
pub const EXPECTED_TITLE_TIMESTAMP: u32 = 1_794_606_036;

// ---- Verified Engine RVAs (build 1.0.2.1) ---------------------------------

/// `CPed` pool global pointer (`game+0x0ABB6918`).
pub const RVA_PED_POOL: usize = 0x0ABB_6918;

/// Local player `CPed*` global pointer (`game+0x0AB56E38`, verified in `PLAYER_PED_ID`).
pub const RVA_PLAYER_PED: usize = 0x0AB5_6E38;

/// `CLawManager` / law ECS global pointer (`game+0x0AB56E30`).
pub const RVA_LAW_MANAGER: usize = 0x0AB5_6E30;

/// Strictly read-only `scrGuid* -> CPed*` lookup (`0x14526E340`, used by `PED::_IS_PED_A_COP`).
/// Unlike `S_ENTITY_TO_GUID(r8d=2)`, this NEVER allocates script extensions or mutates script ownership.
pub const RVA_GUID_TO_PED: usize = 0x0526_E340;
pub const BYTES_GUID_TO_PED: [u8; 13] = [
    0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x86, 0x8F, 0x1C, 0xFB, 0x48, 0x85, 0xC0,
];

/// `CPedIntelligence` ECS lookup tables (`0x144DA10F0`).
/// `GET_CURRENT_TARGET_FOR_PED` and `GET_MELEE_TARGET_FOR_PED` dereference the result of
/// `0x144DA10F0` WITHOUT a null check in GTA VI 1.0.2.1 (causing SIGSEGV while holding the
/// global script lock `0x14AAD44E0` on peds lacking `CPedIntelligence`). We check this
/// read-only before calling either native so they can NEVER fault!
pub const RVA_ECS_STRIDE: usize = 0x0ABB_EECC;
pub const RVA_ECS_INDEX_TABLE: usize = 0x0ABB_EED8;
pub const RVA_ECS_COMPONENT_STORES: usize = 0x0ABB_EEE8;
pub const RVA_GET_PED_INTELLIGENCE: usize = 0x04DA_10F0;
pub const BYTES_GET_PED_INTELLIGENCE: [u8; 37] = [
    0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D, 0x00, 0x00, 0x06, 0x00, 0x75, 0x3A, 0x81,
    0xE1, 0xFF, 0xFF, 0x01, 0x00, 0x0F, 0xAF, 0x0D, 0xC1, 0xDD, 0xE1, 0x05, 0x48, 0x8B, 0x05,
    0xC6, 0xDD, 0xE1, 0x05, 0x83, 0xC1, 0x46,
];

/// Global pointer to per-ECS-slot ped lifecycle state byte table (`game+0x07C331D8`).
/// States `5` and `6` indicate dead/dying (verified in `0x144e23920 -> 0x144e23950`).
/// Allows 100% lock-free, call-free dead checks inside arbitrary-thread detours!
pub const RVA_PED_LIFECYCLE_STATE_TABLE: usize = 0x07C3_31D8;
pub const RVA_PED_LIFECYCLE_READER: usize = 0x04E2_3950;
pub const BYTES_PED_LIFECYCLE_READER: [u8; 25] = [
    0x81, 0xE1, 0xFF, 0xFF, 0x01, 0x00, 0x81, 0xF9, 0xFF, 0xFF, 0x01, 0x00, 0x74, 0x0C, 0x48,
    0x8B, 0x05, 0x73, 0xF8, 0xE0, 0x02, 0x0F, 0xB6, 0x04, 0x08,
];

/// `CIncident` pool global pointer (`game+0x0A02CEB8`, verified via `GetIncidentById` at `0x141397390`).
pub const RVA_INCIDENT_POOL: usize = 0x0A02_CEB8;
pub const RVA_GET_INCIDENT_BY_ID: usize = 0x0139_7390;
pub const BYTES_GET_INCIDENT_BY_ID: [u8; 22] = [
    0x56, 0x57, 0x48, 0x8B, 0x15, 0x1F, 0x5B, 0xC9, 0x08, 0x44, 0x8B, 0x42, 0x0C, 0x45, 0x85,
    0xC0, 0x7E, 0x3C, 0x4C, 0x8B, 0x0A, 0x45,
];

/// Law clock in milliseconds (`game+0x0A955174`, verified via `GetLawClockMs` at `0x144FD53C0`).
pub const RVA_LAW_CLOCK_MS: usize = 0x0A95_5174;
pub const RVA_GET_LAW_CLOCK_MS: usize = 0x04FD_53C0;
pub const BYTES_GET_LAW_CLOCK_MS: [u8; 7] = [0x8B, 0x05, 0xAE, 0xFD, 0x97, 0x05, 0xC3];

/// `CWantedIncident` suspect-sighting tracker pool (`game+0x0A943CE0`, verified via `vtable[0x178]` at `0x141637720`).
pub const RVA_TRACKER_POOL: usize = 0x0A94_3CE0;
pub const RVA_GET_INCIDENT_TRACKER: usize = 0x0163_7720;
pub const BYTES_GET_INCIDENT_TRACKER: [u8; 27] = [
    0x8B, 0x91, 0x18, 0xAC, 0x00, 0x00, 0x48, 0x81, 0xFA, 0xFF, 0xFF, 0x01, 0x00, 0x74, 0x38,
    0x48, 0x8B, 0x0D, 0xAA, 0xC5, 0x30, 0x09, 0x89, 0xD0, 0x25, 0xFF, 0xFF,
];

/// `CCrime::GetPosition` (`vtable[0x20]` at `0x1410A9E50`: `vmovaps 0x140(%rcx), %xmm0`).
pub const RVA_CCRIME_GET_POSITION: usize = 0x010A_9E50;
pub const BYTES_CCRIME_GET_POSITION: [u8; 16] = [
    0xC5, 0xF8, 0x28, 0x81, 0x40, 0x01, 0x00, 0x00, 0x48, 0x89, 0xD0, 0xC5, 0xF8, 0x29, 0x02,
    0xC3,
];

/// ECS helpers used by `LAW::REPORT_CRIME` (`0x143E99C4F..0x143E99CE7`) to attach `CPedECS_C4A`
/// to an NPC so `TASK::TASK_ARREST_PED` accepts them as a valid suspect.
pub const RVA_PED_HAS_LAW_ECS_C4A: usize = 0x04FD_55E0;
pub const RVA_PED_HAS_LAW_ECS_C40: usize = 0x050E_A240;
pub const RVA_PED_HAS_LAW_ECS_ALT: usize = 0x052C_BAD0;
pub const RVA_LAW_MGR_INIT_PED_A: usize = 0x05D0_E400;
pub const RVA_LAW_MGR_INIT_PED_B: usize = 0x05DC_3530;
pub const RVA_PED_ATTACH_ECS_COMPONENT: usize = 0x0174_2AA0;
pub const ECS_HASH_LAW_COMPONENT: u32 = 0xB94F_C338;

// ---- Hook Sites & Exact Verified Prologues (all pure non-RIP-relative pushes/sub) ----

/// Central crime-reporting gateway: `void ReportCrime(CCrime* crime, CPed* witness_or_null)`.
/// `CCrime`: `+0xC0` = crime hash (`u32`), `+0x100` = suspect ped pool handle (`u32`),
/// `+0x118` = victim generic entity pool handle (`u32`, `0x1FFFF` if none).
pub const RVA_REPORT_CRIME: usize = 0x01DD_72B0;
pub const PROLOGUE_REPORT_CRIME: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30];

/// `bool CWantedIncident::CanSpawnNow(CWantedIncident* incident)`.
/// `[incident + 0x2A78]` = suspect generic entity pool handle (`u32`, type `3` = `CPed`).
pub const RVA_INCIDENT_CAN_SPAWN_NOW: usize = 0x02F4_82D0;
pub const PROLOGUE_INCIDENT_CAN_SPAWN_NOW: [u8; 6] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x38];

/// `u32 CDispatchService::SpawnNewResourcesForIncident(CDispatchService* svc, CIncident* inc, ...)`.
/// `[svc + 0x8]` = `DispatchType` (`0..13`; Fire=3, Ambulance=5), `[inc + 0x2B58]` = type (`1` = Wanted),
/// `[inc + 0x2A78]` = suspect generic entity pool handle (`u32`, type `3` = `CPed`).
pub const RVA_DISPATCH_SPAWN_RESOURCES: usize = 0x02F3_87F0;
pub const PROLOGUE_DISPATCH_SPAWN_RESOURCES: [u8; 12] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53,
];

/// `void Incident_TriggerDispatch(CWantedIncident* incident, uint64_t arg2)`.
/// Synchronous immediate-dispatch trigger (also tail-called by `LAW::_IMMEDIATELY_REPORT_INCIDENT`).
pub const RVA_INCIDENT_TRIGGER_DISPATCH: usize = 0x05BB_9D70;
pub const PROLOGUE_INCIDENT_TRIGGER_DISPATCH: [u8; 11] = [
    0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x50,
];

/// `void* DT2_DT8_SpawnForExistingOrder(CWantedIncident* inc, CPed* suspect, CDispatchService* svc, u32 arg4)`.
/// Existing-order resource spawner for DT2 (PoliceHelicopter) and DT8 (SwatHelicopter / cruiser).
pub const RVA_DT8_SPAWN_ORDER: usize = 0x02F4_FF70;
pub const PROLOGUE_DT8_SPAWN_ORDER: [u8; 12] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53,
];

// ---- Verified 64-bit Native Hashes (build 1.0.2.1) ------------------------

pub mod hash {
    // Player & Wanted
    pub const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
    pub const GET_PLAYER_WANTED_LEVEL: u64 = 0xF674_0262_543A_CD06;
    pub const SET_PLAYER_WANTED_LEVEL: u64 = 0x88C9_7E5E_37D8_2C5F;
    pub const CLEAR_PLAYER_WANTED_LEVEL: u64 = 0x6D73_8559_B1B4_6693;
    pub const IS_PLAYER_FREE_AIMING: u64 = 0xB41E_3162_6C90_6982;
    pub const GET_ENTITY_PLAYER_IS_FREE_AIMING_AT: u64 = 0xF47C_F152_597E_83EE;

    // Law
    pub const ARE_WITNESSES_ACTIVE: u64 = 0xD779_0B74_961E_7E88;
    pub const _ARE_ANY_LAW_PEDS_AWARE_OF_PED: u64 = 0xCCDE_4ED7_62A3_65A5;
    pub const _GET_WANTED_INCIDENT_FOR_PED: u64 = 0xC608_3B9E_AAA4_6238;
    pub const _GET_WANTED_LAW_INCIDENT_POSITION: u64 = 0x0AD1_7D3F_EACC_4526;
    pub const _GET_EVASION_STATE_FOR_PED: u64 = 0x336F_F3B1_61B9_577A;
    pub const _IMMEDIATELY_REPORT_INCIDENT: u64 = 0x0755_70F6_E288_FDC5;
    pub const _SET_INCIDENT_LAST_SEEN_COORDS: u64 = 0xF851_225D_B284_6A9D;
    pub const _SET_ALL_POLICE_IGNORE_PED: u64 = 0xCC94_A82A_0388_4C23;
    pub const _SET_CAN_LAW_ARREST_PED: u64 = 0x3F4D_07D3_293F_5738;
    pub const _GET_JURISDICTION_AT_COORDS: u64 = 0x5941_9E5A_4F51_29FB;
    pub const _ABSOLVE_PED_FROM_WITNESSES: u64 = 0x18C6_0475_1D80_CE34;
    pub const _SUPPRESS_WITNESS_REPORTS_FOR_PED: u64 = 0x6966_9A8B_7D0E_E1ED;

    // Entity
    pub const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
    pub const IS_ENTITY_A_PED: u64 = 0xD225_B15A_307E_896E;
    pub const HAS_COLLISION_LOADED_AROUND_ENTITY: u64 = 0xAD46_30A3_414E_9FF6;
    pub const HAS_ENTITY_CLEAR_LOS_TO_ENTITY: u64 = 0xD2DC_5E53_0320_0848;
    pub const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
    pub const IS_ENTITY_DEAD: u64 = 0x18AF_B445_82A4_E077;
    pub const GET_ENTITY_HEALTH: u64 = 0x158C_3F08_7DC9_7878;
    pub const GET_LAST_ENTITY_TO_DAMAGE_ENTITY: u64 = 0x8F9A_3934_34BD_93EF;
    pub const HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY: u64 = 0xEEBC_5379_8491_8413;
    pub const CLEAR_ENTITY_LAST_DAMAGE_ENTITY: u64 = 0xB231_02F0_44E6_5382;

    // Ped (note: NEVER call IS_PED_DEAD_OR_DYING — known to hang GTA VI 1.0.2.1 on tick scans!)
    pub const GET_PED_NEARBY_PEDS: u64 = 0x8173_B594_DC07_0A03;
    pub const IS_PED_A_PLAYER: u64 = 0x7393_4974_EDAC_B3CB;
    pub const _IS_PED_A_COP: u64 = 0xCC53_2654_BF7A_E433;
    pub const IS_PED_INCAPACITATED: u64 = 0x2BFD_D4D2_0167_4F42;
    pub const IS_PED_IN_COMBAT: u64 = 0x9959_D871_B7A6_0E03;
    pub const IS_PED_IN_MELEE_COMBAT: u64 = 0xE152_AEA6_B1DF_64D3;
    pub const IS_PED_SHOOTING: u64 = 0x32F8_0E5E_CB9E_97D7;
    pub const IS_PED_JACKING: u64 = 0xE204_9E25_B51B_006E;
    pub const GET_JACK_TARGET: u64 = 0x6042_CBD2_AB79_5862;
    pub const GET_CURRENT_TARGET_FOR_PED: u64 = 0x6BFF_5F4A_3299_015D;
    pub const GET_MELEE_TARGET_FOR_PED: u64 = 0xED68_02C6_E75C_1611;
    pub const GET_PED_LAST_DAMAGE_BONE: u64 = 0x4261_5B63_28A6_9F09;
    pub const GET_PED_RELATIONSHIP_GROUP_HASH: u64 = 0x9D26_A0FB_8242_2FB7;
    pub const GET_RELATIONSHIP_BETWEEN_PEDS: u64 = 0xF150_8EDE_145A_52C5;
    pub const _IS_RELATIONSHIP_GROUP_AFFECTING_WANTED_LEVEL: u64 = 0xC736_5979_F245_3563;

    // Weapon
    pub const GET_SELECTED_PED_WEAPON: u64 = 0xA8FE_D254_7BDA_3A0F;
    pub const IS_PED_ARMED: u64 = 0xF5C1_568E_3496_F097;
    pub const _IS_PED_CURRENT_WEAPON_SILENCED: u64 = 0x272E_FAD1_4226_3DCA;

    // Task
    pub const TASK_ARREST_PED: u64 = 0xE87A_8D4E_0C46_5875;
    pub const IS_PED_CUFFED: u64 = 0x436E_F97A_8B1A_A64C;
    pub const _IS_PED_ARRESTING_ANY_PED: u64 = 0x2AD2_42DA_5633_87A9;

    // Loading / Camera / World / Time / Path / Interior
    pub const GET_IS_LOADING_SCREEN_ACTIVE: u64 = 0x6F9A_64F3_8E2B_40A7;
    pub const IS_LOAD_SCENE_ACTIVE: u64 = 0x3888_A0D5_30BA_20AF;
    pub const IS_SCREEN_FADED_IN: u64 = 0x0430_B50D_C806_5BD9;
    pub const GET_GAME_TIMER: u64 = 0xDEFC_528D_B7C4_73AB;
    pub const GET_INTERIOR_FROM_ENTITY: u64 = 0xA89B_909E_4BE8_9767;
    pub const GET_CLOSEST_VEHICLE_NODE_WITH_HEADING: u64 = 0x34DB_CCAB_DC30_02B3;
}

// ---- Guarded memory helpers -----------------------------------------------

#[inline]
pub fn mem_read<const N: usize>(host: &Host, addr: usize) -> Option<[u8; N]> {
    if addr < 0x1_0000 {
        return None;
    }
    let mut buf = [0u8; N];
    host.memory().read(addr, &mut buf).then_some(buf)
}

#[inline]
pub fn mem_read_u8(host: &Host, addr: usize) -> Option<u8> {
    mem_read::<1>(host, addr).map(|b| b[0])
}

#[inline]
pub fn mem_read_u32(host: &Host, addr: usize) -> Option<u32> {
    mem_read::<4>(host, addr).map(u32::from_le_bytes)
}

#[inline]
pub fn mem_read_u64(host: &Host, addr: usize) -> Option<u64> {
    mem_read::<8>(host, addr).map(u64::from_le_bytes)
}

#[inline]
pub fn mem_write_u8(host: &Host, addr: usize, val: u8) -> bool {
    if addr < 0x1_0000 {
        return false;
    }
    // SAFETY: caller only writes verified bitfields in live title structures.
    unsafe { host.memory().write(addr, &[val]) }
}

#[inline]
pub fn mem_write_u32(host: &Host, addr: usize, val: u32) -> bool {
    if addr < 0x1_0000 {
        return false;
    }
    // SAFETY: caller only writes verified fields in live title structures.
    unsafe { host.memory().write(addr, &val.to_le_bytes()) }
}

#[inline]
pub fn mem_write_f32(host: &Host, addr: usize, val: f32) -> bool {
    mem_write_u32(host, addr, val.to_bits())
}

#[inline]
pub fn mem_read_vec3(host: &Host, addr: usize) -> Option<[f32; 3]> {
    let raw = mem_read::<12>(host, addr)?;
    let x = f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
    let y = f32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
    let z = f32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]);
    (x.is_finite() && y.is_finite() && z.is_finite()).then_some([x, y, z])
}

#[inline]
pub fn mem_write_vec3(host: &Host, addr: usize, v: [f32; 3]) -> bool {
    if addr < 0x1_0000 || !v[0].is_finite() || !v[1].is_finite() || !v[2].is_finite() {
        return false;
    }
    let mut buf = [0u8; 12];
    buf[0..4].copy_from_slice(&v[0].to_le_bytes());
    buf[4..8].copy_from_slice(&v[1].to_le_bytes());
    buf[8..12].copy_from_slice(&v[2].to_le_bytes());
    // SAFETY: caller only writes verified Vec3/Vec3V fields (preserving trailing w padding).
    unsafe { host.memory().write(addr, &buf) }
}

// ---- Pool Handle Encoding (100% verified from 0x141DD72B0 & 0x143C1B94F) --

/// Encodes a ped-pool `(slot, meta)` into the 32-bit ped-only pool handle stored at
/// `CCrime+0x100`.
#[inline]
pub const fn encode_ped_pool_handle(slot: u32, meta: u32) -> u32 {
    (meta & 0x07FE_0000) | (slot & 0x1_FFFF)
}

/// Encodes a `CPed` `(slot, meta)` into the 32-bit generic entity pool handle stored at
/// `CCrime+0x118` and `CWantedIncident+0x2A78` (pool type `3` = `CPed`).
#[inline]
pub const fn encode_ped_entity_handle(slot: u32, meta: u32) -> u32 {
    ((meta << 5) & 0xFFC0_0000) | (3u32 << 17) | (slot & 0x1_FFFF)
}

/// A live nearby `CPed` entry discovered via `PED::GET_PED_NEARBY_PEDS`.
#[derive(Clone, Copy, Debug)]
pub struct PoolPed {
    pub ptr: usize,
    /// Generic entity handle (matches `CCrime+0x118` & `CWantedIncident+0x2A78`).
    pub entity_handle: u32,
    /// 16-byte `scrGuid` for invoking script natives.
    pub guid: Guid,
}

/// Strictly read-only `scrGuid -> CPed*` lookup via `RVA_GUID_TO_PED` (`0x0526E340`).
/// Never allocates script GUIDs or modifies script ownership.
pub fn guid_to_ped_ptr(host: &Host, guid: Guid) -> Option<usize> {
    if (guid[0] | guid[1]) == 0 {
        return None;
    }
    let base = host.title_base();
    if base == 0 {
        return None;
    }
    #[repr(align(16))]
    struct AlignedGuid([u64; 2]);
    let g = AlignedGuid(guid);
    let args = [(&raw const g.0) as u64];
    // SAFETY: `RVA_GUID_TO_PED` bytes verified in `init`; signal-guarded by PengVIn.
    let ptr = unsafe { host.memory().call_win64(base + RVA_GUID_TO_PED, &args) }.ok()? as usize;
    (ptr >= 0x1_0000).then_some(ptr)
}

/// Computes `(ped_handle, entity_handle)` for a live `CPed*` using 100% pure read-only pool arithmetic.
pub fn pool_handles_from_ped_ptr(host: &Host, ped_ptr: usize) -> Option<(u32, u32)> {
    if ped_ptr < 0x1_0000 {
        return None;
    }
    let base = host.title_base();
    if base == 0 {
        return None;
    }
    let pool = mem_read_u64(host, base + RVA_PED_POOL)? as usize;
    let storage = mem_read_u64(host, pool)? as usize;
    let stride = mem_read_u32(host, pool + 8)? as usize;
    let cap = mem_read_u32(host, pool + 12)?;
    let slots = mem_read_u64(host, pool + 0x28)? as usize;
    let mask = mem_read_u32(host, pool + 0x30)?;
    if storage < 0x1_0000 || slots < 0x1_0000 || !(0x40..=0x4000).contains(&stride) || cap == 0 || mask == 0 {
        return None;
    }
    let offset = ped_ptr.checked_sub(storage)?;
    if offset % stride != 0 {
        return None;
    }
    let slot = u32::try_from(offset / stride).ok()?;
    if slot >= cap {
        return None;
    }
    let meta = mem_read_u32(host, slots + (slot as usize) * 4)?;
    if meta & mask != mask {
        return None;
    }
    Some((
        encode_ped_pool_handle(slot, meta),
        encode_ped_entity_handle(slot, meta),
    ))
}

/// Reads the local player's `(CPed*, ped_handle, entity_handle)` purely from memory (zero `call_win64`).
pub fn local_player_pool_info(host: &Host) -> Option<(usize, u32, u32)> {
    let base = host.title_base();
    if base == 0 {
        return None;
    }
    let ptr = mem_read_u64(host, base + RVA_PLAYER_PED)? as usize;
    let (ph, eh) = pool_handles_from_ped_ptr(host, ptr)?;
    Some((ptr, ph, eh))
}

/// Pure lock-free, call-free check mirroring `0x144DA10F0` (`GetPedIntelligenceComponent`).
/// Returns `true` iff `ped_ptr` currently has a non-null `CPedIntelligence` ECS component,
/// making `GET_CURRENT_TARGET_FOR_PED` and `GET_MELEE_TARGET_FOR_PED` 100% crash-free.
pub fn ped_has_intelligence(host: &Host, ped_ptr: usize) -> bool {
    let base = host.title_base();
    if base == 0 || ped_ptr < 0x1_0000 {
        return false;
    }
    let Some(ecs_id) = mem_read_u32(host, ped_ptr + 0x9C) else {
        return false;
    };
    if (ecs_id & 0x003E_0000) != 0x0006_0000 {
        return false;
    }
    let slot = ecs_id & 0x1_FFFF;
    if slot == INVALID_POOL_HANDLE {
        return false;
    }
    let Some(stride) = mem_read_u32(host, base + RVA_ECS_STRIDE) else {
        return false;
    };
    let Some(table) = mem_read_u64(host, base + RVA_ECS_INDEX_TABLE).map(|v| v as usize) else {
        return false;
    };
    if table < 0x1_0000 || stride == 0 || stride > 4096 {
        return false;
    }
    let Some(entry_idx) = slot.checked_mul(stride).and_then(|v| v.checked_add(0x46)) else {
        return false;
    };
    let Some(raw) = mem_read::<2>(host, table + (entry_idx as usize) * 2) else {
        return false;
    };
    let comp_idx = u16::from_le_bytes(raw);
    if comp_idx == 0xFFFF {
        return false;
    }
    let Some(stores) = mem_read_u64(host, base + RVA_ECS_COMPONENT_STORES).map(|v| v as usize)
    else {
        return false;
    };
    if stores < 0x1_0000 {
        return false;
    }
    let Some(comp_base) = mem_read_u64(host, stores + 0x460).map(|v| v as usize) else {
        return false;
    };
    comp_base >= 0x1_0000
}

/// Pure lock-free, call-free dead/dying check safe to run from ANY hook thread.
/// Mirrors `0x144e23920 -> 0x144e23950`: reads lifecycle state byte at `table[ecs_id & 0x1FFFF]`;
/// states `5` and `6` indicate dead or dying.
#[inline]
pub fn is_ped_dead_fast_lockfree(host: &Host, ped_ptr: usize) -> bool {
    let base = host.title_base();
    if base == 0 || ped_ptr < 0x1_0000 {
        return false;
    }
    let Some(ecs_id) = mem_read_u32(host, ped_ptr + 0x9C) else {
        return false;
    };
    let slot = (ecs_id & 0x1_FFFF) as usize;
    if slot == INVALID_POOL_HANDLE as usize {
        return false;
    }
    let Some(table) = mem_read_u64(host, base + RVA_PED_LIFECYCLE_STATE_TABLE).map(|v| v as usize)
    else {
        return false;
    };
    if table < 0x1_0000 {
        return false;
    }
    mem_read_u8(host, table + slot).is_some_and(|st| st == 5 || st == 6)
}

/// Ensures an NPC has the Law ECS component (`CPedECS_C4A`, hash `0xB94FC338`) attached so
/// `TASK::TASK_ARREST_PED` accepts them as a valid suspect (mirrors `LAW::REPORT_CRIME` at `0x143E99C4F`).
///
/// Must be called on the title script thread (`tick`).
pub fn ensure_ped_has_law_component(host: &Host, ped_ptr: usize) -> bool {
    let base = host.title_base();
    if base == 0 || ped_ptr < 0x1_0000 {
        return false;
    }
    let Some(mut ecs_id) = mem_read_u32(host, ped_ptr + 0x9C) else {
        return false;
    };

    // SAFETY: all targets verified in `game_scarlett_master.exe` 1.0.2.1; every call is signal-guarded.
    unsafe {
        let has_c4a = host
            .memory()
            .call_win64(base + RVA_PED_HAS_LAW_ECS_C4A, &[u64::from(ecs_id)])
            .is_ok_and(|r| (r & 0xFF) != 0);

        if !has_c4a {
            let law_mgr = mem_read_u64(host, base + RVA_LAW_MANAGER).unwrap_or(0) as usize;
            if law_mgr >= 0x1_0000 {
                if let Ok(comp) = host
                    .memory()
                    .call_win64(base + RVA_LAW_MGR_INIT_PED_A, &[law_mgr as u64, ped_ptr as u64])
                {
                    let comp = comp as usize;
                    if comp >= 0x1_0000 {
                        if let Some(b) = mem_read_u8(host, comp + 0xCC64) {
                            mem_write_u8(host, comp + 0xCC64, b | 0x02);
                        }
                    }
                }
            }
            ecs_id = mem_read_u32(host, ped_ptr + 0x9C).unwrap_or(ecs_id);
            let has_alt = host
                .memory()
                .call_win64(base + RVA_PED_HAS_LAW_ECS_ALT, &[u64::from(ecs_id)])
                .is_ok_and(|r| (r & 0xFF) != 0);
            if !has_alt {
                let mut hash_val: u32 = ECS_HASH_LAW_COMPONENT;
                let _ = host.memory().call_win64(
                    base + RVA_PED_ATTACH_ECS_COMPONENT,
                    &[ped_ptr as u64, (&raw mut hash_val) as u64, 0],
                );
                ecs_id = mem_read_u32(host, ped_ptr + 0x9C).unwrap_or(ecs_id);
            }
        }

        let has_c40 = host
            .memory()
            .call_win64(base + RVA_PED_HAS_LAW_ECS_C40, &[u64::from(ecs_id)])
            .is_ok_and(|r| (r & 0xFF) != 0);
        if !has_c40 {
            let law_mgr = mem_read_u64(host, base + RVA_LAW_MANAGER).unwrap_or(0) as usize;
            if law_mgr >= 0x1_0000 {
                let _ = host
                    .memory()
                    .call_win64(base + RVA_LAW_MGR_INIT_PED_B, &[law_mgr as u64, ped_ptr as u64]);
            }
        }

        host.memory()
            .call_win64(base + RVA_PED_HAS_LAW_ECS_C4A, &[u64::from(ecs_id)])
            .is_ok_and(|r| (r & 0xFF) != 0)
    }
}

/// Enumerates live nearby peds safely via `PED::GET_PED_NEARBY_PEDS` (the same managed-array
/// pattern used by Kerosene and villain-wear), then resolves each live ped's read-only `CPed*`
/// and RAGE9 pool handles. Never mutates script ownership or touches uninitialized pool slots!
pub fn scan_nearby_peds(host: &Host, player: Guid, max_peds: usize) -> Vec<PoolPed> {
    let mut out = Vec::with_capacity(max_peds.min(128));
    #[repr(align(16))]
    struct AlignedBuf([u64; 8]);
    let mut buf = AlignedBuf([0u64; 8]);

    // SAFETY: 4 cells (Ped [2], Any* out [1], i32 ignoreType=-1 [1]) verified at 0x04BCB640.
    unsafe {
        host.natives().call_void(
            hash::GET_PED_NEARBY_PEDS,
            &[player[0], player[1], (&raw mut buf.0) as u64, 0xFFFF_FFFF],
        );
    }

    // SAFETY: `buf` is local; the title wrote the managed array pointer to `buf.0[0]`.
    let arr = unsafe { std::ptr::read_volatile(buf.0.as_ptr()) } as usize;
    if arr < 0x1_0000 {
        return out;
    }
    let Some(count) = mem_read_u64(host, arr.wrapping_add(0x10)).filter(|&c| c <= 512) else {
        return out;
    };

    let limit = (count as usize).min(max_peds);
    for i in 0..limit {
        let base_off = arr.wrapping_add(0x28 + i * 16);
        let (Some(a), Some(b)) = (mem_read_u64(host, base_off), mem_read_u64(host, base_off + 8))
        else {
            break;
        };
        let guid: Guid = [a, b];
        if (a | b) == 0 || guid == player || out.iter().any(|p: &PoolPed| p.guid == guid) {
            continue;
        }
        if !does_entity_exist(host, guid) || !is_entity_a_ped(host, guid) {
            continue;
        }
        let Some(ptr) = guid_to_ped_ptr(host, guid) else {
            continue;
        };
        let Some((_, entity_handle)) = pool_handles_from_ped_ptr(host, ptr) else {
            continue;
        };
        out.push(PoolPed {
            ptr,
            entity_handle,
            guid,
        });
    }
    out
}

/// Resolves a generic entity pool handle (`CCrime+0x118`) for a `CPed` (type 3) directly from `ped_pool`,
/// safe to call from ANY hook thread using only guarded reads.
pub fn resolve_ped_ptr_from_entity_handle(host: &Host, entity_handle: u32) -> Option<usize> {
    let slot = entity_handle & 0x1_FFFF;
    if slot == INVALID_POOL_HANDLE {
        return None;
    }
    let pool_type = (entity_handle >> 17) & 0x1F;
    if pool_type != 3 {
        return None;
    }
    let expected_gen = entity_handle >> 22;
    let base = host.title_base();
    let pool = mem_read_u64(host, base + RVA_PED_POOL)? as usize;
    let storage = mem_read_u64(host, pool)? as usize;
    let stride = mem_read_u32(host, pool + 8)?;
    let cap = mem_read_u32(host, pool + 12)?;
    let slots = mem_read_u64(host, pool + 0x28)? as usize;
    let mask = mem_read_u32(host, pool + 0x30)?;
    if slot >= cap || storage < 0x1_0000 || slots < 0x1_0000 || !(0x40..=0x4000).contains(&stride) {
        return None;
    }
    let meta = mem_read_u32(host, slots + (slot as usize) * 4)?;
    if meta & mask != mask {
        return None;
    }
    let actual_gen = (meta >> 17) & 0x3FF;
    if actual_gen != expected_gen {
        return None;
    }
    Some(storage + (slot as usize) * (stride as usize))
}

/// Pure lock-free read of GTA VI's law clock in milliseconds (`0x144FD53C0`).
#[inline]
pub fn law_clock_ms(host: &Host) -> Option<u32> {
    let base = host.title_base();
    if base == 0 {
        return None;
    }
    mem_read_u32(host, base + RVA_LAW_CLOCK_MS)
}

/// Pure read-only lookup of a live `CIncident*` by its 32-bit incident ID, mirroring
/// `GetIncidentById` (`0x141397390`). Zero `call_win64`, 100% crash-free.
pub fn resolve_incident_ptr_by_id(host: &Host, incident_id: i32) -> Option<usize> {
    if incident_id < 0 {
        return None;
    }
    let base = host.title_base();
    if base == 0 {
        return None;
    }
    let pool = mem_read_u64(host, base + RVA_INCIDENT_POOL)? as usize;
    let storage = mem_read_u64(host, pool)? as usize;
    let stride = mem_read_u32(host, pool + 8)? as usize;
    let cap = mem_read_u32(host, pool + 0xC)? as usize;
    let slots = mem_read_u64(host, pool + 0x28)? as usize;
    let mask = mem_read_u32(host, pool + 0x30)?;
    if storage < 0x1_0000
        || slots < 0x1_0000
        || !(0x2D00..=0x4_0000).contains(&stride)
        || cap == 0
        || cap > 4096
        || mask == 0
    {
        return None;
    }
    for slot in 0..cap {
        let Some(meta) = mem_read_u32(host, slots + slot * 4) else {
            break;
        };
        if (meta & mask) != mask {
            continue;
        }
        let inc = storage + slot * stride;
        if mem_read_u32(host, inc + 0x2C2C) == Some(incident_id as u32) {
            return Some(inc);
        }
    }
    None
}

/// Pure read-only resolution of `CWantedIncident`'s suspect-sighting tracker (`vtable[0x178]` at `0x141637720`).
fn resolve_incident_tracker_ptr(host: &Host, inc_ptr: usize) -> Option<usize> {
    let handle = mem_read_u32(host, inc_ptr + 0xAC18)?;
    let slot = handle & 0x1_FFFF;
    if slot == INVALID_POOL_HANDLE {
        return None;
    }
    let base = host.title_base();
    if base == 0 {
        return None;
    }
    let pool = mem_read_u64(host, base + RVA_TRACKER_POOL)? as usize;
    let storage = mem_read_u64(host, pool)? as usize;
    let stride = mem_read_u32(host, pool + 8)? as usize;
    let slots = mem_read_u64(host, pool + 0x28)? as usize;
    let mask = mem_read_u32(host, pool + 0x30)?;
    if storage < 0x1_0000 || slots < 0x1_0000 || !(0x40..=0x1_0000).contains(&stride) || mask == 0 {
        return None;
    }
    let meta = mem_read_u32(host, slots + (slot as usize) * 4)?;
    if (meta & mask) != mask {
        return None;
    }
    if (meta & 0x07FE_0000) != (handle & 0xFFFE_0000) {
        return None;
    }
    Some(storage + (slot as usize) * stride)
}

/// Anchors a player's `CWantedIncident` to `crime_pos` in **Searching / Unspotted** state
/// (evasion state `3`) so delayed police converge on the actual crime scene instead of
/// homing onto the player's current GPS position.
///
/// Uses official `LAW::_SET_INCIDENT_LAST_SEEN_COORDS` to rebuild `SearchArea` (`+0x4A00`)
/// and responder targets (`+0x3420`), plus verified `CWantedIncident` & sighting-tracker fields.
pub fn anchor_wanted_incident_to_crime_scene(
    host: &Host,
    incident_id: i32,
    crime_pos: [f32; 3],
    player_eh: u32,
    force_search_area_refresh: bool,
) -> bool {
    if incident_id < 0 || player_eh == INVALID_POOL_HANDLE {
        return false;
    }
    let Some(inc_ptr) = resolve_incident_ptr_by_id(host, incident_id) else {
        // Still apply the official native even if pool walk didn't find it yet.
        set_incident_last_seen_coords(host, incident_id, crime_pos);
        return false;
    };

    // Strictly verify this is a Wanted incident (`+0x2B58 == 1`) targeting the local player (`+0x2A78 == player_eh`).
    if mem_read_u32(host, inc_ptr + 0x2B58) != Some(1)
        || mem_read_u32(host, inc_ptr + 0x2A78) != Some(player_eh)
    {
        return false;
    }

    // `0x142F41010` skips `SearchArea::SetCoords` + `Responder::SetTarget` if `[inc+0x2B10] == pos`.
    // Zeroing `+0x2B10` on the initial anchor guarantees both subsystems rebuild around `crime_pos`.
    if force_search_area_refresh {
        let _ = mem_write_vec3(host, inc_ptr + 0x2B10, [0.0, 0.0, 0.0]);
    }

    // 1. Official native: writes `+0x2B10`, updates `SearchArea` (`+0x4A00`), responder target (`+0x3420`),
    //    and clears cached routing (`+0x2A00 = 0`).
    set_incident_last_seen_coords(host, incident_id, crime_pos);

    // 2. Anchor all verified incident origin & search-center positions to `crime_pos`.
    let _ = mem_write_vec3(host, inc_ptr + 0x2A80, crime_pos);
    let _ = mem_write_vec3(host, inc_ptr + 0x2AD0, crime_pos);
    let _ = mem_write_vec3(host, inc_ptr + 0x2AE0, crime_pos);
    let _ = mem_write_vec3(host, inc_ptr + 0x2AF0, crime_pos);
    let _ = mem_write_vec3(host, inc_ptr + 0x2B00, crime_pos);
    let _ = mem_write_vec3(host, inc_ptr + 0x3020, crime_pos);
    let _ = mem_write_vec3(host, inc_ptr + 0x3060, crime_pos);
    let _ = mem_write_vec3(host, inc_ptr + 0x30C0, crime_pos);

    // 3. Place incident cleanly in Searching (`3`) state with backdated last-spotted timestamp
    //    so `IS_SPOTTED_INC` (`0x1451AD1B0`) returns false and `UpdateEvasionState` (`0x140F4EB59`)
    //    NEVER enters the `old==1 && new!=1 -> snap to player_pos` branch!
    let backdated = law_clock_ms(host).map(|now| now.wrapping_sub(30_000));
    if let Some(ts) = backdated {
        let _ = mem_write_u32(host, inc_ptr + 0xB180, ts);
    }
    let _ = mem_write_u32(host, inc_ptr + 0xB22C, 3);
    let _ = mem_write_f32(host, inc_ptr + 0xACC0, 2.0);

    // Clear auto-track flag bit `0x08` at `+0xB240` if set (prevents `0x140F4E9C3` from forcing `OnSuspectSpotted`).
    if let Some(flags) = mem_read_u8(host, inc_ptr + 0xB240) {
        if (flags & 0x08) != 0 {
            let _ = mem_write_u8(host, inc_ptr + 0xB240, flags & !0x08);
        }
    }

    // 4. Neutralize `IS_SPOTTED_INC` Check 2 (`0x1410A94A0`): update any sighting-tracker entry
    //    for the local player to `crime_pos` + backdated timestamp so Check 2 doesn't keep them spotted!
    if let Some(tracker) = resolve_incident_tracker_ptr(host, inc_ptr) {
        if let Some(count) = mem_read_u32(host, tracker + 0xA98) {
            let limit = (count as usize).min(16);
            for i in 0..limit {
                let Some(entry) = mem_read_u64(host, tracker + 0xA18 + i * 8).map(|v| v as usize)
                else {
                    break;
                };
                if entry < 0x1_0000 {
                    continue;
                }
                if mem_read_u32(host, entry + 0x70) == Some(player_eh) {
                    let _ = mem_write_vec3(host, entry + 0x10, crime_pos);
                    if let Some(ts) = backdated {
                        let _ = mem_write_u32(host, entry + 0x50, ts);
                    }
                }
            }
        }
    }

    true
}

// ---- Typed Script Native Wrappers (call ONLY on script thread / `tick`) ---

#[inline]
pub fn pack_vec3(v: [f32; 3]) -> [u64; 2] {
    [
        u64::from(v[0].to_bits()) | (u64::from(v[1].to_bits()) << 32),
        u64::from(v[2].to_bits()),
    ]
}

#[inline]
pub fn unpack_vec3(cells: [u64; 2]) -> [f32; 3] {
    [
        f32::from_bits(cells[0] as u32),
        f32::from_bits((cells[0] >> 32) as u32),
        f32::from_bits(cells[1] as u32),
    ]
}

#[inline]
pub fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

pub fn player_ped_id(host: &Host) -> Option<Guid> {
    // SAFETY: called on script thread; 0 args -> 2-cell Ped scrGuid.
    let g = unsafe { host.natives().call::<2>(hash::PLAYER_PED_ID, &[])? };
    ((g[0] | g[1]) != 0).then_some(g)
}

pub fn game_timer_ms(host: &Host) -> u32 {
    // SAFETY: 0 args -> u32 ms.
    unsafe { host.natives().call::<1>(hash::GET_GAME_TIMER, &[]) }
        .map_or(0, |[v]| v as u32)
}

pub fn is_loading_screen_active(host: &Host) -> bool {
    // SAFETY: 0 args -> BOOL (verified at 0x03CCE040).
    unsafe { host.natives().call::<1>(hash::GET_IS_LOADING_SCREEN_ACTIVE, &[]) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn is_load_scene_active(host: &Host) -> bool {
    // SAFETY: 0 args -> BOOL (verified at 0x0445FA10).
    unsafe { host.natives().call::<1>(hash::IS_LOAD_SCENE_ACTIVE, &[]) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn is_screen_faded_in(host: &Host) -> bool {
    // SAFETY: 0 args -> BOOL (verified at 0x03CD48C0).
    unsafe { host.natives().call::<1>(hash::IS_SCREEN_FADED_IN, &[]) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn does_entity_exist(host: &Host, ent: Guid) -> bool {
    // SAFETY: 2-cell Entity -> BOOL.
    unsafe { host.natives().call::<1>(hash::DOES_ENTITY_EXIST, &ent) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn is_entity_a_ped(host: &Host, ent: Guid) -> bool {
    // SAFETY: 2-cell Entity -> BOOL.
    unsafe { host.natives().call::<1>(hash::IS_ENTITY_A_PED, &ent) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn has_collision_loaded_around_entity(host: &Host, ent: Guid) -> bool {
    // SAFETY: 2-cell Entity -> BOOL.
    unsafe {
        host.natives()
            .call::<1>(hash::HAS_COLLISION_LOADED_AROUND_ENTITY, &ent)
    }
    .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn has_entity_clear_los_to_entity(host: &Host, e1: Guid, e2: Guid) -> bool {
    // SAFETY: 6 cells (Entity e1 [2], Entity e2 [2], BOOL p2=0 [1], BOOL p3=0 [1]) -> BOOL,
    // verified at 0x03C0D2C0 -> 0x143C2D500 (null-checks both entities).
    unsafe {
        host.natives().call::<1>(
            hash::HAS_ENTITY_CLEAR_LOS_TO_ENTITY,
            &[e1[0], e1[1], e2[0], e2[1], 0, 0],
        )
    }
    .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn is_ped_a_player(host: &Host, ped: Guid) -> bool {
    // SAFETY: 2-cell Ped -> BOOL.
    unsafe { host.natives().call::<1>(hash::IS_PED_A_PLAYER, &ped) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn is_ped_a_cop(host: &Host, ped: Guid) -> bool {
    // SAFETY: 2-cell Ped -> BOOL (verified at 0x03E8C080 -> 0x145DC3680).
    unsafe { host.natives().call::<1>(hash::_IS_PED_A_COP, &ped) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn entity_coords(host: &Host, ent: Guid) -> Option<[f32; 3]> {
    // SAFETY: 3 cells (Entity [2], BOOL alive=0 [1]) -> 2-cell Vec3 (matches villain-wear).
    let raw = unsafe {
        host.natives()
            .call::<2>(hash::GET_ENTITY_COORDS, &[ent[0], ent[1], 0])?
    };
    let v = unpack_vec3(raw);
    (v[0].is_finite() && v[1].is_finite() && v[2].is_finite()).then_some(v)
}

pub fn is_entity_dead(host: &Host, ent: Guid) -> bool {
    // SAFETY: 2-cell Entity -> BOOL.
    unsafe { host.natives().call::<1>(hash::IS_ENTITY_DEAD, &ent) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn entity_health(host: &Host, ent: Guid) -> i32 {
    // SAFETY: 2-cell Entity -> i32.
    unsafe { host.natives().call::<1>(hash::GET_ENTITY_HEALTH, &ent) }
        .map_or(0, |[v]| v as i32)
}

pub fn is_ped_incapacitated(host: &Host, ped: Guid) -> bool {
    // SAFETY: 2-cell Ped -> BOOL.
    unsafe { host.natives().call::<1>(hash::IS_PED_INCAPACITATED, &ped) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn is_ped_in_combat(host: &Host, ped: Guid, target: Guid) -> bool {
    // SAFETY: 4 cells (Ped, TargetPed) -> BOOL (verified at 0x03CD46A0).
    unsafe {
        host.natives()
            .call::<1>(hash::IS_PED_IN_COMBAT, &[ped[0], ped[1], target[0], target[1]])
    }
    .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn is_ped_in_melee_combat(host: &Host, ped: Guid) -> bool {
    // SAFETY: 2-cell Ped -> BOOL.
    unsafe { host.natives().call::<1>(hash::IS_PED_IN_MELEE_COMBAT, &ped) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn is_ped_shooting(host: &Host, ped: Guid) -> bool {
    // SAFETY: 2-cell Ped -> BOOL.
    unsafe { host.natives().call::<1>(hash::IS_PED_SHOOTING, &ped) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn is_ped_jacking(host: &Host, ped: Guid) -> bool {
    // SAFETY: 2-cell Ped -> BOOL.
    unsafe { host.natives().call::<1>(hash::IS_PED_JACKING, &ped) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn get_jack_target(host: &Host, ped: Guid) -> Option<Guid> {
    // SAFETY: 2-cell Ped -> 2-cell Ped scrGuid.
    let g = unsafe { host.natives().call::<2>(hash::GET_JACK_TARGET, &ped)? };
    ((g[0] | g[1]) != 0).then_some(g)
}

pub fn get_current_target_for_ped(host: &Host, ped: Guid) -> Option<Guid> {
    // SAFETY: 2-cell Ped -> 2-cell Entity scrGuid.
    let g = unsafe { host.natives().call::<2>(hash::GET_CURRENT_TARGET_FOR_PED, &ped)? };
    ((g[0] | g[1]) != 0).then_some(g)
}

pub fn get_melee_target_for_ped(host: &Host, ped: Guid) -> Option<Guid> {
    // SAFETY: 2-cell Ped -> 2-cell Ped scrGuid.
    let g = unsafe { host.natives().call::<2>(hash::GET_MELEE_TARGET_FOR_PED, &ped)? };
    ((g[0] | g[1]) != 0).then_some(g)
}

pub fn get_last_entity_to_damage_entity(host: &Host, victim: Guid) -> Option<Guid> {
    // SAFETY: 2-cell Entity -> 2-cell Entity scrGuid.
    let g = unsafe {
        host.natives()
            .call::<2>(hash::GET_LAST_ENTITY_TO_DAMAGE_ENTITY, &victim)?
    };
    ((g[0] | g[1]) != 0).then_some(g)
}

pub fn has_entity_been_damaged_by_entity(host: &Host, victim: Guid, attacker: Guid) -> bool {
    // SAFETY: 6 cells (Entity victim [2], Entity attacker [2], BOOL p2=1, BOOL p3=1) verified at 0x03C0D1A0.
    unsafe {
        host.natives().call::<1>(
            hash::HAS_ENTITY_BEEN_DAMAGED_BY_ENTITY,
            &[victim[0], victim[1], attacker[0], attacker[1], 1, 1],
        )
    }
    .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn clear_entity_last_damage_entity(host: &Host, ent: Guid) {
    // SAFETY: 2-cell Entity -> void.
    unsafe {
        host.natives()
            .call_void(hash::CLEAR_ENTITY_LAST_DAMAGE_ENTITY, &ent);
    }
}

pub fn get_ped_last_damage_bone(host: &Host, ped: Guid) -> Option<u32> {
    let mut bone: u32 = 0;
    // SAFETY: 3 cells (Ped [2], *mut u32 [1]) -> BOOL (verified at 0x04BDCFE0).
    let ok = unsafe {
        host.natives().call::<1>(
            hash::GET_PED_LAST_DAMAGE_BONE,
            &[ped[0], ped[1], (&raw mut bone) as u64],
        )
    }
    .is_some_and(|[v]| (v & 0xFF) != 0);
    (ok && bone != 0 && bone != 0x6686_685C).then_some(bone)
}

pub fn ped_relationship_group_hash(host: &Host, ped: Guid) -> u32 {
    // SAFETY: 2-cell Ped -> u32 hash.
    unsafe {
        host.natives()
            .call::<1>(hash::GET_PED_RELATIONSHIP_GROUP_HASH, &ped)
    }
    .map_or(0, |[v]| v as u32)
}

/// Returns RAGE9 relationship between two peds (`0=Companion, 1=Respect, 2=Like, 3=Neutral, 4=Dislike, 5=Hate`).
pub fn relationship_between_peds(host: &Host, ped1: Guid, ped2: Guid) -> u32 {
    // SAFETY: 4 cells (Ped1 [2], Ped2 [2]) -> u32, verified at 0x04BCE450 -> 0x142145170 (null-checked).
    unsafe {
        host.natives().call::<1>(
            hash::GET_RELATIONSHIP_BETWEEN_PEDS,
            &[ped1[0], ped1[1], ped2[0], ped2[1]],
        )
    }
    .map_or(3, |[v]| v as u32)
}

/// Returns true if crimes against/involving this relationship group affect wanted levels
/// (hostile gang hideouts and enemy factions typically have this set to `false`).
pub fn is_relationship_group_affecting_wanted_level(host: &Host, rel_group: u32) -> bool {
    if rel_group == 0 {
        return true;
    }
    // SAFETY: 1 cell (u32 rel_group) -> BOOL, verified at 0x04BD2230 -> 0x144BE6C50 (null-checked).
    unsafe {
        host.natives().call::<1>(
            hash::_IS_RELATIONSHIP_GROUP_AFFECTING_WANTED_LEVEL,
            &[u64::from(rel_group)],
        )
    }
    .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn is_player_free_aiming(host: &Host) -> bool {
    // SAFETY: 1 cell (playerIndex=0) -> BOOL.
    unsafe { host.natives().call::<1>(hash::IS_PLAYER_FREE_AIMING, &[0]) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn get_entity_player_is_free_aiming_at(host: &Host) -> Option<Guid> {
    #[repr(align(16))]
    struct AlignedGuid([u64; 2]);
    let mut out = AlignedGuid([0, 0]);
    // SAFETY: 2 cells (playerIndex=0, *mut Guid [1]) -> BOOL (verified at 0x044FF1E0).
    let ok = unsafe {
        host.natives().call::<1>(
            hash::GET_ENTITY_PLAYER_IS_FREE_AIMING_AT,
            &[0, (&raw mut out.0) as u64],
        )
    }
    .is_some_and(|[v]| (v & 0xFF) != 0);
    (ok && (out.0[0] | out.0[1]) != 0).then_some(out.0)
}

pub fn is_ped_armed(host: &Host, ped: Guid, type_flags: u32) -> bool {
    // SAFETY: 3 cells (Ped [2], u32 flags [1]) -> BOOL (4 = firearms, 7 = any weapon).
    unsafe {
        host.natives()
            .call::<1>(hash::IS_PED_ARMED, &[ped[0], ped[1], u64::from(type_flags)])
    }
    .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn selected_ped_weapon(host: &Host, ped: Guid) -> u32 {
    // SAFETY: 2-cell Ped -> u32 weapon hash.
    unsafe {
        host.natives()
            .call::<1>(hash::GET_SELECTED_PED_WEAPON, &ped)
    }
    .map_or(WEAPON_UNARMED, |[v]| v as u32)
}

pub fn is_ped_current_weapon_silenced(host: &Host, ped: Guid) -> bool {
    // SAFETY: 2-cell Ped -> BOOL, verified at 0x04A89310 -> 0x144AA7F40 (null-checked).
    unsafe {
        host.natives()
            .call::<1>(hash::_IS_PED_CURRENT_WEAPON_SILENCED, &ped)
    }
    .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn get_player_wanted_level(host: &Host, player: Guid) -> i32 {
    // SAFETY: 2-cell Ped -> i32 (0..6).
    unsafe {
        host.natives()
            .call::<1>(hash::GET_PLAYER_WANTED_LEVEL, &player)
    }
    .map_or(0, |[v]| v as i32)
}

pub fn set_player_wanted_level(host: &Host, player: Guid, level: i32) {
    let clamped = level.clamp(0, 6) as u64;
    // SAFETY: 3 cells (Ped [2], i32 level [1]).
    unsafe {
        host.natives()
            .call_void(hash::SET_PLAYER_WANTED_LEVEL, &[player[0], player[1], clamped]);
    }
}

pub fn clear_player_wanted_level(host: &Host, player: Guid) {
    // SAFETY: 2-cell Ped -> void.
    unsafe {
        host.natives()
            .call_void(hash::CLEAR_PLAYER_WANTED_LEVEL, &player);
    }
}

pub fn set_all_police_ignore_ped(host: &Host, ped: Guid, ignore: bool) {
    // SAFETY: 3 cells (Ped [2], BOOL [1]).
    unsafe {
        host.natives().call_void(
            hash::_SET_ALL_POLICE_IGNORE_PED,
            &[ped[0], ped[1], u64::from(ignore)],
        );
    }
}

pub fn set_can_law_arrest_ped(host: &Host, ped: Guid, can_arrest: bool) {
    // SAFETY: 3 cells (Ped [2], BOOL [1]).
    unsafe {
        host.natives().call_void(
            hash::_SET_CAN_LAW_ARREST_PED,
            &[ped[0], ped[1], u64::from(can_arrest)],
        );
    }
}

pub fn are_witnesses_active(host: &Host, ped: Guid) -> bool {
    // SAFETY: 2-cell Ped -> BOOL.
    unsafe { host.natives().call::<1>(hash::ARE_WITNESSES_ACTIVE, &ped) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn are_any_law_peds_aware_of_ped(host: &Host, ped: Guid) -> bool {
    // SAFETY: 2-cell Ped -> BOOL.
    unsafe {
        host.natives()
            .call::<1>(hash::_ARE_ANY_LAW_PEDS_AWARE_OF_PED, &ped)
    }
    .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn wanted_incident_for_ped(host: &Host, ped: Guid, slot: i32, include_inactive: bool) -> i32 {
    // SAFETY: 4 cells (Ped [2], i32 slot [1], BOOL inc_inactive [1]) -> i32 (-1 if none).
    unsafe {
        host.natives().call::<1>(
            hash::_GET_WANTED_INCIDENT_FOR_PED,
            &[ped[0], ped[1], slot as u32 as u64, u64::from(include_inactive)],
        )
    }
    .map_or(-1, |[v]| v as i32)
}

pub fn immediately_report_incident(host: &Host, incident_id: i32) {
    if incident_id < 0 {
        return;
    }
    // SAFETY: 1 cell (i32 incident_id).
    unsafe {
        host.natives()
            .call_void(hash::_IMMEDIATELY_REPORT_INCIDENT, &[incident_id as u32 as u64]);
    }
}

pub fn set_incident_last_seen_coords(host: &Host, incident_id: i32, pos: [f32; 3]) {
    if incident_id < 0 || !pos[0].is_finite() || !pos[1].is_finite() || !pos[2].is_finite() {
        return;
    }
    let pv = pack_vec3(pos);
    // SAFETY: 3 cells (i32 incident_id [1], Vec3 [2]) verified at 0x03E90880.
    unsafe {
        host.natives().call_void(
            hash::_SET_INCIDENT_LAST_SEEN_COORDS,
            &[incident_id as u32 as u64, pv[0], pv[1]],
        );
    }
}

pub fn wanted_incident_position(
    host: &Host,
    incident_id: i32,
    include_inactive: bool,
) -> Option<[f32; 3]> {
    if incident_id < 0 {
        return None;
    }
    // SAFETY: 2 cells (i32 incident_id [1], BOOL include_inactive [1]) -> 2-cell Vec3 verified at 0x03E88470.
    let raw = unsafe {
        host.natives().call::<2>(
            hash::_GET_WANTED_LAW_INCIDENT_POSITION,
            &[incident_id as u32 as u64, u64::from(include_inactive)],
        )?
    };
    let v = unpack_vec3(raw);
    let non_zero = v[0].abs() + v[1].abs() + v[2].abs() > 0.01;
    (non_zero && v[0].is_finite() && v[1].is_finite() && v[2].is_finite()).then_some(v)
}

pub fn evasion_state_for_ped(host: &Host, ped: Guid) -> i32 {
    // SAFETY: 4 cells (Ped [2], i32 faction=0 [1], BOOL include_inactive=1 [1]) -> i32 verified at 0x03E85610.
    unsafe {
        host.natives()
            .call::<1>(hash::_GET_EVASION_STATE_FOR_PED, &[ped[0], ped[1], 0, 1])
    }
    .map_or(0, |[v]| v as i32)
}

pub fn absolve_ped_from_witnesses(host: &Host, ped: Guid) {
    // SAFETY: 4 cells (Ped [2], u32 faction=0, BOOL=1) verified at 0x03C04150.
    unsafe {
        host.natives()
            .call_void(hash::_ABSOLVE_PED_FROM_WITNESSES, &[ped[0], ped[1], 0, 1]);
    }
}

pub fn jurisdiction_at_coords(host: &Host, pos: [f32; 3]) -> u32 {
    let v = pack_vec3(pos);
    // SAFETY: 2-cell Vec3 -> u32 jurisdiction hash.
    unsafe { host.natives().call::<1>(hash::_GET_JURISDICTION_AT_COORDS, &v) }
        .map_or(0, |[h]| h as u32)
}

pub fn interior_from_entity(host: &Host, ent: Guid) -> i32 {
    // SAFETY: 2-cell Entity -> i32 interior id (0 if outside).
    unsafe { host.natives().call::<1>(hash::GET_INTERIOR_FROM_ENTITY, &ent) }
        .map_or(0, |[v]| v as i32)
}

pub fn closest_road_distance(host: &Host, pos: [f32; 3]) -> f32 {
    #[repr(C, align(16))]
    struct AlignedVec3 {
        x: f32,
        y: f32,
        z: f32,
        w: f32,
    }
    let mut out_pos = AlignedVec3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 0.0,
    };
    let mut heading: f32 = 0.0;
    let pv = pack_vec3(pos);
    // SAFETY: 5 cells (Vec3 [2], *mut AlignedVec3 [1], *mut f32 [1], i32 flags=1 [1]) verified in vise_game.hpp.
    let ok = unsafe {
        host.natives().call::<1>(
            hash::GET_CLOSEST_VEHICLE_NODE_WITH_HEADING,
            &[
                pv[0],
                pv[1],
                (&raw mut out_pos) as u64,
                (&raw mut heading) as u64,
                1,
            ],
        )
    }
    .is_some_and(|[v]| (v & 0xFF) != 0);
    if !ok || !out_pos.x.is_finite() || !out_pos.y.is_finite() {
        return 200.0;
    }
    let dx = pos[0] - out_pos.x;
    let dy = pos[1] - out_pos.y;
    (dx * dx + dy * dy).sqrt()
}

pub fn task_arrest_ped(host: &Host, cop: Guid, suspect: Guid) {
    // SAFETY: 4 cells (Ped cop [2], Ped suspect [2]) verified at 0x044C43D0.
    unsafe {
        host.natives()
            .call_void(hash::TASK_ARREST_PED, &[cop[0], cop[1], suspect[0], suspect[1]]);
    }
}

pub fn is_ped_cuffed(host: &Host, ped: Guid) -> bool {
    // SAFETY: 2-cell Ped -> BOOL.
    unsafe { host.natives().call::<1>(hash::IS_PED_CUFFED, &ped) }
        .is_some_and(|[v]| (v & 0xFF) != 0)
}

pub fn is_ped_arresting_any_ped(host: &Host, cop: Guid) -> bool {
    // SAFETY: 2-cell Ped -> BOOL.
    unsafe {
        host.natives()
            .call::<1>(hash::_IS_PED_ARRESTING_ANY_PED, &cop)
    }
    .is_some_and(|[v]| (v & 0xFF) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pool_handle_encoding_matches_rage9_bitfields() {
        // Slot 42, meta with gen = 0x15 in bits 17..26 (0x15 << 17 = 0x002A_0000) and live bit 0x8000_0000
        let slot = 42u32;
        let meta = 0x8000_0000u32 | (0x15u32 << 17);
        let ped_h = encode_ped_pool_handle(slot, meta);
        assert_eq!(ped_h & 0x1_FFFF, slot);
        assert_eq!(ped_h & 0x07FE_0000, 0x15u32 << 17);

        let ent_h = encode_ped_entity_handle(slot, meta);
        assert_eq!(ent_h & 0x1_FFFF, slot);
        assert_eq!((ent_h >> 17) & 0x1F, 3);
        assert_eq!(ent_h >> 22, 0x15);
    }
}
