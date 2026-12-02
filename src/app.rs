use crate::editor::Editor;
use crate::interface;
use crate::morph::{ANIM_TIME, Morph};
use crate::prototile::{self, Edges, SEGMENTS};
use crate::render::{Palette, TilingView};
use crate::tactile::{IsohedralTiling, get_tiling_type};
use eframe::egui::{self, Ui};
use egui_colors::{Colorix, utils};
use rand::{SeedableRng, rngs::SmallRng};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Default)]
pub struct App {
    pub colorix: Colorix,
    pub tile_type_num: usize,
    pub tiling: IsohedralTiling,
    pub edges: Edges,
    pub view: TilingView,
    pub editor: Editor,
    pub morph: Morph,
    /// Space hides both windows, leaving only the tiling.
    pub hide_ui: bool,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.colorix.set_animator(ui);
        let tokens = self.colorix.animator.animated_tokens;
        let palette = Palette {
            tiles: [
                tokens.active_ui_element_background(),
                tokens.solid_backgrounds(),
                tokens.hovered_ui_element_border(),
            ],
            line: tokens.low_contrast_text(),
        };

        interface::handle_keys(self, ui);
        if !self.hide_ui {
            interface::draw_interface(self, ui);
            (self.editor).show(ui, &self.tiling, &mut self.edges, palette.tiles[0]);
        }
        self.morph.step(ui, &self.colorix, &mut self.tiling);

        let outline = prototile::outline(&self.tiling, &self.edges, SEGMENTS);
        let valid = prototile::is_valid(&self.tiling, &outline);
        self.view
            .show(ui, &self.tiling, &self.edges, valid, &palette);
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

    /// Switch to tiling type `n` (0..81) with its default parameters and curved edges, picked
    /// by the type and the theme: a type looks the same every time in the same theme.
    pub fn set_tiling_type(&mut self, n: usize) {
        self.morph.stop();
        self.tile_type_num = n;
        self.tiling = IsohedralTiling::new(get_tiling_type(n));
        let tokens = &self.colorix.tokens;
        let mut seed = DefaultHasher::new();
        (
            n,
            tokens.app_background(),
            tokens.hovered_ui_element_border(),
        )
            .hash(&mut seed);
        let mut rng = SmallRng::seed_from_u64(seed.finish());
        self.edges = prototile::curved_edges(&self.tiling, &mut rng);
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
