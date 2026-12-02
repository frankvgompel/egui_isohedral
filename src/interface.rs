use crate::app::App;
use crate::render::Notice;
use eframe::egui;
use egui_colors::utils;
use rand::{RngExt, rng};

pub fn draw_interface(app: &mut App, ctx: &egui::Context) {
    egui::Window::new("Isohedrals").show(ctx, |ui| {
        ui.horizontal(|ui| {
            app.colorix.light_dark_toggle_button(ui, 30.);
            ui.add_space(10.);
            app.colorix.themes_dropdown(ui, None, false);
        });
        ui.vertical_centered(|ui| {
            let mut type_nr = app.tile_type_num;
            ui.add_space(5.);
            if ui
                .add(
                    egui::Slider::new(&mut type_nr, 0..=80)
                        .text(format!("type: {}", app.tiling.tiling_type())),
                )
                .changed()
            {
                app.set_tiling_type(type_nr);
            };
            let mut params = app.tiling.parameters();
            let mut changed = false;
            for (i, p) in params.iter_mut().enumerate().take(app.tiling.num_params()) {
                ui.add_space(5.);
                changed |= ui
                    .add(egui::Slider::new(p, 0.0..=2.).text(format!("v{i}")))
                    .changed();
            }
            if changed {
                app.morph.stop(); // the user takes over
                app.tiling.set_parameters(&params);
            }
            if let Some(notice) = app.view.notice {
                ui.add_space(5.);
                let colour = match notice {
                    Notice::Overlap => ui.visuals().warn_fg_color,
                    Notice::TooMany(_) => ui.visuals().error_fg_color,
                };
                ui.colored_label(colour, notice.to_string());
            }
            if ui.button("Random theme").clicked() {
                // another theme than the current one, so the colours and the shape change
                let current = *app.colorix.theme();
                let others: Vec<_> = utils::THEMES.iter().filter(|&&t| t != current).collect();
                let theme = *others[rng().random_range(0..others.len())];
                app.colorix.update_theme(ctx, theme);
            }
        })
    });
}
