use crate::editor::Editor;
use crate::interface;
use crate::morph::{self, ANIM_TIME, Drama, Morph};
use crate::prototile::{EdgeStyle, Edges};
use crate::render::{Palette, TilingView};
use crate::tactile::{IsohedralTiling, get_tiling_type};
use eframe::egui::{self, Ui};
use egui_colors::{Colorix, tokens::ColorTokens, utils};

#[derive(Default)]
pub struct App {
    pub colorix: Colorix,
    pub tile_type_num: usize,
    pub tiling: IsohedralTiling,
    pub edges: Edges,
    /// Curves through the nodes of the edges, or straight lines between them.
    pub style: EdgeStyle,
    pub view: TilingView,
    pub editor: Editor,
    pub morph: Morph,
    /// What a theme change does to the tiles.
    pub drama: Drama,
    /// Which tokens colour the tiles (see `palette`); every shuffle moves on to the next.
    roles: usize,
    /// Space hides both windows, leaving only the tiling.
    pub hide_ui: bool,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.colorix.set_animator(ui);
        let palette = palette(&self.colorix.animator.animated_tokens, self.roles);

        interface::handle_keys(self, ui);
        if !self.hide_ui {
            interface::draw_interface(self, ui);
            let (edges, fill) = (&mut self.edges, palette.tiles[0]);
            if (self.editor).show(ui, &self.tiling, edges, &mut self.style, fill) {
                self.morph.stop(); // the user takes over the edges
            }
        }
        let (tiling, edges) = (&mut self.tiling, &mut self.edges);
        let step = (self.morph).step(ui, &self.colorix, self.drama, tiling, edges);
        if step.shuffle {
            self.load_type(morph::shuffled_type(
                &self.colorix.tokens,
                self.tile_type_num,
            ));
            self.roles += 1;
        }
        let style = self.style;
        (self.view).show(ui, &self.tiling, &self.edges, style, &palette, step.pose);
    }

    /// The window background follows the (animated) theme.
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        ctx.set_theme(egui::Theme::Light);
        let mut app = App {
            colorix: Colorix::global(ctx, utils::SEVENTIES)
                .animated()
                .set_time(ANIM_TIME),
            ..Default::default()
        };
        app.set_tiling_type(0);
        app
    }

    /// Switch to tiling type `n` (0..81), with its default parameters and the curved edges
    /// the theme picks for it: a type looks the same every time in the same theme.
    pub fn set_tiling_type(&mut self, n: usize) {
        self.morph.stop();
        self.load_type(n);
    }

    /// As `set_tiling_type`, but a running morph (a shuffle) carries on.
    fn load_type(&mut self, n: usize) {
        self.tile_type_num = n;
        self.tiling = IsohedralTiling::new(get_tiling_type(n));
        self.edges = morph::theme_edges(&self.tiling, &self.colorix.tokens);
    }
}

/// Tile and line colours from the theme tokens. `roles` picks one of three sets, from soft
/// to stark; the first tile colour also fills the prototile in the editor.
fn palette(tokens: &ColorTokens, roles: usize) -> Palette {
    let t = tokens;
    match roles % 3 {
        0 => Palette {
            tiles: [
                t.active_ui_element_background(),
                t.solid_backgrounds(),
                t.hovered_ui_element_border(),
            ],
            line: t.low_contrast_text(),
        },
        1 => Palette {
            tiles: [
                t.hovered_ui_element_border(),
                t.hovered_ui_element_background(),
                t.hovered_solid_backgrounds(),
            ],
            line: t.high_contrast_text(),
        },
        _ => Palette {
            tiles: [
                t.solid_backgrounds(),
                t.high_contrast_text(),
                t.app_background(),
            ],
            line: t.ui_element_border_and_focus_rings(),
        },
    }
}

/// One headless frame of `ui`, for tests. The font texture updates that egui hands to a
/// renderer are dropped explicitly; debug builds check that.
#[cfg(test)]
pub fn run_frame(ctx: &egui::Context, input: egui::RawInput, ui: impl FnMut(&mut Ui)) {
    ctx.run_ui(input, ui).textures_delta.clear();
}

pub fn init() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        // room for both windows on the left; at 800 × 600 the editor covers the controls
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]),
        multisampling: 4, // anti-aliasing for the lyon meshes
        ..Default::default()
    };
    eframe::run_native(
        "egui Isohedral",
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}
