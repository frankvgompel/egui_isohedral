use crate::interface;
use crate::prototile::{self, Edges};
use crate::tactile::{IsohedralTiling, get_tiling_type};
use eframe::egui::{self, Ui};
use egui_colors::{Colorix, utils};

#[derive(Default)]
pub struct App {
    pub colorix: Colorix,
    pub tile_type_num: usize,
    pub tiling: IsohedralTiling,
    pub edges: Edges,
    pub set_params: bool,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.colorix.set_animator(ui);
        interface::draw_interface(self, ui);
    }
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        ctx.set_theme(egui::Theme::Light);
        let mut app = App {
            colorix: Colorix::global(ctx, utils::SEVENTIES)
                .animated()
                .set_time(2.),
            ..Default::default()
        };
        app.set_tiling_type(0);
        app
    }

    /// Switch to tiling type `n` (0..81) with its default parameters and straight edges.
    pub fn set_tiling_type(&mut self, n: usize) {
        self.tile_type_num = n;
        self.tiling = IsohedralTiling::new(get_tiling_type(n));
        self.edges = prototile::default_edges(&self.tiling);
    }
}

pub fn init() -> Result<(), eframe::Error> {
    eframe::run_native(
        "egui Isohedral",
        eframe::NativeOptions::default(),
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}
