//! GPU-composited PengVIn HUD widget for dispatch countdown, zone rurality, and law events.

use pengvin_mod::overlay::Overlay;

use crate::dispatch::{DispatchHudState, HoldPhase};

pub const HUD_CORNERS: &[&str] = &["Top Right", "Top Left", "Bottom Right", "Bottom Left"];

/// Transient status banner shown for a few seconds when self-defense, cop arrest, or no-witness triggers.
#[derive(Clone, Copy, Debug)]
pub struct HudBanner {
    pub text: &'static str,
    pub color: [f32; 4],
    pub until_ms: u64,
}

/// Thread-safe snapshot rendered on the HUD compositing thread.
#[derive(Clone, Copy, Debug, Default)]
pub struct HudSnapshot {
    pub ready: bool,
    pub dispatch: DispatchHudState,
    pub banner: Option<HudBanner>,
    pub active_aggressors: u32,
    pub active_arrests: u32,
    pub now_ms: u64,
}

pub fn draw(surface: &Overlay, snap: &HudSnapshot, corner: u32) {
    if !snap.ready {
        return;
    }

    let d = &snap.dispatch;
    let margin = 22.0_f32;
    let pad_x = 14.0_f32;
    let pad_y = 10.0_f32;

    let active_banner = snap.banner.filter(|b| snap.now_ms < b.until_ms);

    // Format primary header and secondary detail line depending on state.
    let (dot_color, title, subtitle, progress): ([f32; 4], String, String, Option<f32>) =
        match d.phase {
            HoldPhase::Holding => {
                let secs = d.remaining_secs.ceil().max(0.0) as u32;
                let mins = secs / 60;
                let rem = secs % 60;
                let timer_str = format!("POLICE DISPATCH  {mins:02}:{rem:02}");
                let dist_km = d.precinct_dist_m / 1000.0;
                let mut sub = format!(
                    "{} ({}*)  ·  {} {:.1}x  ·  {dist_km:.1} km",
                    d.category.label(),
                    d.held_stars.max(1),
                    d.area_tier.label(),
                    d.effective_multiplier,
                );
                if let Some(scene_d) = d.dist_from_scene_m.filter(|&v| v >= 30.0) {
                    sub.push_str(&format!("  ·  {scene_d:.0}m away"));
                }
                let frac = if d.total_secs > 0.1 {
                    (d.remaining_secs / d.total_secs).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                // Amber -> coral red as dispatch approaches.
                let color = if frac > 0.35 {
                    [1.0, 0.76, 0.22, 1.0]
                } else {
                    [1.0, 0.32, 0.28, 1.0]
                };
                (color, timer_str, sub, Some(frac))
            }
            HoldPhase::Open if d.held_stars > 0 && d.searching_scene => {
                let title = format!("POLICE SEARCHING SCENE  ({}*)", d.held_stars);
                let mut sub = format!(
                    "{}  ·  {} {:.1}x",
                    d.category.label(),
                    d.area_tier.label(),
                    d.effective_multiplier,
                );
                if let Some(scene_d) = d.dist_from_scene_m {
                    sub.push_str(&format!("  ·  {scene_d:.0}m from scene"));
                }
                ([0.24, 0.82, 0.88, 1.0], title, sub, None)
            }
            HoldPhase::Open if d.held_stars > 0 => {
                let title = format!("POLICE DISPATCHED  ({}*)", d.held_stars);
                let sub = format!(
                    "{}  ·  {} {:.1}x",
                    d.category.label(),
                    d.area_tier.label(),
                    d.effective_multiplier,
                );
                ([0.28, 0.62, 1.0, 1.0], title, sub, None)
            }
            _ => {
                // Idle / armed compact status line (plus any active event banner).
                let cop_str = if d.closest_cop_dist_m.is_finite() && d.closest_cop_dist_m < 140.0 {
                    format!("Cop {:.0}m", d.closest_cop_dist_m)
                } else {
                    "No cops".to_owned()
                };
                let title = format!(
                    "LEONIDA LAW  ·  {} ({:.1}x)",
                    d.area_tier.label(),
                    d.effective_multiplier
                );
                let mut sub = format!("{} witness(es)  ·  {cop_str}", d.witnesses_nearby);
                if snap.active_aggressors > 0 {
                    sub.push_str(&format!("  ·  {} hostile", snap.active_aggressors));
                }
                if snap.active_arrests > 0 {
                    sub.push_str(&format!("  ·  {} arrest", snap.active_arrests));
                }
                ([0.36, 0.85, 0.62, 0.95], title, sub, None)
            }
        };

    let title_scale = 0.95_f32;
    let sub_scale = 0.78_f32;
    let (tw, th) = surface.measure(&title, title_scale);
    let (sw, sh) = surface.measure(&subtitle, sub_scale);

    let dot_r = 4.5_f32;
    let dot_gap = 9.0_f32;
    let content_w = (dot_r * 2.0 + dot_gap + tw).max(sw);

    let mut box_w = (pad_x * 2.0 + content_w).max(240.0);
    let mut box_h = pad_y * 2.0 + th + 4.0 + sh;
    if progress.is_some() {
        box_h += 10.0;
    }

    let banner_h = if let Some(b) = active_banner {
        let (bw, bh) = surface.measure(b.text, 0.82);
        box_w = box_w.max(pad_x * 2.0 + bw);
        bh + 10.0
    } else {
        0.0
    };
    let total_h = box_h + if banner_h > 0.0 { banner_h + 6.0 } else { 0.0 };

    let (x, y) = match corner {
        // 0 = Top Right
        0 => ((surface.width - box_w - margin).max(margin), margin),
        // 1 = Top Left
        1 => (margin, margin),
        // 2 = Bottom Right
        2 => (
            (surface.width - box_w - margin).max(margin),
            (surface.height - total_h - margin).max(margin),
        ),
        // 3 = Bottom Left
        _ => (margin, (surface.height - total_h - margin).max(margin)),
    };

    // Main card background + subtle border.
    surface.rect(x, y, box_w, box_h, [0.06, 0.09, 0.14, 0.82], 8.0);
    surface.outline(
        x,
        y,
        box_w,
        box_h,
        [dot_color[0], dot_color[1], dot_color[2], 0.55],
        8.0,
        1.25,
    );

    // Status dot + title.
    let dot_cx = x + pad_x + dot_r;
    let dot_cy = y + pad_y + th * 0.52;
    surface.circle(dot_cx, dot_cy, dot_r, dot_color, 0.0);
    surface.text(
        x + pad_x + dot_r * 2.0 + dot_gap,
        y + pad_y,
        &title,
        title_scale,
        [0.96, 0.97, 0.99, 1.0],
        0,
    );

    // Subtitle.
    let sub_y = y + pad_y + th + 4.0;
    surface.text(
        x + pad_x,
        sub_y,
        &subtitle,
        sub_scale,
        [0.74, 0.80, 0.88, 0.95],
        0,
    );

    // Dispatch countdown progress bar when holding.
    if let Some(frac) = progress {
        let bar_y = sub_y + sh + 5.0;
        let bar_w = box_w - pad_x * 2.0;
        let bar_h = 4.0_f32;
        surface.rect(x + pad_x, bar_y, bar_w, bar_h, [1.0, 1.0, 1.0, 0.14], 2.0);
        if frac > 0.005 {
            surface.rect(x + pad_x, bar_y, bar_w * frac, bar_h, dot_color, 2.0);
        }
    }

    // Optional transient event banner below the card.
    if let Some(b) = active_banner {
        let by = y + box_h + 6.0;
        surface.rect(x, by, box_w, banner_h, [0.06, 0.09, 0.14, 0.86], 6.0);
        surface.outline(
            x,
            by,
            box_w,
            banner_h,
            [b.color[0], b.color[1], b.color[2], 0.75],
            6.0,
            1.2,
        );
        surface.text(x + pad_x, by + 5.0, b.text, 0.82, b.color, 0);
    }
}
