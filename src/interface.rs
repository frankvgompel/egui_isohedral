use crate::app::App;
use crate::morph::Drama;
use crate::render::Notice;
use crate::tactile::NUM_TILING_TYPES;
use eframe::egui::{self, Key};
use egui_colors::utils;
use rand::{RngExt, rng};

/// Index of the last tiling type.
const LAST_TYPE: usize = NUM_TILING_TYPES - 1;
/// The keys, for the tooltip of the type slider.
const KEYS: &str =
    "← / →  previous / next type\nspace  hide or show the windows\n, / .  zoom out / in";
/// Zoom step of the `,` and `.` keys, as in tactile-js.
const ZOOM_STEP: f32 = 0.9;

/// Keys as in tactile-js: ←/→ previous/next tiling type, space hides or shows the windows,
/// `,` and `.` (with shift: `<` and `>`) zoom out and in. Ignored while a widget has keyboard
/// focus, such as a value being typed or a slider reached with Tab.
pub fn handle_keys(app: &mut App, ctx: &egui::Context) {
    if ctx.egui_wants_keyboard_input() {
        return;
    }
    let keys = [
        Key::ArrowRight,
        Key::ArrowLeft,
        Key::Space,
        Key::Comma,
        Key::Period,
    ];
    let [next, previous, space, out, closer] = ctx.input(|i| keys.map(|k| i.num_presses(k)));
    let n = (app.tile_type_num + next)
        .saturating_sub(previous)
        .min(LAST_TYPE);
    if n != app.tile_type_num {
        app.set_tiling_type(n);
    }
    if space % 2 == 1 {
        app.hide_ui = !app.hide_ui;
    }
    if out != closer {
        app.view.zoom(ZOOM_STEP.powi(out as i32 - closer as i32));
    }
}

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
            let types = egui::Slider::new(&mut type_nr, 0..=LAST_TYPE)
                .text(format!("type: {}", app.tiling.tiling_type()));
            if ui.add(types).on_hover_text(KEYS).changed() {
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
            ui.add_space(5.);
            let mut level = Drama::ALL.iter().position(|&d| d == app.drama).unwrap_or(0);
            let drama = egui::Slider::new(&mut level, 0..=Drama::ALL.len() - 1)
                .show_value(false)
                .text(format!("drama: {}", app.drama.name()));
            if ui.add(drama).on_hover_text(app.drama.describe()).changed() {
                app.drama = Drama::ALL[level];
            }
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Modifiers, RawInput};

    /// ←/→ step through the types within 0..=80, space toggles the windows, and the keys do
    /// nothing while a text field has keyboard focus.
    #[test]
    fn keys_step_types_and_toggle_the_windows() {
        let ctx = egui::Context::default();
        let mut app = App::default();
        app.set_tiling_type(0);
        let mut text = String::new();
        let mut frame = |app: &mut App, keys: &[Key], focus: bool| {
            let events = keys.iter().map(|&key| Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
            let input = RawInput {
                events: events.collect(),
                ..Default::default()
            };
            crate::app::run_frame(&ctx, input, |ui| {
                let field = ui.text_edit_singleline(&mut text);
                if focus {
                    field.request_focus();
                } else {
                    field.surrender_focus();
                }
                handle_keys(app, ui);
            });
            (app.tile_type_num, app.hide_ui)
        };
        use Key::{ArrowLeft as L, ArrowRight as R, Space};
        assert_eq!(frame(&mut app, &[R], false), (1, false));
        assert_eq!(frame(&mut app, &[R, R], false), (3, false));
        assert_eq!(frame(&mut app, &[L; 5], false), (0, false));
        app.set_tiling_type(LAST_TYPE);
        assert_eq!(frame(&mut app, &[R], false), (LAST_TYPE, false));
        assert_eq!(frame(&mut app, &[Space], false), (LAST_TYPE, true));
        assert_eq!(frame(&mut app, &[L, Space], true), (LAST_TYPE, true));
        assert_eq!(frame(&mut app, &[L, Space], false), (LAST_TYPE - 1, false));
        assert_eq!(app.tiling.tiling_type().to_string(), "IH91");
    }
}
