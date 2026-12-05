//! Real-time Quality & Performance Director (`VICTORY_AGENT=1`).
//!
//! Runs inside `victory-gpu` every ~500 ms with zero disk writes during gameplay.
//! Monitors live base FPS, frame-time spikes, draw-call load, GPU busy %,
//! free host RAM, and optical-flow camera motion, then dynamically adapts:
//! - Shader cadence tiers (`Q4` MAX -> `Q3` HIGH -> `Q2` BAL -> `Q1` FAST -> `Q0` TURBO)
//!   via `pipeline::set_agent_skips` (never disables `probes` or `water` so lighting
//!   and hair stay intact).
//! - Live CAS sharpening (`compose::set_live_sharpen`) and texture cap (`resource::set_live_max`)
//!   when host RAM pressure is detected.
//! - Live Frame Generation multiplier (`3x <-> 2x`) and anti-distortion warp strength
//!   (`igpu_fg::set_agent_control`) so low base-FPS moments never distort moving characters.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Live telemetry fed to the director every HUD sample (~500 ms).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Telemetry {
    pub(crate) base_fps: f64,
    pub(crate) display_fps: f64,
    pub(crate) frame_ms: f64,
    pub(crate) max_ms: f64,
    pub(crate) gpu_pct: u32,
    pub(crate) draws: u64,
    pub(crate) free_ram_gb: f64,
    pub(crate) motion_px: f32,
}

/// Adaptive quality tiers from `Q0` (emergency FPS rescue) to `Q4` (full quality).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub(crate) enum Tier {
    Q0 = 0,
    Q1 = 1,
    Q2 = 2,
    Q3 = 3,
    Q4 = 4,
}

impl Tier {
    pub(crate) fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Q0,
            1 => Self::Q1,
            2 => Self::Q2,
            3 => Self::Q3,
            _ => Self::Q4,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Q0 => "Q0",
            Self::Q1 => "Q1",
            Self::Q2 => "Q2",
            Self::Q3 => "Q3",
            Self::Q4 => "Q4",
        }
    }

    fn down(self, steps: u8) -> Self {
        Self::from_u8((self as u8).saturating_sub(steps))
    }

    fn up(self) -> Self {
        Self::from_u8(((self as u8) + 1).min(4))
    }
}

/// Decision produced by the state machine (testable without D3D12/env globals).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Decision {
    tier: Tier,
    fg_cap: u32,
    warp_strength: f32,
    sharpen: f32,
    tex_max: u32,
    reason: &'static str,
}

struct AgentEngine {
    target_fps: f64,
    base_tex_max: u32,
    tier: Tier,
    ewma_fps: f64,
    initialized: bool,
    below_since: Option<Instant>,
    above_since: Option<Instant>,
    last_change: Instant,
    last_fg_change: Instant,
    last_heartbeat: Instant,
    last_fg_cap: u32,
    last_warp_q: u32,
    last_tex_max: u32,
}

impl AgentEngine {
    fn new(now: Instant, target_fps: f64, initial_tier: Tier, base_tex_max: u32) -> Self {
        Self {
            target_fps: target_fps.clamp(6.0, 60.0),
            base_tex_max,
            tier: initial_tier,
            ewma_fps: target_fps,
            initialized: false,
            below_since: None,
            above_since: None,
            last_change: now,
            last_fg_change: now,
            last_heartbeat: now,
            last_fg_cap: 3,
            last_warp_q: 100,
            last_tex_max: base_tex_max,
        }
    }

