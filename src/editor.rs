//! The prototile editor (tactile-js: the editor box of the interactive demo). Drag a node to
//! move it, drag an edge to insert a node, right-click (shift-click, long touch) to delete one.
//! Edges are drawn as curves through their nodes, or as straight lines between them.

use crate::geom::{Affine2, Vec2, vec2};
use crate::prototile::{self, EdgeStyle, Edges, Grip, SEGMENTS};
use crate::render::TileMesh;
use crate::tactile::{EdgeShape, IsohedralTiling};
use eframe::egui::{self, Align2, Color32, CursorIcon, PointerButton, Pos2, Sense, Stroke, Ui};

/// Canvas size and the free margin around the tile, in points.
const SIZE: f32 = 260.0;
const MARGIN: f32 = 25.0;
/// Grab distance for nodes and segments, in points.
const GRAB: f32 = 8.0;
/// Symmetry points as in tactile-js: U midpoints (movable) and S midpoints (fixed).
const U_MID: Color32 = Color32::from_rgb(145, 170, 157);
const S_MID: Color32 = Color32::from_rgb(219, 188, 209);

#[derive(Default)]
pub struct Editor {
    /// The node being dragged, with the canvas fit frozen when the drag started.
    drag: Option<(Grip, Affine2)>,
    mesh: TileMesh,
}

