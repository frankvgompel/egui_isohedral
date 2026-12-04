//! The tiling view: the prototile is tessellated once and every tile is an affine copy of it,
//! shown in an `egui::Scene` for panning and zooming.

use crate::geom::{Affine2, Vec2, centroid, vec2};
use crate::prototile::{self, EdgeStyle, SEGMENTS};
use crate::tactile::IsohedralTiling;
use eframe::egui::{self, Color32, Mesh, Pos2, Rangef, Rect, Shape, Ui, epaint::Vertex};
use lyon::math::point;
use lyon::path::Path;
use lyon::tessellation::{
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, LineJoin, StrokeOptions,
    StrokeTessellator, StrokeVertex, VertexBuffers,
};

/// Scene points per tiling unit at zoom 1.
const UNIT: f32 = 100.0;
/// Outline width in screen points at zoom 1 and above; zoomed out, lines shrink with the tiles.
const LINE_PX: f32 = 5.0;
/// Above this estimated number of vertices (all fills and outlines) nothing is drawn: about
/// 20 000 tiles with straight edges, fewer with curved ones.
const MAX_VERTICES: f32 = 1_000_000.0;
/// Zoom limits of the view.
const ZOOM_RANGE: Rangef = Rangef {
    min: 0.1,
    max: 10.0,
};

pub struct Palette {
    pub tiles: [Color32; 3],
    pub line: Color32,
}

/// How every tile is shown relative to its place in the tiling: scaled and turned about its
/// own centre. Animations use it; at rest the tiles fit together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub scale: f32,
    /// Radians, counter-clockwise in tile coordinates: mirrored tiles turn the other way.
    pub turn: f32,
}

impl Pose {
    pub const REST: Pose = Pose {
        scale: 1.0,
        turn: 0.0,
    };
}

impl Default for Pose {
    fn default() -> Self {
        Self::REST
    }
}

/// What the controls should mention about the tiling view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The prototile crosses itself, so copies overlap: drawn, but not a true tiling.
    Overlap,
    /// The visible area would need about this many tiles, with more than `MAX_VERTICES`
    /// vertices: not drawn.
    TooMany(usize),
}

impl std::fmt::Display for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Notice::Overlap => write!(f, "The tiles overlap: not a true tiling"),
            Notice::TooMany(n) => write!(f, "Too many tiles to draw (~{n}), zoom in"),
        }
    }
}

/// State of the tiling view.
#[derive(Default)]
pub struct TilingView {
    /// Visible part of the scene, kept between frames.
    scene_rect: Option<Rect>,
    mesh: TileMesh,
    /// What to mention about the last frame, if anything.
    pub notice: Option<Notice>,
}

impl TilingView {
    /// Shows the tiling in a pannable, zoomable scene that fills the rest of `ui`, with curved
    /// edges flattened for the zoom and every tile in `pose`. An invalid prototile (see
    /// `prototile::is_valid`) is drawn as well, with a notice that tiles overlap.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        tiling: &IsohedralTiling,
        edges: &[Vec<Vec2>],
        style: EdgeStyle,
        palette: &Palette,
        pose: Pose,
    ) {
        let outline = prototile::outline(tiling, edges, style.segments(SEGMENTS));
        let valid = prototile::is_valid(tiling, &outline);
        // first frame: zoom 1 with the tiling origin in the centre
        let scene_rect = (self.scene_rect)
            .get_or_insert_with(|| Rect::from_center_size(Pos2::ZERO, ui.available_size()));
        let notice = egui::Scene::new()
            .zoom_range(ZOOM_RANGE)
            .show(ui, scene_rect, |ui| {
                let to_screen = ui.ctx().layer_transform_to_global(ui.layer_id());
                let zoom = to_screen.map_or(1.0, |t| t.scaling);
                let outline = prototile::outline(tiling, edges, style.segments(segments(zoom)));
                self.mesh.update(outline, zoom);
                let max_tiles = MAX_VERTICES / self.mesh.vertices().max(1) as f32;
                let visible = ui.clip_rect();
                let (min, max) = match region(tiling, &self.mesh.outline, visible, max_tiles) {
                    Ok(bounds) => bounds,
                    Err(estimate) => return Some(Notice::TooMany(estimate)),
                };
                let to_scene = Affine2::from_scale(Vec2::splat(UNIT));
                let tiles = self
                    .mesh
                    .instances(tiling, min, max, to_scene, palette, pose);
                ui.painter().add(Shape::mesh(tiles));
                (!valid).then_some(Notice::Overlap)
            })
            .inner;
        if notice != self.notice {
            self.notice = notice;
            ui.ctx().request_repaint(); // the controls already showed the old state this frame
        }
    }

    /// Zooms by `factor` (above 1: closer) around the centre of the view; the scene keeps the
    /// result within `ZOOM_RANGE`.
    pub fn zoom(&mut self, factor: f32) {
        if let Some(rect) = &mut self.scene_rect {
            *rect = Rect::from_center_size(rect.center(), rect.size() / factor);
        }
    }
}

