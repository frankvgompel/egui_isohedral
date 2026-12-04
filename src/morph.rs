//! Shape morph: when the theme changes, the tiles move to a shape picked from the colours of
//! the new theme, in step with the colour animation of egui_colors. The drama sets how much
//! moves.

use crate::prototile::{self, Edges};
use crate::render::Pose;
use crate::tactile::{IsohedralTiling, NUM_TILING_TYPES};
use eframe::egui;
use egui_colors::{Colorix, Theme, tokens::ColorTokens};
use rand::{SeedableRng, rngs::SmallRng};
use std::f32::consts::{PI, TAU};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Duration of both the colour animation and the shape morph, in seconds.
pub const ANIM_TIME: f32 = 2.0;

/// What a theme change does to the tiles, from little to much; see `describe`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drama {
    #[default]
    Calm,
    Bold,
    Spin,
    Shuffle,
}

impl Drama {
    pub const ALL: [Drama; 4] = [Drama::Calm, Drama::Bold, Drama::Spin, Drama::Shuffle];

    pub fn name(self) -> &'static str {
        match self {
            Drama::Calm => "calm",
            Drama::Bold => "bold",
            Drama::Spin => "spin",
            Drama::Shuffle => "shuffle",
        }
    }

    /// What happens on a theme change, for the tooltip of the slider.
    pub fn describe(self) -> &'static str {
        match self {
            Drama::Calm => "The shape glides to a nearby one, picked by the colours",
            Drama::Bold => "The shape glides further, and the edges glide to new curves",
            Drama::Spin => "As bold, while every tile spins once, shrinking and growing back",
            Drama::Shuffle => "The tiles spin away, and another type in other colours spins in",
        }
    }

    /// How far the parameters may move from their defaults: half of this either way.
    fn reach(self) -> f32 {
        match self {
            Drama::Calm => 0.3,
            _ => 0.8,
        }
    }
}

#[derive(Default)]
pub struct Morph {
    /// Theme and dark mode of the last frame; any change starts a morph.
    seen: Option<(Theme, bool)>,
    run: Option<Run>,
}

/// A running morph.
struct Run {
    drama: Drama,
    /// Parameters at the start and at the end.
    params: Option<([f32; 6], [f32; 6])>,
    /// Edges at the start, conformed to those at the end, and at the end.
    edges: Option<(Edges, Edges)>,
    /// Whether a shuffle has asked for the next type yet.
    shuffled: bool,
}

/// What a frame of the morph asks of the app, besides the parameters and edges it sets.
#[derive(Debug, Default)]
pub struct Step {
    pub pose: Pose,
    /// A shuffle is halfway, with the tiles at their smallest: time for the next type.
    pub shuffle: bool,
}

impl Morph {
    /// Starts a morph with `drama` when the theme changed (random button, dropdown or
    /// light/dark toggle) and advances a running one. A new change restarts from the current
    /// shape.
    pub fn step(
        &mut self,
        ctx: &egui::Context,
        colorix: &Colorix,
        drama: Drama,
        tiling: &mut IsohedralTiling,
        edges: &mut Edges,
    ) -> Step {
        let id = egui::Id::unique("shape morph");
        let key = (*colorix.theme(), colorix.dark_mode());
        if self.seen.replace(key).is_some_and(|seen| seen != key) {
            self.run = Run::new(drama, tiling, edges, &colorix.tokens);
            ctx.animate_value_with_time(id, 0.0, 0.0);
        }
        let Some(run) = &mut self.run else {
            return Step::default();
        };
        let s = ctx.animate_value_with_time(id, 1.0, ANIM_TIME);
        let e = s * s * (3.0 - 2.0 * s);
        if let Some((from, to)) = run.params {
            tiling.set_parameters(&lerp(from, to, e));
        }
        if let Some((from, to)) = &run.edges {
            *edges = prototile::blend(from, to, e);
        }
        let shuffle = run.drama == Drama::Shuffle && e >= 0.5 && !run.shuffled;
        run.shuffled |= shuffle;
        let step = Step {
            pose: run.pose(e),
            shuffle,
        };
        if s >= 1.0 {
            self.run = None;
        }
        step
    }