impl Editor {
    /// Shows the editor window, with the edges drawn in `style`; returns whether the user
    /// changed the edges this frame.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        tiling: &IsohedralTiling,
        edges: &mut Edges,
        style: &mut EdgeStyle,
        fill: Color32,
    ) -> bool {
        let window = egui::Window::new("Prototile")
            .frame(egui::Frame::window(&ctx.global_style()).multiply_with_opacity(0.85))
            .pivot(Align2::LEFT_BOTTOM)
            .default_pos(ctx.content_rect().left_bottom() + egui::vec2(10.0, -10.0))
            .resizable(false)
            .show(ctx, |ui| {
                let mut edited = self.canvas(ui, tiling, edges, fill, style.segments(SEGMENTS));
                ui.weak("Drag a node or a line; right-click deletes a node");
                let bendable =
                    (0..tiling.num_edge_shapes()).any(|id| tiling.edge_shape(id) != EdgeShape::I);
                ui.horizontal(|ui| {
                    let new = ui.add_enabled(bendable, egui::Button::new("New edges"));
                    if new
                        .on_disabled_hover_text(
                            "This type has only I edges, and those stay straight",
                        )
                        .clicked()
                    {
                        *edges = prototile::curved_edges(tiling, &mut rand::rng());
                        edited = true;
                    }
                    if ui.button("Straight edges").clicked() {
                        *edges = prototile::default_edges(tiling);
                        edited = true;
                    }
                    let curves = ui.selectable_label(*style == EdgeStyle::Curves, "Curves");
                    let tip = "Curves through the nodes, or straight lines between them";
                    if curves.on_hover_text(tip).clicked() {
                        *style = style.toggled();
                    }
                });
                edited
            });
        window.and_then(|w| w.inner).unwrap_or(false)
    }

    /// The canvas with the prototile, its edges drawn with `segments` per span; returns whether
    /// the user changed the edges.
    fn canvas(
        &mut self,
        ui: &mut Ui,
        tiling: &IsohedralTiling,
        edges: &mut Edges,
        fill: Color32,
        segments: usize,
    ) -> bool {
        let (response, painter) =
            ui.allocate_painter(egui::vec2(SIZE, SIZE), Sense::click_and_drag());
        // the fit follows the tile, except while dragging: then the node stays under the pointer
        let fit = (self.drag).map_or_else(
            || fit(&prototile::outline(tiling, edges, segments)),
            |(_, fit)| fit,
        );
        let view = Affine2::from_translation(v(response.rect.min)) * fit;

        if response.drag_started_by(PointerButton::Primary) {
            let press = ui.input(|i| i.pointer.press_origin());
            let grip =
                press.and_then(|p| prototile::grab(tiling, edges, view, v(p), GRAB, segments));
            self.drag = grip.map(|grip| (grip, fit));
        }
        if let (Some((grip, _)), Some(p)) = (self.drag, response.interact_pointer_pos())
            && response.dragged_by(PointerButton::Primary)
        {
            prototile::drag(tiling, edges, view, grip, v(p));
        }
        if !response.dragged() {
            self.drag = None; // released, or the window was hidden mid-drag
        }
        let shift_click = response.clicked() && ui.input(|i| i.modifiers.shift);
        let mut removed = false;
        if (response.secondary_clicked() || response.long_touched() || shift_click)
            && let Some(p) = response.interact_pointer_pos()
        {
            removed = prototile::remove(tiling, edges, view, v(p), GRAB);
        }

        let hover = response.hover_pos().map(v);
        let node = hover.and_then(|p| prototile::node_at(tiling, edges, view, p, GRAB));
        if self.drag.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if node.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        } else if hover.is_some_and(|p| {
            prototile::segment_at(tiling, edges, view, p, GRAB, segments).is_some()
        }) {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }

        // the tile, tinted when its copies overlap
        let outline = prototile::outline(tiling, edges, segments);
        let fill = if prototile::is_valid(tiling, &outline) {
            fill
        } else {
            ui.visuals().warn_fg_color.gamma_multiply(0.4)
        };
        self.mesh.update(outline, 1.0);
        painter.add(self.mesh.fill_mesh(view, fill));

        // edges (I edges cannot be edited), tiling vertices, nodes and symmetry points
        let (strong, weak) = (
            ui.visuals().strong_text_color(),
            ui.visuals().weak_text_color(),
        );
        let curves = prototile::curves(tiling, edges, segments);
        for s in tiling.parts() {
            let (m, ej) = (view * s.transform(), &curves[s.id()]);
            let line = ej.iter().map(|&q| pos(m.transform_point2(q))).collect();
            let colour = if s.shape() == EdgeShape::I {
                weak
            } else {
                strong
            };
            painter.line(line, Stroke::new(2.0, colour));
        }
        for &q in tiling.vertices() {
            painter.circle_filled(pos(view.transform_point2(q)), 4.0, weak);
        }
        for s in tiling.parts().filter(|s| s.shape() != EdgeShape::I) {
            let (m, ej) = (view * s.transform(), &edges[s.id()]);
            for &q in &ej[1..ej.len() - 1] {
                painter.circle_filled(pos(m.transform_point2(q)), 4.0, strong);
            }
            let mid = match s.shape() {
                EdgeShape::U if !s.second() => Some(U_MID),
                EdgeShape::S if !s.second() => Some(S_MID),
                _ => None,
            };
            if let Some(colour) = mid {
                painter.circle_filled(pos(m.transform_point2(ej[ej.len() - 1])), 4.0, colour);
            }
        }
        // ring around the node under the pointer or being dragged
        let active = self.drag.map(|(grip, _)| grip).or(node);
        if let Some(at) = active.and_then(|grip| node_position(tiling, edges, view, grip)) {
            painter.circle_stroke(pos(at), GRAB, Stroke::new(1.5, strong));
        }
        self.drag.is_some() || removed
    }
}

/// Canvas transform that centres the outline with a margin (tactile-js: `calcEditorTransform`).
fn fit(outline: &[Vec2]) -> Affine2 {
    if outline.is_empty() {
        return Affine2::IDENTITY;
    }
    let (lo, hi) = (outline.iter()).fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(lo, hi), &p| {
        (lo.min(p), hi.max(p))
    });
    let scale = ((SIZE - 2.0 * MARGIN) / (hi - lo).max(Vec2::splat(1e-6))).min_element();
    Affine2::from_translation(Vec2::splat(SIZE / 2.0))
        * Affine2::from_scale(Vec2::splat(scale))
        * Affine2::from_translation(-(lo + hi) / 2.0)
}

/// Where the grip's node is drawn.
fn node_position(
    tiling: &IsohedralTiling,
    edges: &Edges,
    view: Affine2,
    grip: Grip,
) -> Option<Vec2> {
    let part = tiling.parts().nth(grip.part)?;
    let q = *edges.get(grip.id)?.get(grip.idx)?;
    Some((view * part.transform()).transform_point2(q))
}

fn v(p: Pos2) -> Vec2 {
    vec2(p.x, p.y)
}

fn pos(v: Vec2) -> Pos2 {
    Pos2::new(v.x, v.y)
}
