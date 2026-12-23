//! Leonida police stations, sheriff's offices, and rurality / response-time scaling.
//!
//! Coordinates come from verified Leonida landmark data for GTA VI 1.0.2.1.

/// A known Leonida law-enforcement precinct / station.
#[derive(Clone, Copy, Debug)]
pub struct Precinct {
    pub name: &'static str,
    pub x: f32,
    pub y: f32,
    /// Urban stations have tighter immediate patrol coverage than small-town offices.
    pub urban: bool,
}

/// Verified Leonida Police Departments & Sheriff's Offices.
pub const PRECINCTS: &[Precinct] = &[
    Precinct {
        name: "Vice City PD (Tequesta)",
        x: -1252.6,
        y: -1412.4,
        urban: true,
    },
    Precinct {
        name: "Vice Beach PD (Ocean Beach)",
        x: 1494.9,
        y: 400.2,
        urban: true,
    },
    Precinct {
        name: "Vice Beach PD (Washington Beach)",
        x: 1383.1,
        y: 2579.0,
        urban: true,
    },
    Precinct {
        name: "Vice City Downtown Core",
        x: -557.2,
        y: 353.3,
        urban: true,
    },
    Precinct {
        name: "Ambrosia PD",
        x: -2838.8,
        y: 4266.2,
        urban: false,
    },
    Precinct {
        name: "Belville PD",
        x: -1451.8,
        y: 2860.5,
        urban: false,
    },
    Precinct {
        name: "Leonard County Sheriff (Belville)",
        x: -1568.0,
        y: 2538.1,
        urban: false,
    },
    Precinct {
        name: "Capri Police Station",
        x: -7041.9,
        y: 192.6,
        urban: false,
    },
    Precinct {
        name: "Hamlet PD",
        x: -2645.9,
        y: -3531.3,
        urban: false,
    },
    Precinct {
        name: "Waning Sands PD",
        x: 144.2,
        y: 4109.0,
        urban: false,
    },
    Precinct {
        name: "Leonard County Sheriff (Waning Sands)",
        x: -26.3,
        y: 4260.8,
        urban: false,
    },
    Precinct {
        name: "Watson Bay PD",
        x: -4989.0,
        y: -3375.9,
        urban: false,
    },
    Precinct {
        name: "Port Gellhorn Core",
        x: -6604.8,
        y: 3593.3,
        urban: false,
    },
];

/// Coarse area density tier used for both delay scaling and HUD labeling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaTier {
    Urban,
    Suburban,
    Rural,
    Wilderness,
}

impl AreaTier {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Urban => "Urban",
            Self::Suburban => "Suburban",
            Self::Rural => "Rural",
            Self::Wilderness => "Wilderness",
        }
    }
}

/// Snapshot of the player's location context relative to precincts, roads, and population.
#[derive(Clone, Copy, Debug)]
pub struct RuralityProfile {
    pub tier: AreaTier,
    pub nearest_precinct: &'static str,
    pub precinct_dist_m: f32,
    pub road_dist_m: f32,
    pub ambient_peds_120m: u32,
    /// Effective multiplier before applying user's `rural_scaling` slider (1.0 in urban core, up to ~4.0 in deep wilderness).
    pub raw_multiplier: f32,
}

/// Computes horizontal distance from `(x, y)` to the closest Leonida precinct.
pub fn nearest_precinct(x: f32, y: f32) -> (&'static Precinct, f32) {
    let mut best = &PRECINCTS[0];
    let mut best_d2 = f32::INFINITY;
    for p in PRECINCTS {
        let dx = x - p.x;
        let dy = y - p.y;
        let d2 = dx * dx + dy * dy;
        if d2 < best_d2 {
            best_d2 = d2;
            best = p;
        }
    }
    (best, best_d2.sqrt())
}