    /// Ends a running morph, e.g. when the user takes over the parameters, the edges or the
    /// tiling type.
    pub fn stop(&mut self) {
        self.run = None;
    }
}

impl Run {
    /// What a theme change with `drama` sets in motion; nothing when nothing would move.
    fn new(
        drama: Drama,
        tiling: &IsohedralTiling,
        edges: &Edges,
        tokens: &ColorTokens,
    ) -> Option<Self> {
        let glide = drama != Drama::Shuffle; // a shuffle replaces the tiling halfway
        let params = (glide && tiling.num_params() > 0).then(|| {
            let from = tiling.parameters();
            (from, target(tiling, from, tokens, drama.reach()))
        });
        let edges = matches!(drama, Drama::Bold | Drama::Spin).then(|| {
            // curves that fit the parameters at the end
            let mut end = tiling.clone();
            if let Some((_, to)) = params {
                end.set_parameters(&to);
            }
            let to = theme_edges(&end, tokens);
            (prototile::conform(tiling, edges, &to), to)
        });
        let spins = matches!(drama, Drama::Spin | Drama::Shuffle);
        (params.is_some() || edges.is_some() || spins).then_some(Run {
            drama,
            params,
            edges,
            shuffled: false,
        })
    }

    /// The tiles at eased time `e`: a spin shrinks them to 40 % halfway, a shuffle to
    /// nothing, and both turn them once.
    fn pose(&self, e: f32) -> Pose {
        match self.drama {
            Drama::Calm | Drama::Bold => Pose::REST,
            Drama::Spin => Pose {
                scale: 1.0 - 0.6 * (PI * e).sin(),
                turn: TAU * e,
            },
            Drama::Shuffle => Pose {
                scale: (PI * e).cos().abs(),
                turn: TAU * e,
            },
        }
    }
}

/// A seed from `salt` and two colours of the theme.
fn theme_seed(tokens: &ColorTokens, salt: impl Hash) -> u64 {
    let mut seed = DefaultHasher::new();
    (
        salt,
        tokens.app_background(),
        tokens.hovered_ui_element_border(),
    )
        .hash(&mut seed);
    seed.finish()
}

/// The curved edges the theme picks for `tiling`: the same ones every time.
pub fn theme_edges(tiling: &IsohedralTiling, tokens: &ColorTokens) -> Edges {
    let mut rng = SmallRng::seed_from_u64(theme_seed(tokens, tiling.tiling_type()));
    prototile::curved_edges(tiling, &mut rng)
}

/// The tiling type a shuffle moves to: picked by the theme, never `current`.
pub fn shuffled_type(tokens: &ColorTokens, current: usize) -> usize {
    let k = (theme_seed(tokens, "shuffle") % (NUM_TILING_TYPES as u64 - 1)) as usize;
    k + usize::from(k >= current)
}

/// The shape a theme morphs to: every parameter at its default ± `reach` / 2 (within the
/// slider range), steered by a colour channel of the theme (the tokens the earlier animation
/// used). Pulled towards the defaults while the lattice cell would shrink below a quarter of
/// its default size anywhere on the way, because then the view runs out of tiles to draw.
/// Overlapping shapes are allowed.
fn target(tiling: &IsohedralTiling, from: [f32; 6], tokens: &ColorTokens, reach: f32) -> [f32; 6] {
    let (a, b) = (tokens.hovered_ui_element_border(), tokens.app_background());
    let steer = [a.r(), a.g(), a.b(), b.r(), b.g(), b.b()].map(|c| f32::from(c) / 255.0 - 0.5);
    let defaults = tiling.default_parameters();
    let mut probe = tiling.clone();
    let mut cell = |params: [f32; 6]| {
        probe.set_parameters(&params);
        probe.t1().perp_dot(*probe.t2()).abs()
    };
    let min_cell = 0.25 * cell(defaults);
    let mut amp = reach;
    loop {
        let to = std::array::from_fn(|i| (defaults[i] + amp * steer[i]).clamp(0.0, 2.0));
        let open = (0..=8).all(|k| cell(lerp(from, to, k as f32 / 8.0)) >= min_cell);
        if open || amp < 0.01 {
            return to;
        }
        amp *= 0.5;
    }
}