    fn evaluate(&mut self, now: Instant, t: Telemetry) -> Option<Decision> {
        if !t.base_fps.is_finite() || t.base_fps <= 0.1 {
            return None;
        }
        // Ignore loading-screen / menu 60+ FPS bursts so we do not immediately jump to Q4 on menus.
        let clamped_fps = t.base_fps.min(self.target_fps * 2.0);
        if !self.initialized {
            self.ewma_fps = clamped_fps;
            self.initialized = true;
        } else {
            self.ewma_fps = self.ewma_fps * 0.65 + clamped_fps * 0.35;
        }

        let low_thresh = self.target_fps * 0.88;
        let crit_thresh = self.target_fps * 0.65;
        let high_thresh = self.target_fps * 1.10;
        let ram_pressure = t.free_ram_gb > 0.01 && t.free_ram_gb < 1.10;
        let ram_critical = t.free_ram_gb > 0.01 && t.free_ram_gb < 0.70;
        let draw_spike = t.draws >= 5200 && self.ewma_fps < self.target_fps;
        let severe_spike = t.max_ms > 210.0 && self.ewma_fps < self.target_fps;

        let mut next_tier = self.tier;
        let mut reason: &'static str = "steady";

        if ram_critical && self.tier > Tier::Q0 {
            next_tier = self.tier.down(2);
            reason = "critical_ram";
            self.below_since = None;
            self.above_since = None;
        } else if self.ewma_fps < crit_thresh && self.tier > Tier::Q0 {
            let since = *self.below_since.get_or_insert(now);
            self.above_since = None;
            if now.duration_since(since) >= Duration::from_millis(1200)
                && now.duration_since(self.last_change) >= Duration::from_millis(1500)
            {
                next_tier = self.tier.down(1);
                reason = "critical_fps_drop";
                self.below_since = None;
            }
        } else if (self.ewma_fps < low_thresh || ram_pressure || severe_spike || draw_spike)
            && self.tier > Tier::Q0
        {
            let since = *self.below_since.get_or_insert(now);
            self.above_since = None;
            if now.duration_since(since) >= Duration::from_millis(1800)
                && now.duration_since(self.last_change) >= Duration::from_millis(2000)
            {
                next_tier = self.tier.down(1);
                reason = if ram_pressure {
                    "ram_pressure"
                } else if draw_spike {
                    "draw_overload"
                } else if severe_spike {
                    "frame_spike"
                } else {
                    "low_fps"
                };
                self.below_since = None;
            }
        } else if self.ewma_fps >= high_thresh && !ram_pressure && t.max_ms < 145.0 && self.tier < Tier::Q4 {
            let since = *self.above_since.get_or_insert(now);
            self.below_since = None;
            if now.duration_since(since) >= Duration::from_secs(5)
                && now.duration_since(self.last_change) >= Duration::from_secs(4)
            {
                next_tier = self.tier.up();
                reason = "fps_headroom_restore";
                self.above_since = None;
            }
        } else {
            self.below_since = None;
            self.above_since = None;
        }

        // Hysteresis-locked 2-state FG control (cooldown 3s) so it NEVER oscillates every second:
        // - Drop 3x -> 2x (warp 0.78) only if base FPS falls sustainably below 7.8.
        // - Restore 2x -> 3x (warp 1.00) once base FPS recovers above 9.2.
        let mut fg_cap = self.last_fg_cap;
        let mut warp_strength = self.last_warp_q as f32 / 100.0;
        let fg_cooled = now.duration_since(self.last_fg_change) >= Duration::from_secs(3);
        if fg_cooled {
            if self.last_fg_cap >= 3 && self.ewma_fps < 7.8 {
                fg_cap = 2;
                warp_strength = 0.78;
            } else if self.last_fg_cap <= 2 && self.ewma_fps >= 9.2 {
                fg_cap = 3;
                warp_strength = 1.00;
            }
        }

        let sharpen = match next_tier {
            Tier::Q4 => 0.46,
            Tier::Q3 => 0.48,
            Tier::Q2 => 0.52,
            Tier::Q1 => 0.56,
            Tier::Q0 => 0.58,
        };
        let tex_max = if ram_pressure || next_tier <= Tier::Q1 {
            self.base_tex_max.min(1024)
        } else {
            self.base_tex_max
        };

        let warp_q = (warp_strength * 100.0).round() as u32;
        let fg_changed = fg_cap != self.last_fg_cap || warp_q != self.last_warp_q;
        let changed = next_tier != self.tier || fg_changed || tex_max != self.last_tex_max;

        if changed {
            if next_tier != self.tier {
                self.tier = next_tier;
                self.last_change = now;
            }
            if fg_changed {
                self.last_fg_change = now;
            }
            self.last_fg_cap = fg_cap;
            self.last_warp_q = warp_q;
            self.last_tex_max = tex_max;
            if reason == "steady" {
                reason = if fg_cap < 3 { "fg_anti_distort" } else { "fg_boost_3x" };
            }
            return Some(Decision {
                tier: self.tier,
                fg_cap,
                warp_strength,
                sharpen,
                tex_max,
                reason,
            });
        }
        None
    }
}