/// Segments per span of a curved edge at `zoom`: four at zoom 1, where a span is a few
/// dozen points long, and in step with the size of a tile on screen.
fn segments(zoom: f32) -> usize {
    ((4.0 * zoom).round() as usize).clamp(2, 32)
}

/// Region (tiling units) whose tiles cover `visible` (scene points), widened by the reach of a
/// tile plus one lattice cell; or the estimated number of tiles if that exceeds `max_tiles`.
fn region(
    tiling: &IsohedralTiling,
    outline: &[Vec2],
    visible: Rect,
    max_tiles: f32,
) -> Result<(Vec2, Vec2), usize> {
    let (t1, t2) = (*tiling.t1(), *tiling.t2());
    let margin = reach(tiling, outline) + t1.length() + t2.length();
    let min = vec2(visible.min.x, visible.min.y) / UNIT - margin;
    let max = vec2(visible.max.x, visible.max.y) / UNIT + margin;
    let size = max - min;
    let estimate = size.x * size.y / t1.perp_dot(t2).abs() * tiling.num_aspects() as f32;
    if estimate > max_tiles || estimate.is_nan() {
        return Err(estimate.min(1e9) as usize);
    }
    Ok((min, max))
}

/// Largest distance from a tile's lattice point to its outline, over all aspects.
fn reach(tiling: &IsohedralTiling, outline: &[Vec2]) -> f32 {
    (0..tiling.num_aspects())
        .flat_map(|a| {
            let m = *tiling.aspect_transform(a);
            outline.iter().map(move |&p| m.transform_point2(p).length())
        })
        .fold(0.0, f32::max)
}

type Buffers = VertexBuffers<Vec2, u32>;

/// The prototile tessellated in tiling units; rebuilt only when its input changes.
#[derive(Default)]
pub struct TileMesh {
    outline: Vec<Vec2>,
    /// Zoom the outline stroke was built for.
    zoom: f32,
    /// Centre of the tile, which a `Pose` turns about.
    centre: Vec2,
    fill: Buffers,
    line: Buffers,
}

impl TileMesh {
    /// Rebuilds the fill and the outline stroke if the outline or the zoom changed.
    pub fn update(&mut self, outline: Vec<Vec2>, zoom: f32) {
        if outline == self.outline && zoom == self.zoom {
            return;
        }
        self.fill.clear();
        self.line.clear();
        if let Some(path) = closed_path(&outline) {
            let line_options = StrokeOptions::default()
                .with_line_width(LINE_PX / (UNIT * zoom.max(1.0)))
                .with_line_join(LineJoin::Round)
                .with_tolerance(0.25 / (UNIT * zoom)); // a quarter of a screen point
            let fill = FillTessellator::new().tessellate_path(
                &path,
                &FillOptions::default(),
                &mut BuffersBuilder::new(&mut self.fill, |v: FillVertex| to_vec2(v.position())),
            );
            let line = StrokeTessellator::new().tessellate_path(
                &path,
                &line_options,
                &mut BuffersBuilder::new(&mut self.line, |v: StrokeVertex| to_vec2(v.position())),
            );
            if fill.is_err() || line.is_err() {
                // draw nothing rather than half a tile
                self.fill.clear();
                self.line.clear();
            }
        }
        self.centre = centroid(&outline);
        self.outline = outline;
        self.zoom = zoom;
    }

    /// Vertices of one tile: fill and outline.
    fn vertices(&self) -> usize {
        self.fill.vertices.len() + self.line.vertices.len()
    }

    /// One copy of the fill, mapped by `m` from tiling units to points.
    pub fn fill_mesh(&self, m: Affine2, color: Color32) -> Mesh {
        let mut mesh = Mesh::default();
        push(&mut mesh, &self.fill, m, color);
        mesh
    }