fn lerp(a: [f32; 6], b: [f32; 6], t: f32) -> [f32; 6] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tactile::get_tiling_type;
    use egui_colors::utils;

    fn cell(t: &IsohedralTiling, params: [f32; 6]) -> f32 {
        let mut t = t.clone();
        t.set_parameters(&params);
        t.t1().perp_dot(*t.t2()).abs()
    }

    /// Tokens of every preset theme, light and dark.
    fn all_tokens() -> Vec<ColorTokens> {
        let ctx = egui::Context::default();
        let mut tokens = vec![];
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            ctx.set_theme(theme);
            tokens.extend(
                utils::THEMES
                    .iter()
                    .map(|&th| Colorix::global(&ctx, th).tokens),
            );
        }
        tokens
    }

    /// For every tiling type, every preset theme and both reaches, the target keeps the
    /// lattice open on the way from the defaults, stays within reach of them and within the
    /// slider range, and differs per theme.
    #[test]
    fn targets_keep_the_lattice_open() {
        let tokens = all_tokens();
        for n in 0..81 {
            let t = IsohedralTiling::new(get_tiling_type(n));
            let d = t.default_parameters();
            for drama in [Drama::Calm, Drama::Bold] {
                let reach = drama.reach();
                let targets: Vec<_> = tokens.iter().map(|tk| target(&t, d, tk, reach)).collect();
                for to in &targets {
                    let open = |k| cell(&t, lerp(d, *to, k as f32 / 8.0)) >= 0.25 * cell(&t, d);
                    assert!((0..=8).all(open));
                    assert!((0..6).all(|i| (to[i] - d[i]).abs() <= reach / 2.0 + 1e-6));
                    assert!(to.iter().all(|p| (0.0..=2.0).contains(p)));
                }
                if t.num_params() > 0 {
                    let differ = targets.windows(2).any(|w| w[0] != w[1]);
                    assert!(differ, "{}", t.tiling_type());
                }
            }
        }
    }

    /// A shuffle never stays on the current type.
    #[test]
    fn shuffles_move_on() {
        for tokens in all_tokens() {
            for current in 0..NUM_TILING_TYPES {
                let next = shuffled_type(&tokens, current);
                assert!(next != current && next < NUM_TILING_TYPES);
            }
        }
    }

    /// Runs a theme change from SEVENTIES to WARM with `drama` on type `n`, frame by frame at
    /// 60 fps, from straight edges; returns the steps, the tiling and edges at the end, and
    /// the tokens of the new theme.
    fn run(drama: Drama, n: usize) -> (Vec<Step>, IsohedralTiling, Edges, ColorTokens) {
        let ctx = egui::Context::default();
        let mut colorix = Colorix::global(&ctx, utils::SEVENTIES)
            .animated()
            .set_time(ANIM_TIME);
        let mut tiling = IsohedralTiling::new(get_tiling_type(n));
        let mut edges = prototile::default_edges(&tiling);
        let mut morph = Morph::default();
        let mut steps = vec![];
        for frame in 0..200 {
            if frame == 1 {
                colorix.update_theme(&ctx, utils::WARM);
            }
            let input = egui::RawInput {
                time: Some(frame as f64 / 60.0),
                ..Default::default()
            };
            crate::app::run_frame(&ctx, input, |ui| {
                steps.push(morph.step(ui, &colorix, drama, &mut tiling, &mut edges));
            });
        }
        (steps, tiling, edges, colorix.tokens)
    }

    /// A calm theme change glides the parameters smoothly to the target in about `ANIM_TIME`
    /// and leaves the edges and the pose alone; a second change restarts from the current
    /// shape; `stop` ends the morph.
    #[test]
    fn calm_glides_smoothly() {
        let ctx = egui::Context::default();
        let mut colorix = Colorix::global(&ctx, utils::SEVENTIES)
            .animated()
            .set_time(ANIM_TIME);
        let mut tiling = IsohedralTiling::new(get_tiling_type(0));
        let mut edges = prototile::default_edges(&tiling);
        let mut morph = Morph::default();
        let mut time = 0.0;
        let mut frame = |colorix: &Colorix, tiling: &mut _, edges: &mut _, morph: &mut Morph| {
            time += 1.0 / 60.0;
            let input = egui::RawInput {
                time: Some(time),
                ..Default::default()
            };
            let mut step = Step::default();
            crate::app::run_frame(&ctx, input, |ui| {
                step = morph.step(ui, colorix, Drama::Calm, tiling, edges);
            });
            step
        };
        frame(&colorix, &mut tiling, &mut edges, &mut morph);
        colorix.update_theme(&ctx, utils::WARM);
        let (start, mut frames, mut largest) = (tiling.parameters(), 0, 0.0f32);
        loop {
            let before = tiling.parameters();
            let step = frame(&colorix, &mut tiling, &mut edges, &mut morph);
            assert!(step.pose == Pose::REST && !step.shuffle);
            let change = (0..6).map(|i| (tiling.parameters()[i] - before[i]).abs());
            largest = largest.max(change.fold(0.0, f32::max));
            frames += 1;
            if morph.run.is_none() || frames == 1000 {
                break;
            }
        }
        assert!((115..=125).contains(&frames), "{frames} frames");
        assert!(largest < 0.01, "largest step {largest}");
        let end = tiling.parameters();
        let to = target(&tiling, start, &colorix.tokens, Drama::Calm.reach());
        assert!(
            (0..6).all(|i| (end[i] - to[i]).abs() < 1e-6),
            "{end:?} != {to:?}"
        );
        assert_eq!(edges, prototile::default_edges(&tiling));

        colorix.update_theme(&ctx, utils::COOL);
        frame(&colorix, &mut tiling, &mut edges, &mut morph);
        assert!(morph.run.is_some());
        morph.stop();
        frame(&colorix, &mut tiling, &mut edges, &mut morph);
        assert!(morph.run.is_none());
    }

    /// Bold also glides the edges, from straight to the curves of the new theme; spin turns
    /// the tiles once while they shrink to 40 % and grow back; a shuffle asks for the next type
    /// exactly once, halfway, when the tiles have shrunk to nothing, and moves no parameters.
    #[test]
    fn dramas() {
        let (steps, tiling, edges, tokens) = run(Drama::Bold, 3);
        assert!(steps.iter().all(|s| s.pose == Pose::REST && !s.shuffle));
        assert_eq!(edges, theme_edges(&tiling, &tokens));
        assert_ne!(edges, prototile::default_edges(&tiling));
        let start = IsohedralTiling::new(get_tiling_type(3)).parameters();
        assert_eq!(tiling.parameters(), target(&tiling, start, &tokens, 0.8));

        let (steps, ..) = run(Drama::Spin, 3);
        let smallest = steps.iter().map(|s| s.pose.scale).fold(1.0, f32::min);
        assert!((smallest - 0.4).abs() < 0.01, "{smallest}");
        let turns: Vec<f32> = steps.iter().map(|s| s.pose.turn).collect();
        assert!(turns.iter().copied().fold(0.0, f32::max) > TAU - 0.01);
        assert_eq!(steps.last().unwrap().pose, Pose::REST);

        let (steps, tiling, edges, _) = run(Drama::Shuffle, 3);
        let halfway: Vec<&Step> = steps.iter().filter(|s| s.shuffle).collect();
        assert_eq!(halfway.len(), 1);
        assert!(halfway[0].pose.scale < 0.05, "{:?}", halfway[0].pose);
        let start = IsohedralTiling::new(get_tiling_type(3));
        assert_eq!(tiling.parameters(), start.parameters());
        assert_eq!(edges, prototile::default_edges(&start));
    }
}
