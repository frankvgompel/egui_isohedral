//! Port of [tactile-js](https://github.com/isohedral/tactile-js) by Craig S. Kaplan, via
//! [tactile-rs](https://github.com/abusch/tactile-rs) by Antoine Büsch: the 81 isohedral tiling types.

mod data;
mod iterators;
mod tiling;

pub use data::{NUM_TILING_TYPES, get_tiling_type};
pub use tiling::{EdgeShape, IsohedralTiling};