    /// All tiles in the region `min..max` (tiling units) as one mesh in scene points, stacked
    /// tile by tile: its fill, then its outline, in `pose`. Where copies overlap, a later tile
    /// covers an earlier one like a paper cut-out; in a true tiling every edge still ends up
    /// whole.
    fn instances(
        &self,
        tiling: &IsohedralTiling,
        min: Vec2,
        max: Vec2,
        to_scene: Affine2,
        palette: &Palette,
        pose: Pose,
    ) -> Mesh {
        let c = self.centre;
        let turned =
            Affine2::from_scale_angle_translation(Vec2::splat(pose.scale), pose.turn, Vec2::ZERO);
        let posed = Affine2::from_translation(c) * turned * Affine2::from_translation(-c);
        let mut mesh = Mesh::default();
        for tile in tiling.fill_region(min.x, min.y, max.x, max.y).iter() {
            let m = to_scene * tile.transform * posed;
            let colour = palette.tiles[tiling.colour(tile.t1, tile.t2, tile.aspect)];
            push(&mut mesh, &self.fill, m, colour);
            push(&mut mesh, &self.line, m, palette.line);
        }
        mesh
    }
}

fn push(dst: &mut Mesh, src: &Buffers, m: Affine2, color: Color32) {
    let base = dst.vertices.len() as u32;
    dst.indices.extend(src.indices.iter().map(|&i| base + i));
    dst.vertices.extend(src.vertices.iter().map(|&v| {
        let p = m.transform_point2(v);
        Vertex {
            pos: Pos2::new(p.x, p.y),
            uv: egui::epaint::WHITE_UV,
            color,
        }
    }));
}

fn closed_path(points: &[Vec2]) -> Option<Path> {
    let (first, rest) = points.split_first()?;
    let mut builder = Path::builder();
    builder.begin(point(first.x, first.y));
    for p in rest {
        builder.line_to(point(p.x, p.y));
    }
    builder.close();
    Some(builder.build())
}

