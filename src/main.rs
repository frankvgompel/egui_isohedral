mod app;
mod editor;
mod geom;
mod interface;
mod prototile;
mod render;
mod tactile;

fn main() -> Result<(), eframe::Error> {
    app::init()
}