/// Evaluates how remote a world position is from police coverage.
///
/// Combines:
/// 1. Distance to nearest Leonida police station / sheriff office (with tighter coverage near urban precincts).
/// 2. Off-road distance to the closest vehicle road node (`road_dist_m`).
/// 3. Local ambient ped count within 120 m (`ambient_peds_120m`).
/// 4. Optional live jurisdiction hash (zero = unincorporated/ocean/wilderness).
pub fn evaluate_rurality(
    pos: [f32; 3],
    road_dist_m: f32,
    ambient_peds_120m: u32,
    jurisdiction_hash: u32,
) -> RuralityProfile {
    let (precinct, dist) = nearest_precinct(pos[0], pos[1]);

    // Urban cores have rapid response out to ~900 m; small town stations have smaller patrol footprints.
    let mut mult: f32 = if precinct.urban {
        if dist <= 900.0 {
            1.0
        } else if dist <= 1800.0 {
            1.0 + ((dist - 900.0) / 900.0) * 0.45
        } else if dist <= 3200.0 {
            1.45 + ((dist - 1800.0) / 1400.0) * 0.85
        } else {
            2.30 + ((dist - 3200.0) / 2500.0).min(1.0) * 0.90
        }
    } else if dist <= 550.0 {
        1.15
    } else if dist <= 1400.0 {
        1.15 + ((dist - 550.0) / 850.0) * 0.55
    } else if dist <= 2800.0 {
        1.70 + ((dist - 1400.0) / 1400.0) * 0.85
    } else {
        2.55 + ((dist - 2800.0) / 2500.0).min(1.0) * 0.95
    };

    // Off-road penalty: cruisers can't reach deep swamps/hills/beaches quickly.
    if road_dist_m.is_finite() {
        if road_dist_m > 180.0 {
            mult += 0.75;
        } else if road_dist_m > 70.0 {
            mult += 0.35;
        }
    }

    // Sparse population bonus (nobody around -> low patrol density).
    if ambient_peds_120m <= 2 {
        mult += 0.40;
    } else if ambient_peds_120m <= 5 {
        mult += 0.20;
    }

    // Unincorporated / off-map / water jurisdiction adds an extra bump.
    if jurisdiction_hash == 0 {
        mult += 0.35;
    }

    let raw_multiplier = mult.clamp(1.0, 4.5);
    let tier = if raw_multiplier < 1.25 {
        AreaTier::Urban
    } else if raw_multiplier < 1.75 {
        AreaTier::Suburban
    } else if raw_multiplier < 2.50 {
        AreaTier::Rural
    } else {
        AreaTier::Wilderness
    };

    RuralityProfile {
        tier,
        nearest_precinct: precinct.name,
        precinct_dist_m: dist,
        road_dist_m,
        ambient_peds_120m,
        raw_multiplier,
    }
}

/// Blends a base delay (seconds) with the location's rurality profile and user's `rural_scaling` slider.
///
/// `rural_scaling == 0.0` disables location scaling (returns `base_secs`).
/// `rural_scaling == 1.0` uses `raw_multiplier` as-is.
/// Higher values exaggerate rural/wilderness delays while keeping Urban (`raw_multiplier == 1.0`) unchanged.
pub fn apply_rural_scaling(base_secs: f32, profile: &RuralityProfile, rural_scaling: f32) -> f32 {
    if base_secs <= 0.0 {
        return 0.0;
    }
    let s = rural_scaling.clamp(0.0, 3.0);
    let effective_mult = 1.0 + (profile.raw_multiplier - 1.0) * s;
    (base_secs * effective_mult).clamp(5.0, 600.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urban_vice_city_stays_near_1x() {
        // Right in Downtown Vice City on a road with lots of peds
        let prof = evaluate_rurality([-560.0, 350.0, 10.0], 5.0, 25, 0x1234_5678);
        assert_eq!(prof.tier, AreaTier::Urban);
        assert!((prof.raw_multiplier - 1.0).abs() < 0.01);
        assert!((apply_rural_scaling(45.0, &prof, 1.0) - 45.0).abs() < 0.1);
    }

    #[test]
    fn deep_wilderness_scales_significantly() {
        // Middle of Kelly County hills far from stations & roads, no peds
        let prof = evaluate_rurality([-5500.0, 5600.0, 40.0], 250.0, 0, 0x1234_5678);
        assert_eq!(prof.tier, AreaTier::Wilderness);
        assert!(prof.raw_multiplier >= 3.0, "got {}", prof.raw_multiplier);
        let scaled = apply_rural_scaling(60.0, &prof, 1.0);
        assert!(scaled >= 180.0 && scaled <= 600.0, "got {scaled}");
    }

    #[test]
    fn rural_scaling_zero_returns_base() {
        let prof = evaluate_rurality([-5500.0, 5600.0, 40.0], 250.0, 0, 0);
        assert!((apply_rural_scaling(60.0, &prof, 0.0) - 60.0).abs() < 0.01);
    }
}