struct GroupHashes {
    cloudbake: Vec<String>,
    fogvol: Vec<String>,
    fog: Vec<String>,
    refl: Vec<String>,
    ao: Vec<String>,
    shadow: Vec<String>,
}

impl GroupHashes {
    fn load(dir: &Path) -> Self {
        let read = |name: &str| -> Vec<String> {
            let p = dir.join(format!("skip_{name}.txt"));
            let Ok(text) = std::fs::read_to_string(&p) else {
                return Vec::new();
            };
            text.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('%') && !l.starts_with('@'))
                .flat_map(|l| l.split(|c: char| !c.is_ascii_alphanumeric()))
                .filter(|w| w.len() == 16 && w.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(str::to_ascii_lowercase)
                .collect()
        };
        Self {
            cloudbake: read("cloudbake"),
            fogvol: read("fogvol"),
            fog: read("fog"),
            refl: read("refl"),
            ao: read("ao"),
            shadow: read("shadow"),
        }
    }

    fn build_skips(&self, tier: Tier) -> HashMap<String, u32> {
        let mut map = HashMap::new();
        let mut insert = |hashes: &[String], cadence: u32| {
            for h in hashes {
                let e = map.entry(h.clone()).or_insert(cadence);
                *e = if *e == 0 || cadence == 0 { 0 } else { (*e).max(cadence) };
            }
        };
        match tier {
            Tier::Q4 => {
                // Full quality: sky, clouds, fog, reflections, AO, shadows all ON (zero flicker).
            }
            Tier::Q3 => {
                // High quality: keep sky, clouds (1/2 bake), fog, water, reflections, AO, shadows ON; drop heavy fogvol.
                insert(&self.cloudbake, 2);
                insert(&self.fogvol, 0);
            }
            Tier::Q2 => {
                // Balanced quality: keep sky, clouds (1/3 bake), fog, water, reflections, shadows ON; drop fogvol & AO (no %2 flicker).
                insert(&self.cloudbake, 3);
                insert(&self.fogvol, 0);
                insert(&self.ao, 0);
            }
            Tier::Q1 => {
                // Fast quality: keep sky, clouds (1/4 bake), fog, water, vehicle reflections & shadows ON; drop fogvol & AO (zero flicker).
                insert(&self.cloudbake, 4);
                insert(&self.fogvol, 0);
                insert(&self.ao, 0);
            }
            Tier::Q0 => {
                // Turbo rescue: keeps sky, clouds (1/4 bake), fog, water, vehicle reflections & probes ON; drops fogvol, AO & shadows (zero flicker).
                insert(&self.cloudbake, 4);
                insert(&self.fogvol, 0);
                insert(&self.ao, 0);
                insert(&self.shadow, 0);
            }
        }
        map
    }

    fn total_hashes(&self) -> usize {
        self.cloudbake.len()
            + self.fogvol.len()
            + self.fog.len()
            + self.refl.len()
            + self.ao.len()
            + self.shadow.len()
    }
}

struct RuntimeAgent {
    engine: AgentEngine,
    groups: GroupHashes,
}

static ENABLED: OnceLock<bool> = OnceLock::new();
static CURRENT_TIER: AtomicU8 = AtomicU8::new(3);
static CURRENT_FG_CAP: AtomicU32 = AtomicU32::new(3);
static STATE: OnceLock<Mutex<RuntimeAgent>> = OnceLock::new();