fn to_vec2(p: lyon::math::Point) -> Vec2 {
    vec2(p.x, p.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::inside;
    use crate::prototile::{default_edges, outline};
    use crate::tactile::get_tiling_type;

    /// The tiles of `region` leave no gaps along the border of the visible rectangle, for every
    /// tiling type, both around the origin and in a panned, zoomed-out view.
    #[test]
    fn region_covers_visible_border() {
        let views = [
            Rect::from_center_size(Pos2::ZERO, egui::vec2(1600.0, 1000.0)),
            Rect::from_center_size(Pos2::new(5000.0, -3000.0), egui::vec2(4000.0, 2500.0)),
        ];
        for n in 0..81 {
            let t = IsohedralTiling::new(get_tiling_type(n));
            let o = outline(&t, &default_edges(&t), SEGMENTS);
            for visible in views {
                let (min, max) = region(&t, &o, visible, f32::INFINITY).expect("no limit");
                let tiles: Vec<Vec<Vec2>> = t
                    .fill_region(min.x, min.y, max.x, max.y)
                    .iter()
                    .map(|tile| {
                        o.iter()
                            .map(|&p| tile.transform.transform_point2(p))
                            .collect()
                    })
                    .collect();
                let a = vec2(visible.min.x, visible.min.y) / UNIT;
                let b = vec2(visible.max.x, visible.max.y) / UNIT;
                for k in 0..=40 {
                    let f = k as f32 / 40.0;
                    let x = a.x + f * (b.x - a.x);
                    let y = a.y + f * (b.y - a.y);
                    for p in [vec2(x, a.y), vec2(x, b.y), vec2(a.x, y), vec2(b.x, y)] {
                        let p = p + vec2(1e-3, 1e-3); // avoid sampling exactly on a tile edge
                        assert!(
                            tiles.iter().any(|tile| inside(p, tile)),
                            "{}: gap at {p} in view {visible:?}",
                            t.tiling_type()
                        );
                    }
                }
            }
        }
    }

    /// A nearly degenerate lattice is reported instead of drawn (IH68 at v0 = 0.2365).
    #[test]
    fn degenerate_lattice_is_not_drawn() {
        let mut t = IsohedralTiling::new(get_tiling_type(61));
        assert_eq!(t.tiling_type().to_string(), "IH68");
        t.set_parameters(&[0.2365, 0.0, 0.0, 0.0, 0.0, 0.0]);
        let o = outline(&t, &default_edges(&t), SEGMENTS);
        let mut mesh = TileMesh::default();
        mesh.update(o.clone(), 1.0);
        let max_tiles = MAX_VERTICES / mesh.vertices() as f32;
        let visible = Rect::from_center_size(Pos2::ZERO, egui::vec2(1600.0, 1000.0));
        assert!(matches!(region(&t, &o, visible, max_tiles), Err(n) if n as f32 > max_tiles));
    }

    /// `zoom` scales the view about its centre, and the scene keeps the zoom within
    /// `ZOOM_RANGE`.
    #[test]
    fn zoom_keeps_the_centre_and_the_range() {
        let ctx = egui::Context::default();
        let t = IsohedralTiling::new(get_tiling_type(0));
        let edges = default_edges(&t);
        let palette = Palette {
            tiles: [Color32::GRAY; 3],
            line: Color32::BLACK,
        };
        let mut view = TilingView::default();
        let frame = |view: &mut TilingView| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 800.0))),
                ..Default::default()
            };
            crate::app::run_frame(&ctx, input, |ui| {
                view.show(ui, &t, &edges, EdgeStyle::Curves, &palette, Pose::REST);
            });
            (view.scene_rect.expect("set by show"), view.mesh.zoom)
        };
        let (start, zoom) = frame(&mut view);
        assert!((zoom - 1.0).abs() < 1e-6);
        view.zoom(1.5);
        let (rect, zoom) = frame(&mut view);
        assert!((zoom - 1.5).abs() < 1e-4, "{zoom}");
        assert!((rect.center() - start.center()).length() < 1e-3);
        view.zoom(1e3);
        assert!((frame(&mut view).1 - ZOOM_RANGE.max).abs() < 1e-4);
        view.zoom(1e-6);
        assert!((frame(&mut view).1 - ZOOM_RANGE.min).abs() < 1e-4);
    }

    /// Tiles are stacked: each tile's fill, then its outline, before the next tile.
    #[test]
    fn tiles_are_stacked() {
        let t = IsohedralTiling::new(get_tiling_type(0));
        let mut mesh = TileMesh::default();
        mesh.update(outline(&t, &default_edges(&t), SEGMENTS), 1.0);
        let palette = Palette {
            tiles: [Color32::RED; 3],
            line: Color32::BLACK,
        };
        let tiles = mesh.instances(
            &t,
            Vec2::ZERO,
            Vec2::splat(3.0),
            Affine2::IDENTITY,
            &palette,
            Pose::REST,
        );
        let (fill, line) = (mesh.fill.vertices.len(), mesh.line.vertices.len());
        assert!(tiles.vertices.len() >= 2 * (fill + line));
        for (i, v) in tiles.vertices.iter().enumerate() {
            let colour = if i % (fill + line) < fill {
                Color32::RED
            } else {
                Color32::BLACK
            };
            assert_eq!(v.color, colour, "vertex {i}");
        }
    }

    /// A pose turns and scales every tile about its own centre: at scale 0 each tile shrinks
    /// to the centre of its place in the tiling.
    #[test]
    fn poses_keep_tiles_in_place() {
        let t = IsohedralTiling::new(get_tiling_type(3));
        let mut mesh = TileMesh::default();
        mesh.update(outline(&t, &default_edges(&t), SEGMENTS), 1.0);
        let palette = Palette {
            tiles: [Color32::RED; 3],
            line: Color32::BLACK,
        };
        let (min, max) = (Vec2::ZERO, Vec2::splat(3.0));
        let gone = Pose {
            scale: 0.0,
            turn: 1.0,
        };
        let tiles = mesh.instances(&t, min, max, Affine2::IDENTITY, &palette, gone);
        let per_tile = mesh.vertices();
        let places = t.fill_region(min.x, min.y, max.x, max.y);
        for (k, tile) in places.iter().enumerate() {
            let centre = tile.transform.transform_point2(mesh.centre);
            let vertices = &tiles.vertices[k * per_tile..(k + 1) * per_tile];
            assert!(
                vertices
                    .iter()
                    .all(|v| (vec2(v.pos.x, v.pos.y) - centre).length() < 1e-4)
            );
        }
    }

    /// Every prototile tessellates into a non-empty fill and outline.
    #[test]
    fn every_prototile_tessellates() {
        for n in 0..81 {
            let t = IsohedralTiling::new(get_tiling_type(n));
            let mut mesh = TileMesh::default();
            mesh.update(outline(&t, &default_edges(&t), SEGMENTS), 1.0);
            assert!(
                !mesh.fill.indices.is_empty() && !mesh.line.indices.is_empty(),
                "{}",
                t.tiling_type()
            );
        }
    }
}
