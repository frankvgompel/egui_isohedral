# egui Isohedral

![example_image](media/egui_isohedral.png)

Demo of [isohedral](https://isohedral.ca/software/tactile/)
to showcase my crate [egui_colors](https://crates.io/crates/egui_colors).

This is not a library.

The drawing of concave polygons is supported by the crate [Lyon](https://crates.io/crates/lyon). 

## Controls

| Input | Action |
|---|---|
| ← / → | previous / next tiling type, with freshly curved edges |
| space | hide or show the windows |
| `,` / `.` (with shift: `<` / `>`) | zoom out / in |
| drag or scroll on the tiling | pan |
| Ctrl/⌘ + scroll or pinch | zoom |
| drag a node in the Prototile window | move it |
| drag a line in the Prototile window | add a node there and move it |
| New edges / Straight edges in the Prototile window | other curved edges / every edge straight |
| Curves in the Prototile window | curves through the nodes, or straight lines between them |
| right-click, shift-click or long touch on a node | delete it |
| Random theme, the theme menu or ☀/🌙 | new colours; the tiles move along |
| drama slider | how much they move: calm, bold, spin or shuffle (another type, other colour roles) |

## Credit

All credit goes to [Craig S. Kaplan](https://isohedral.ca/about/) for the original code, research, and data.

Much code is derived from the port of [Antoine Bush](https://github.com/abusch/tactile-rs).