/// Whether the live Quality & Performance Director is active (`VICTORY_AGENT=1`).
pub(crate) fn enabled() -> bool {
    *ENABLED.get_or_init(|| std::env::var_os("VICTORY_AGENT").is_some_and(|v| v == "1"))
}

/// Active tier for the compact HUD badge (`Q0..Q4`).
pub(crate) fn current_tier() -> Tier {
    Tier::from_u8(CURRENT_TIER.load(Ordering::Relaxed))
}

/// Current FG cap chosen by the agent (`2` or `3`).
pub(crate) fn current_fg_cap() -> u32 {
    CURRENT_FG_CAP.load(Ordering::Relaxed)
}

fn init_state() -> Mutex<RuntimeAgent> {
    let target_fps = std::env::var("VICTORY_AGENT_TARGET_FPS")
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 6.0)
        .unwrap_or(12.0);
    let base_tex_max = std::env::var("VICTORY_TEXTURE_MAX")
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|&v| v >= 256)
        .unwrap_or(2048);
    let initial_tier = match std::env::var("VICTORY_AGENT_START_TIER").ok().as_deref().map(str::trim) {
        Some("0" | "Q0") => Tier::Q0,
        Some("1" | "Q1") => Tier::Q1,
        Some("2" | "Q2") => Tier::Q2,
        Some("4" | "Q4") => Tier::Q4,
        _ => Tier::Q3,
    };
    let skip_dir = std::env::var_os("VICTORY_AGENT_SKIP_DIR").unwrap_or_default();
    let groups = GroupHashes::load(Path::new(&skip_dir));
    CURRENT_TIER.store(initial_tier as u8, Ordering::Relaxed);
    tracing::info!(
        target: "victory_gpu::director",
        target_fps,
        start_tier = initial_tier.label(),
        group_hashes = groups.total_hashes(),
        base_tex_max,
        "Live Quality & Performance Agent active"
    );
    let skips = groups.build_skips(initial_tier);
    crate::pipeline::set_agent_skips(skips);
    Mutex::new(RuntimeAgent {
        engine: AgentEngine::new(Instant::now(), target_fps, initial_tier, base_tex_max),
        groups,
    })
}

