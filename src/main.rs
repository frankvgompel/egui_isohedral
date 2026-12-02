mod app;
mod geom;
mod interface;
mod prototile;
mod tactile;

fn main() -> Result<(), eframe::Error> {
    app::init()
}