/// Feeds live telemetry from `panel.rs` (~2 Hz) and applies any real-time adjustments.
pub(crate) fn tick(t: Telemetry) {
    if !enabled() {
        return;
    }
    let now = Instant::now();
    let state = STATE.get_or_init(init_state);
    let Ok(mut guard) = state.lock() else {
        return;
    };
    let prev_tier = guard.engine.tier;
    if let Some(d) = guard.engine.evaluate(now, t) {
        CURRENT_TIER.store(d.tier as u8, Ordering::Relaxed);
        CURRENT_FG_CAP.store(d.fg_cap, Ordering::Relaxed);
        if d.tier != prev_tier {
            let skips = guard.groups.build_skips(d.tier);
            crate::pipeline::set_agent_skips(skips);
        }
        crate::igpu_fg::set_agent_control(d.fg_cap, d.warp_strength);
        crate::compose::set_live_sharpen(d.sharpen);
        crate::resource::set_live_max(d.tex_max);
        tracing::info!(
            target: "victory_gpu::director",
            from = prev_tier.label(),
            to = d.tier.label(),
            reason = d.reason,
            base_fps = format_args!("{:.1}", t.base_fps),
            ewma_fps = format_args!("{:.1}", guard.engine.ewma_fps),
            disp_fps = format_args!("{:.1}", t.display_fps),
            draws = t.draws,
            gpu_pct = t.gpu_pct,
            free_ram_gb = format_args!("{:.2}", t.free_ram_gb),
            motion_px = format_args!("{:.1}", t.motion_px),
            fg_cap = d.fg_cap,
            warp = format_args!("{:.2}", d.warp_strength),
            tex_max = d.tex_max,
            "AGENT decision applied live"
        );
        guard.engine.last_heartbeat = now;
    } else if now.duration_since(guard.engine.last_heartbeat) >= Duration::from_secs(10) {
        guard.engine.last_heartbeat = now;
        tracing::info!(
            target: "victory_gpu::director",
            tier = guard.engine.tier.label(),
            base_fps = format_args!("{:.1}", t.base_fps),
            ewma_fps = format_args!("{:.1}", guard.engine.ewma_fps),
            disp_fps = format_args!("{:.1}", t.display_fps),
            frame_ms = format_args!("{:.0}", t.frame_ms),
            draws = t.draws,
            gpu_pct = t.gpu_pct,
            free_ram_gb = format_args!("{:.2}", t.free_ram_gb),
            fg_cap = guard.engine.last_fg_cap,
            "AGENT telemetry steady"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(base_fps: f64, free_ram_gb: f64, max_ms: f64) -> Telemetry {
        Telemetry {
            base_fps,
            display_fps: base_fps * 3.0,
            frame_ms: 1000.0 / base_fps.max(1.0),
            max_ms,
            gpu_pct: 80,
            draws: 2200,
            free_ram_gb,
            motion_px: 12.0,
        }
    }

    #[test]
    fn steps_down_on_low_fps_and_restores_with_hysteresis() {
        let t0 = Instant::now();
        let mut eng = AgentEngine::new(t0, 12.0, Tier::Q3, 2048);

        // Brief single dip must NOT drop the quality tier or oscillate FG immediately.
        assert!(eng.evaluate(t0 + Duration::from_millis(500), sample(9.5, 3.0, 110.0)).is_none());
        assert_eq!(eng.tier, Tier::Q3);

        // Sustained low FPS (~6.5 FPS < 65% of 12) drops smoothly to Q1 and caps FG to 2x after 3s cooldown.
        let mut dropped = None;
        for step in 1..=10 {
            let now = t0 + Duration::from_millis(500 * (step + 1));
            if let Some(d) = eng.evaluate(now, sample(6.5, 3.0, 160.0)) {
                dropped = Some(d);
            }
        }
        let d = dropped.expect("expected agent step-down on 6.5 FPS");
        assert!(d.tier <= Tier::Q1, "expected <= Q1, got {:?}", d.tier);
        assert_eq!(d.fg_cap, 2, "expected FG capped to 2x at 6.5 base FPS");
        assert!(d.warp_strength < 0.85, "expected softer warp at low FPS");

        // Recovering to 15 FPS must NOT immediately bounce back (hysteresis 6s).
        let t_rec = t0 + Duration::from_secs(7);
        let _ = eng.evaluate(t_rec, sample(15.0, 3.5, 70.0));
        let tier_after_1s = eng.tier;
        let _ = eng.evaluate(t_rec + Duration::from_secs(2), sample(15.0, 3.5, 70.0));
        assert_eq!(eng.tier, tier_after_1s, "should wait 6s headroom before restoring tier");

        // After 7s+ of steady 15 FPS, agent restores 1 tier up and re-enables FG 3x.
        let mut restored = None;
        for step in 1..=20 {
            let now = t_rec + Duration::from_millis(500 * step);
            if let Some(d) = eng.evaluate(now, sample(15.0, 3.5, 70.0)) {
                restored = Some(d);
            }
        }
        let r = restored.expect("expected tier restore after sustained headroom");
        assert!(r.tier > tier_after_1s);
        assert_eq!(r.fg_cap, 3);
        assert!((r.warp_strength - 1.0).abs() < 1e-4);
    }

    #[test]
    fn drops_immediately_on_critical_ram_pressure() {
        let t0 = Instant::now();
        let mut eng = AgentEngine::new(t0, 12.0, Tier::Q3, 2048);
        let d = eng
            .evaluate(t0 + Duration::from_millis(500), sample(11.0, 0.65, 95.0))
            .expect("expected immediate rescue on critical RAM");
        assert_eq!(d.tier, Tier::Q1);
        assert_eq!(d.tex_max, 1024);
    }
}
