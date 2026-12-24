//! The worked examples of the camera spec (12), on synthetic flat maps.

use super::*;
use crate::config::Config;
use crate::render::order::ground_height;
use crate::zoo::Tile;
use crate::zoom::Scale;

fn map(width: u32, height: u32, elevation: i32) -> Zoo {
    let tile = Tile {
        elevation,
        shape: 0,
        terrain: 0,
        edges: 0,
    };
    Zoo {
        width,
        height,
        tiles: vec![tile; (width * height) as usize],
        ..Default::default()
    }
}

fn camera(zoom: i32, rotation: i32, scroll: (i32, i32), brush: u32, size: (i32, i32)) -> Camera {
    let view = View {
        zoom,
        rotation,
        scroll,
        brush,
    };
    Camera::open(&view, size, Settings::default())
}

const BEACH: (i32, i32) = (1024, 768);

#[test]
fn the_range_check_takes_a_key_step_back_to_the_edge() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (3328, 16), 1, BEACH);
    c.key_scroll(&beach, (1, 0));
    assert_eq!(c.scroll, (3371, 9));
    // Pressing on slides along the edge.
    for want in [(3400, -5), (3428, -19), (3456, -33)] {
        c.key_scroll(&beach, (1, 0));
        assert_eq!(c.scroll, want);
    }
}

#[test]
fn the_centre_point_lies_behind_the_true_one_on_flat_ground() {
    let beach = map(75, 75, 0);
    let c = camera(0, 0, (3392, 16), 1, BEACH);
    assert_eq!(c.centre_point(&beach), (3096, 4712, 0));
    // The height is that of the tile: elevation 1 is 16 units, found at the trial height 20.
    let raised = map(75, 75, 1);
    assert_eq!(
        camera(0, 0, (1000, 100), 1, BEACH).centre_point(&raised).2,
        16
    );
    // A view over no tile: the point of the trial height 0, height 0.
    let c = camera(0, 0, (-3000, -3000), 1, BEACH);
    assert_eq!(c.centre_point(&beach), (2744, -7720, 0));
}

#[test]
fn a_rotation_centres_the_tile_under_the_centre() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (1216, 16), 1, BEACH);
    assert_eq!(c.centre_point(&beach), (920, 2536, 0));
    c.rotate(&beach, None, true);
    assert_eq!(c.rotation, 1);
    assert_eq!(c.scroll, (-1312, 480));
    assert_eq!(c.selection, (14, 39));
}

#[test]
fn a_zoom_change_centres_the_tile_too() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (1216, 16), 1, BEACH);
    c.zoom(&beach, None, true);
    assert_eq!((c.zoom, c.scroll), (2, (2944, 416)));
    c.zoom(&beach, None, true);
    assert_eq!(c.zoom, 2, "the button is disabled at the limit");
    let mut c = camera(0, 0, (1216, 16), 1, BEACH);
    c.zoom(&beach, None, false);
    assert_eq!((c.zoom, c.scroll), (-2, (352, -184)));
    c.zoom(&beach, None, false);
    assert_eq!(c.zoom, -2);
}

#[test]
fn only_a_zoom_or_a_turn_that_changes_the_value_is_told() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (1216, 16), 1, BEACH);
    assert!(!c.take_viewed(), "a restored view is not a change");
    c.rotate(&beach, None, true);
    assert!(c.take_viewed(), "a turn is told");
    c.rotate(&beach, None, false);
    assert!(c.take_viewed(), "a turn back too");
    c.zoom(&beach, None, true);
    assert!(c.take_viewed());
    assert!(!c.take_viewed(), "told once");
    c.zoom(&beach, None, true);
    assert!(!c.take_viewed(), "refused at the limit");
}

#[test]
fn a_zoom_change_keeps_the_scroll_when_the_tile_stays_in_the_window() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 1, (208, 84), 1, (800, 600));
    c.selection = (21, 2);
    assert_eq!(c.centre_point(&beach), (1384, 168, 0));
    c.zoom(&beach, None, false);
    assert_eq!((c.zoom, c.scroll), (-2, (208, 84)));
}

#[test]
fn four_quarter_turns_do_not_come_back_to_the_same_scroll() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (3764, -187), 1, BEACH);
    for _ in 0..4 {
        c.rotate(&beach, None, true);
    }
    assert_eq!((c.rotation, c.scroll), (0, (3744, -192)));
}

#[test]
fn a_selected_entity_gives_the_tile_and_the_selection_stays_inside_the_map() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (1216, 16), 3, BEACH);
    assert_eq!(c.brush, 3);
    c.rotate(&beach, Some((10, 64 * 74 + 5)), false);
    assert_eq!((c.rotation, c.selection), (3, (0, 72)));
}

#[test]
fn a_map_is_opened_as_stored() {
    let view = View {
        zoom: 2,
        rotation: 7,
        scroll: (-3000, -3000),
        brush: 0x104,
    };
    let c = Camera::open(&view, BEACH, Settings::default());
    assert_eq!(
        (c.zoom, c.rotation, c.scroll, c.brush),
        (2, 0, (-3000, -3000), 4)
    );
    for (stored, want) in [(0, 1), (1, 1), (2, 2), (4, 4), (5, 5), (9, 5)] {
        let view = View {
            brush: stored,
            ..view
        };
        assert_eq!(Camera::open(&view, BEACH, Settings::default()).brush, want);
    }
    // The first key press applies the range check to a view outside the map.
    let beach = map(75, 75, 0);
    let mut c = Camera::open(&view, BEACH, Settings::default());
    c.key_scroll(&beach, (1, 0));
    assert_ne!(c.scroll.0, -3000 + 64);
    let (wx, wy, _) = c.centre_point(&beach);
    assert!((64..4800 - 64).contains(&wx) && (64..4800 - 64).contains(&wy));
}

#[test]
fn edge_scrolling_uses_the_band_the_step_and_the_delay() {
    let beach = map(75, 75, 0);
    let start = (1888, -384);
    let at = |pointer, now, delay| {
        let mut c = camera(0, 0, start, 1, BEACH);
        c.settings.delay = delay;
        c.edge_scroll(&beach, now, pointer);
        c.scroll
    };
    let (x, y) = start;
    assert_eq!(at(Some((0, 300)), 0, 1), (x - 32, y));
    assert_eq!(at(Some((7, 300)), 0, 1), (x - 32, y));
    assert_eq!(at(Some((8, 300)), 0, 1), start);
    assert_eq!(at(Some((1016, 300)), 0, 1), start);
    assert_eq!(at(Some((1017, 300)), 0, 1), (x + 32, y));
    assert_eq!(at(Some((300, 7)), 0, 1), (x, y - 32));
    assert_eq!(at(Some((300, 761)), 0, 1), (x, y + 32));
    assert_eq!(at(Some((1023, 767)), 0, 1), (x + 32, y + 32));
    assert_eq!(at(Some((0, 0)), 0, 1), (x - 32, y - 32));
    assert_eq!(at(Some((1024, 300)), 0, 1), start, "outside the window");
    assert_eq!(at(None, 0, 1), start);

    // The steps fall on the first pass at or after the next allowed time.
    let mut c = camera(0, 0, start, 1, BEACH);
    c.settings.delay = 200;
    let mut steps = Vec::new();
    for pass in 0..9u64 {
        let before = c.scroll.0;
        c.edge_scroll(&beach, pass * 66, Some((1023, 300)));
        if c.scroll.0 != before {
            steps.push(pass * 66);
        }
    }
    assert_eq!(steps, [0, 264, 528]);
}

#[test]
fn the_settings_come_from_the_ini_with_the_shipped_values_as_defaults() {
    let shipped = Settings::default();
    assert_eq!(
        (shipped.key, shipped.mouse, shipped.delay),
        ((64, 64), 32, 1)
    );
    let ini = Config::parse(
        b"[UI]\nkeyScrollX=30\nkeyScrollY=50\nmouseScrollX=10\nmouseScrollY=20\nmouseScrollDelay=200\n",
    )
    .unwrap();
    let s = Settings::from_config(&ini);
    assert_eq!((s.key, s.mouse, s.delay), ((30, 50), 10, 200));
    assert_eq!(
        Settings::from_config(&Config::parse(b"[UI]\n").unwrap()),
        shipped
    );
    assert_eq!(Settings::from_config(&Config::default()), shipped);
    let ini = Config::parse(b"[ui]\nKEYSCROLLX=30\nkeyScrollY=0x20\n").unwrap();
    assert_eq!(Settings::from_config(&ini).key, (30, 0));

    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (1888, -384), 1, BEACH);
    c.settings = s;
    c.key_scroll(&beach, (1, -1));
    assert_eq!(c.scroll, (1918, -434), "the key steps are in view pixels");
    let mut c = camera(-2, 0, (944, -192), 1, BEACH);
    c.settings = s;
    c.key_scroll(&beach, (-1, 1));
    assert_eq!(c.scroll, (914, -142), "whatever the zoom");
}

#[test]
fn absurd_values_never_panic() {
    let tiny = map(1, 1, 0);
    let empty = map(0, 0, 0);
    for m in [&tiny, &empty] {
        for scroll in [(i32::MIN, i32::MAX), (i32::MAX, i32::MAX), (0, 0)] {
            for (zoom, rotation) in [(-9, 3), (9, 2), (0, 1)] {
                let mut c = camera(zoom, rotation, scroll, u32::MAX, (0, 0));
                c.key_scroll(m, (1, 1));
                c.edge_scroll(m, u64::MAX, Some((0, 0)));
                c.rotate(m, Some((i32::MIN, i32::MAX)), true);
                c.zoom(m, None, false);
                c.zoom(m, None, true);
            }
        }
    }
}

#[test]
fn a_scroll_by_zero_does_nothing_not_even_the_range_check() {
    let beach = map(75, 75, 0);
    let off_map = |key| {
        let view = View {
            zoom: 0,
            rotation: 0,
            scroll: (-3000, -3000),
            brush: 1,
        };
        Camera::open(
            &view,
            BEACH,
            Settings {
                key,
                delay: 1,
                ..Settings::default()
            },
        )
    };
    let mut c = off_map((0, 64));
    c.key_scroll(&beach, (1, 0));
    assert_eq!(c.scroll, (-3000, -3000));
    // Pointer inside the window, outside the band.
    let mut c = off_map((64, 64));
    c.edge_scroll(&beach, 1000, Some((512, 384)));
    assert_eq!(c.scroll, (-3000, -3000));
}

#[test]
fn the_zoom_value_is_the_factor() {
    // The point (3, 7) is at (5, 1) before the zoom; 2.4: divide by -z below -1, multiply by z above 1.
    for (zoom, want) in [
        (-4, (1, 0)),
        (-3, (1, 0)),
        (-2, (2, 0)),
        (-1, (5, 1)),
        (1, (5, 1)),
        (2, (10, 2)),
        (4, (20, 4)),
    ] {
        assert_eq!(project_zoomed(0, zoom, 3, 7, 0), want, "zoom {zoom}");
    }
    // The picking does the reverse: at zoom 4 the view point (2000, 0) is the one at zoom 0 (500, 0).
    let beach = map(75, 75, 0);
    let at = |zoom, scroll| camera(zoom, 0, scroll, 1, (0, 0)).centre_point(&beach);
    assert_eq!(at(4, (2000, 0)), at(0, (500, 0)));
    assert_eq!(at(-4, (500, 0)), at(0, (2000, 0)));
}

#[test]
fn full_screen_has_a_band_of_two_pixels() {
    let beach = map(75, 75, 0);
    let start = (1888, -384);
    let at = |pointer, fullscreen| {
        let mut c = camera(0, 0, start, 1, BEACH);
        c.set_fullscreen(&beach, None, fullscreen);
        c.edge_scroll(&beach, 0, pointer);
        c.scroll
    };
    let (x, y) = start;
    assert_eq!(at(Some((2, 300)), true), (x - 32, y));
    assert_eq!(at(Some((3, 300)), true), start);
    assert_eq!(at(Some((1021, 300)), true), start);
    assert_eq!(at(Some((1022, 300)), true), (x + 32, y));
    assert_eq!(at(Some((300, 765)), true), start);
    assert_eq!(at(Some((300, 766)), true), (x, y + 32));
    assert_eq!(at(Some((3, 300)), false), (x - 32, y), "windowed: 7");
    assert_eq!(at(Some((1021, 300)), false), (x + 32, y));
}

#[test]
fn full_screen_at_800_wide_does_not_zoom_in() {
    let beach = map(75, 75, 0);
    let mut c = camera(0, 0, (1216, 16), 1, (800, 600));
    c.set_fullscreen(&beach, None, true);
    c.zoom(&beach, None, true);
    assert_eq!(c.zoom, 0, "refused at zoom 0");
    c.zoom(&beach, None, false);
    c.zoom(&beach, None, true);
    assert_eq!(c.zoom, 0);
    // Windowed again, zoom 2 is offered.
    c.set_fullscreen(&beach, None, false);
    c.zoom(&beach, None, true);
    assert_eq!(c.zoom, 2);
    // Going to full screen zooms a view at zoom 2 out to 0, with the steps of a zoom change.
    let mut want = camera(2, 0, c.scroll, 1, (800, 600));
    want.zoom(&beach, None, false);
    c.set_fullscreen(&beach, None, true);
    assert_eq!((c.zoom, c.scroll), (want.zoom, want.scroll));
    assert_eq!(c.zoom, 0);
    // Other widths are not affected, nor is zoom out.
    let mut c = camera(0, 0, (1216, 16), 1, BEACH);
    c.set_fullscreen(&beach, None, true);
    c.zoom(&beach, None, true);
    assert_eq!(c.zoom, 2);
    c.set_fullscreen(&beach, None, true);
    assert_eq!(c.zoom, 2, "only at 800");
    let mut c = camera(0, 0, (1216, 16), 1, (800, 600));
    c.set_fullscreen(&beach, None, true);
    c.zoom(&beach, None, false);
    assert_eq!(c.zoom, -2);
}

#[test]
fn full_screen_zoom_out_keeps_the_selected_entity() {
    let beach = map(75, 75, 0);
    let unit = Some((64 * 60 + 5, 64 * 10 + 5));
    let mut c = camera(2, 0, (1216, 16), 1, (800, 600));
    let mut want = c.clone();
    want.zoom(&beach, unit, false);
    c.set_fullscreen(&beach, unit, true);
    assert_eq!((c.zoom, c.scroll, c.selection), (0, want.scroll, (60, 10)));
}

/// A 12 by 12 map with a hill of two plateau tiles (one and two steps) on flat ground.
fn hill() -> Zoo {
    let mut zoo = map(12, 12, 0);
    zoo.tiles[5 * 12 + 5].elevation = 1;
    zoo.tiles[5 * 12 + 6].elevation = 2;
    zoo
}

/// The window point of the middle of a tile, at the ground height there.
fn window_point(c: &Camera, zoo: &Zoo, tx: u32, ty: u32) -> (i32, i32) {
    let z = ground_height(zoo.tile(tx, ty).unwrap(), 32, 32);
    let (px, py) = project_zoomed(
        c.rotation,
        c.zoom,
        64 * tx as i32 + 32,
        64 * ty as i32 + 32,
        z,
    );
    (
        (px - i64::from(c.scroll.0)) as i32,
        (py - i64::from(c.scroll.1)) as i32,
    )
}

#[test]
fn centring_puts_the_middle_of_a_tile_at_the_centre_of_the_view() {
    let hill = hill();
    for (zoom, rotation) in [(0, 0), (2, 1), (-2, 3)] {
        let mut c = camera(zoom, rotation, (0, 0), 1, BEACH);
        c.centre_on(&hill, 3, 2);
        assert_eq!(
            window_point(&c, &hill, 3, 2),
            (BEACH.0 / 2, BEACH.1 / 2),
            "zoom {zoom} rotation {rotation}"
        );
    }
    // A tile off the map is the height 0 and never panics.
    let mut c = camera(0, 0, (0, 0), 1, BEACH);
    c.centre_on(&hill, u32::MAX, u32::MAX);
}

#[test]
fn a_window_point_picks_the_tile_it_was_projected_from_at_every_rotation_and_zoom() {
    for zoo in [map(12, 12, 0), map(12, 12, 3), hill()] {
        for rotation in 0..4 {
            for zoom in [-2, 0, 2] {
                let c = camera(zoom, rotation, (-300, -200), 1, BEACH);
                // A hill hides what is behind it: only the tiles in the open and the plateaus
                // themselves are asked for.
                for (tx, ty) in [(0, 0), (11, 0), (0, 11), (11, 11), (3, 8), (8, 3), (6, 5)] {
                    let at = window_point(&c, &zoo, tx, ty);
                    assert_eq!(
                        c.tile_under(&zoo, at),
                        Some((tx, ty)),
                        "tile {tx},{ty} rotation {rotation} zoom {zoom}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_picked_height_is_the_ground_and_the_centre_is_the_pick_of_the_middle() {
    let zoo = hill();
    let c = camera(0, 0, (-300, -200), 1, BEACH);
    let at = window_point(&c, &zoo, 6, 5);
    assert_eq!(c.pick(&zoo, at).2, 32, "two steps");
    assert_eq!(
        c.pick(&zoo, (BEACH.0 / 2, BEACH.1 / 2)),
        c.centre_point(&zoo)
    );
}

#[test]
fn a_point_off_the_map_picks_no_tile() {
    let zoo = map(12, 12, 0);
    let c = camera(0, 0, (-300, -200), 1, BEACH);
    for at in [
        (-5000, 0),
        (0, -5000),
        (i32::MIN, i32::MIN),
        (i32::MAX, i32::MAX),
        (0, i32::MAX),
    ] {
        assert_eq!(c.tile_under(&zoo, at), None, "{at:?}");
    }
}

/// The screen box of a map at height 0: `(x0, x1, y0, y1)`.
fn the_box(map: &Zoo, c: &Camera) -> (i64, i64, i64, i64) {
    let (w, h) = (i64::from(map.width) * 64, i64::from(map.height) * 64);
    let p = [(0, 0), (w, 0), (0, h), (w, h)]
        .map(|(x, y)| project_zoomed(c.rotation, c.zoom, x as i32, y as i32, 0));
    let (xs, ys) = (p.map(|p| p.0), p.map(|p| p.1));
    (
        *xs.iter().min().unwrap(),
        *xs.iter().max().unwrap(),
        *ys.iter().min().unwrap(),
        *ys.iter().max().unwrap(),
    )
}

/// A camera of the enhanced profile.
fn inside(zoom: i32, rotation: i32, scroll: (i32, i32), size: (i32, i32), map: &Zoo) -> Camera {
    let mut c = camera(zoom, rotation, scroll, 1, size);
    c.set_inside(map, true);
    c
}

#[test]
fn a_wide_view_stays_inside_the_map_box_at_each_edge_rotation_and_zoom() {
    let beach = map(75, 75, 0);
    let wide = (1600, 900);
    for zoom in [-2, 0, 2] {
        for rotation in 0..4 {
            let mut c = inside(zoom, rotation, (0, 0), wide, &beach);
            let (x0, x1, y0, y1) = the_box(&beach, &c);
            // At zoom 2 the box (9600 x 4800) is the larger one; at all three the view is smaller.
            for dir in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (1, -1)] {
                for _ in 0..300 {
                    c.key_scroll(&beach, dir);
                }
                let (sx, sy) = (i64::from(c.scroll.0), i64::from(c.scroll.1));
                let ok = x0 <= sx && sx + 1600 <= x1 && y0 <= sy && sy + 900 <= y1;
                assert!(
                    ok,
                    "zoom {zoom} rotation {rotation} dir {dir:?}: {:?}",
                    c.scroll
                );
            }
        }
    }
    // Rotation 0, zoom 0: the box is 0..4800 by -1200..1200.
    let mut c = inside(0, 0, (1000, 0), wide, &beach);
    for _ in 0..200 {
        c.key_scroll(&beach, (-1, 0));
    }
    assert_eq!(c.scroll.0, 0);
    for _ in 0..200 {
        c.key_scroll(&beach, (1, 0));
    }
    assert_eq!(c.scroll.0, 4800 - 1600);
}

#[test]
fn a_view_larger_than_the_map_is_centred_on_its_box() {
    let small = map(10, 10, 0);
    // The box at rotation 0, zoom 0 is 0..640 by -160..160: the 1024x768 view is centred on it.
    let mut c = inside(0, 0, (5000, 5000), (1024, 768), &small);
    assert_eq!(c.scroll, ((640 - 1024) / 2, (0 - 768) / 2));
    c.key_scroll(&small, (1, 1));
    assert_eq!(c.scroll, ((640 - 1024) / 2, (0 - 768) / 2));
    // One axis only: a view 300 pixels wide is clamped in x and centred in y.
    let c = inside(0, 0, (5000, 5000), (300, 768), &small);
    assert_eq!(c.scroll, (640 - 300, (0 - 768) / 2));
}

#[test]
fn every_move_of_the_camera_keeps_the_view_inside() {
    let beach = map(75, 75, 0);
    let mut c = inside(0, 0, (0, 0), (1600, 900), &beach);
    let ok = |c: &Camera| {
        let (x0, x1, y0, y1) = the_box(&beach, c);
        let (sx, sy) = (i64::from(c.scroll.0), i64::from(c.scroll.1));
        x0 <= sx && sx + i64::from(c.size.0) <= x1 && y0 <= sy && sy + i64::from(c.size.1) <= y1
    };
    c.centre_on(&beach, 0, 0);
    assert!(ok(&c), "{:?}", c.scroll);
    c.centre_on_point(&beach, (0, 0, 0));
    assert!(ok(&c));
    c.rotate(&beach, None, true);
    assert!(ok(&c));
    c.zoom(&beach, None, true);
    assert!(ok(&c));
    c.resize(&beach, (3000, 1800));
    assert!(ok(&c));
    c.resize(&beach, (800, 600));
    assert!(ok(&c));
    // A stored view outside the map is brought in when the rule turns on, never before.
    let mut c = camera(0, 0, (-3000, -3000), 1, BEACH);
    c.centre_on(&beach, 74, 74);
    let kept = c.scroll;
    c.set_inside(&beach, true);
    assert!(ok(&Camera {
        size: BEACH,
        ..c.clone()
    }));
    c.set_inside(&beach, false);
    assert_ne!(c.scroll, kept);
}

/// A map of the beach's size whose edge tiles stand at `elevation`.
fn raised_edge(elevation: i32) -> Zoo {
    let mut zoo = map(75, 75, 0);
    for i in 0..75 {
        for (x, y) in [(i, 0), (i, 74), (0, i), (74, i)] {
            zoo.tiles[y * 75 + x].elevation = elevation;
        }
    }
    zoo
}

#[test]
fn a_raised_edge_lets_the_view_go_higher_by_its_height() {
    let wide = (1600, 900);
    let top = |zoo: &Zoo, rotation| {
        let mut c = inside(0, rotation, (2000, 0), wide, zoo);
        for _ in 0..300 {
            c.key_scroll(zoo, (0, -1));
        }
        c.scroll.1
    };
    let (flat, raised) = (map(75, 75, 0), raised_edge(3));
    // Rotation 0: the box top is the corner at -1200; the edge stands 3 steps of 16 high.
    assert_eq!((top(&flat, 0), top(&raised, 0)), (-1200, -1248));
    // The box stays the same at the other rotations (a square map), and so the lift does.
    assert_eq!(top(&raised, 2), top(&flat, 2) - 48);
    // Ground below height 0 does not lower the top.
    assert_eq!(top(&raised_edge(-2), 0), -1200);
}

#[test]
fn the_edge_height_follows_a_terrain_edit_when_the_count_moves() {
    let mut zoo = map(75, 75, 0);
    let mut c = inside(0, 0, (2000, 0), (1600, 900), &zoo);
    c.follow_terrain(&zoo, 7);
    zoo.tiles[5].elevation = 2;
    c.follow_terrain(&zoo, 7);
    assert_eq!(c.lift, 0, "the count did not move: the cached height stays");
    c.follow_terrain(&zoo, 8);
    assert_eq!(c.lift, 32);
    zoo.tiles[5].elevation = 0;
    c.follow_terrain(&zoo, 9);
    assert_eq!(c.lift, 0);
    // The faithful camera does not look.
    let mut c = camera(0, 0, (2000, 0), 1, (1600, 900));
    zoo.tiles[5].elevation = 2;
    c.follow_terrain(&zoo, 1);
    assert_eq!(c.lift, 0);
}

#[test]
fn the_faithful_camera_goes_past_the_box() {
    let beach = map(75, 75, 0);
    let wide = (1600, 900);
    let mut faithful = camera(0, 0, (1000, 0), 1, wide);
    let mut enhanced = inside(0, 0, (1000, 0), wide, &beach);
    for _ in 0..200 {
        faithful.key_scroll(&beach, (-1, 0));
        enhanced.key_scroll(&beach, (-1, 0));
    }
    assert!(faithful.scroll.0 < -300, "{:?}", faithful.scroll);
    assert_eq!(enhanced.scroll.0, 0);
    // A size change, a centring and a follow leave the faithful scroll alone.
    faithful.scroll = (-5000, 77);
    faithful.resize(&beach, (1800, 900));
    faithful.centre_on_point(&beach, (0, 0, 0));
    assert_eq!(faithful.scroll, faithful.scroll_for(0, 0));
    assert!(!faithful.inside);
}

/// The scroll of one edge step with the pointer at `pointer`, from the middle of the beach map.
fn edge_delta(fixes: bool, s: Settings, pointer: (i32, i32)) -> (i32, i32) {
    let beach = map(75, 75, 0);
    let start = (1888, -384);
    let mut c = camera(0, 0, start, 1, BEACH);
    c.settings = s;
    c.set_fixes(fixes);
    c.edge_scroll(&beach, 0, Some(pointer));
    (c.scroll.0 - start.0, c.scroll.1 - start.1)
}

#[test]
fn the_enhanced_edge_scroll_steps_vertically_by_mouse_scroll_y() {
    let s = Settings {
        mouse: 10,
        mouse_y: 20,
        ..Settings::default()
    };
    for (pointer, faithful, enhanced) in [
        ((512, 0), (0, -10), (0, -20)),
        ((512, 767), (0, 10), (0, 20)),
        ((0, 300), (-10, 0), (-10, 0)),
        ((1023, 0), (10, -10), (10, -20)),
    ] {
        assert_eq!(edge_delta(false, s, pointer), faithful, "{pointer:?}");
        assert_eq!(edge_delta(true, s, pointer), enhanced, "{pointer:?}");
    }
    let ini = Config::parse(b"[UI]\nmouseScrollX=10\nmouseScrollY=20\n").unwrap();
    assert_eq!(Settings::from_config(&ini).mouse_y, 20);
    assert_eq!(
        Settings::from_config(&Config::default()).mouse_y,
        32,
        "missing"
    );
}

#[test]
fn the_enhanced_edge_band_is_symmetric_and_as_wide_as_mouse_scroll_threshold() {
    let with = |threshold| Settings {
        threshold,
        ..Settings::default()
    };
    let hit = |fixes, t, x| edge_delta(fixes, with(t), (x, 300)).0;
    // The original: 8 pixels on the left, 7 on the right, whatever the threshold.
    for t in [0, 1, 3] {
        assert_eq!([hit(false, t, 7), hit(false, t, 8)], [-32, 0]);
        assert_eq!([hit(false, t, 1016), hit(false, t, 1017)], [0, 32]);
    }
    // Never narrower than the original's right and bottom band (7): the shipped 1, 0 and
    // negative values give 7 pixels on all four sides; a larger value widens it.
    for t in [0, 1, 7, -5, i32::MIN] {
        assert_eq!(
            [6, 7, 1016, 1017].map(|x| hit(true, t, x)),
            [-32, 0, 0, 32],
            "{t}"
        );
    }
    assert_eq!(
        [9, 10, 1013, 1014].map(|x| hit(true, 10, x)),
        [-32, 0, 0, 32]
    );
    // A band wider than the view covers it all, the left side first; nothing panics.
    assert_eq!([0, 500, 1023].map(|x| hit(true, i32::MAX, x)), [-32; 3]);
    assert_eq!(
        Settings::from_config(&Config::default()).threshold,
        1,
        "missing"
    );
    let ini = Config::parse(b"[UI]\nmouseScrollThreshold=4\n").unwrap();
    assert_eq!(Settings::from_config(&ini).threshold, 4);
}

#[test]
fn the_enhanced_full_screen_band_is_never_narrower_than_two_pixels() {
    let beach = map(75, 75, 0);
    let start = (1888, -384);
    let hit = |threshold, x| {
        let mut c = camera(0, 0, start, 1, BEACH);
        c.settings.threshold = threshold;
        c.set_fixes(true);
        c.set_fullscreen(&beach, None, true);
        c.edge_scroll(&beach, 0, Some((x, 300)));
        c.scroll.0 - start.0
    };
    for t in [0, 1, 2, -5] {
        assert_eq!(
            [1, 2, 1021, 1022].map(|x| hit(t, x)),
            [-32, 0, 0, 32],
            "{t}"
        );
    }
    assert_eq!([4, 5, 1018, 1019].map(|x| hit(5, x)), [-32, 0, 0, 32]);
}

fn scale(n: u32) -> Scale {
    Scale::new(n)
}

/// A camera whose window has the middle of the map at its centre.
fn over_the_middle(map: &Zoo, size: (i32, i32)) -> Camera {
    let mut c = camera(0, 0, (0, 0), 1, size);
    c.centre_on(map, map.width / 2, map.height / 2);
    c
}

/// Numbers from 0 to `below - 1`, the same on every run.
fn dice(state: &mut u64) -> impl FnMut(u64) -> u64 + '_ {
    move |below| {
        *state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (*state >> 33) % below
    }
}

#[test]
fn the_ground_under_the_fingers_stays_under_them() {
    let beach = map(150, 150, 0);
    let mut c = over_the_middle(&beach, (800, 600));
    let mut state = 7;
    let mut roll = dice(&mut state);
    let middle = c.centre_point(&beach);
    for n in 0..4000 {
        // Near the middle of the map, where no range check moves the view.
        let here = c.centre_point(&beach);
        if (here.0 - middle.0).abs().max((here.1 - middle.1).abs()) > 1500 {
            c.centre_on(&beach, 75, 75);
        }
        if roll(3) == 0 {
            let (dx, dy) = (roll(61) as i32 - 30, roll(61) as i32 - 30);
            c.scroll_by(&beach, dx, dy);
            continue;
        }
        let to = match roll(8) {
            0 => Scale::OUT,
            1 => Scale::NORMAL,
            2 => Scale::IN,
            _ => scale(5_000 + roll(15_001) as u32),
        };
        let at = (roll(800) as i32, roll(600) as i32);
        let (before, was) = (c.view_point(at), c.scale());
        c.rescale(&beach, at, to);
        let after = c.view_point(at);
        // One pixel of the window, at the smaller of the two sizes.
        let pixel = (was.step().max(to.step()) + ONE - 1) / ONE;
        assert!(
            (after.0 - before.0).abs() <= pixel && (after.1 - before.1).abs() <= pixel,
            "step {n}: {was:?} to {to:?} at {at:?} moved {before:?} to {after:?}"
        );
    }
}

#[test]
fn a_finger_drag_under_a_lens_moves_the_ground_with_it() {
    let beach = map(150, 150, 0);
    let mut c = over_the_middle(&beach, (800, 600));
    c.rescale(&beach, (400, 300), scale(8_000));
    let before = c.view_point((100, 100));
    c.scroll_by(&beach, -40, 24);
    // 40 and 24 pixels of the window are 50 and 30 of the drawing.
    let moved = c.view_point((100, 100));
    assert_eq!((moved.0 - before.0, moved.1 - before.1), (-50, 30));
}

#[test]
fn a_scroll_key_moves_the_ground_by_the_same_pixels_of_the_window_at_every_size() {
    let beach = map(150, 150, 0);
    let (kx, ky) = Settings::default().key;
    for to in [5_000, 5_001, 8_000, 10_000, 10_001, 15_000, 19_999, 20_000] {
        let mut c = over_the_middle(&beach, (800, 600));
        c.rescale(&beach, (400, 300), scale(to));
        let ahead = c.view_point((400 + kx, 300 - ky));
        c.key_scroll(&beach, (1, -1));
        let now = c.view_point((400, 300));
        assert!(
            (now.0 - ahead.0).abs() <= 2 && (now.1 - ahead.1).abs() <= 2,
            "{to}: {ahead:?} came to {now:?}"
        );
    }
}

#[test]
fn a_pinch_in_and_back_about_one_point_gives_the_scroll_it_began_with() {
    let beach = map(75, 75, 0);
    for at in [(0, 0), (512, 384), (1023, 767), (77, 500)] {
        let mut c = over_the_middle(&beach, BEACH);
        let began = c.scroll;
        c.rescale(&beach, at, scale(15_000));
        assert!(c.lens.is_some());
        c.rescale(&beach, at, Scale::NORMAL);
        assert_eq!((c.zoom, c.lens, c.scroll), (0, None, began), "{at:?}");
    }
}

#[test]
fn at_exactly_a_level_there_is_no_lens_and_the_zoom_value_is_the_levels() {
    let beach = map(75, 75, 0);
    let mut c = over_the_middle(&beach, BEACH);
    for (to, zoom) in [(Scale::OUT, -2), (Scale::IN, 2), (Scale::NORMAL, 0)] {
        let off = if to == Scale::IN {
            19_999
        } else {
            to.get() + 1
        };
        c.rescale(&beach, (300, 200), scale(off));
        assert_eq!((c.zoom, c.scale().nearest()), (0, zoom));
        assert!(c.lens.is_some(), "{to:?}");
        c.rescale(&beach, (300, 200), to);
        assert_eq!((c.zoom, c.lens, c.scale()), (zoom, None, to));
    }
}

#[test]
fn only_a_pinch_onto_another_level_counts_as_a_zoom_change() {
    let beach = map(75, 75, 0);
    let mut c = over_the_middle(&beach, BEACH);
    c.take_viewed();
    for (to, changed) in [(8_000, false), (5_000, true), (6_000, true), (9_000, false)] {
        c.rescale(&beach, (512, 384), scale(to));
        assert_eq!(c.take_viewed(), changed, "{to}");
    }
}

/// The box of the map and the window in the view space of the zoom value, in 1/65536.
fn box_and_window(map: &Zoo, c: &Camera) -> ([i64; 4], [i64; 4]) {
    let (x0, x1, y0, y1) = the_box(map, c);
    let (x, y) = c.corner();
    let (w, h) = (i64::from(c.size.0), i64::from(c.size.1));
    let step = c.step();
    (
        [x0 * ONE, y0 * ONE, x1 * ONE, y1 * ONE],
        [x, y, x + w * step, y + h * step],
    )
}

#[test]
fn a_pinch_stops_at_the_limits_of_the_map_as_a_level_does() {
    let beach = map(75, 75, 0);
    for to in [5_000, 5_001, 7_500, 10_000, 14_000, 19_999, 20_000] {
        // The centre of the view stays inside the map, by the margin of the scale.
        let mut c = camera(0, 0, (0, -4000), 1, BEACH);
        c.rescale(&beach, (0, 0), scale(to));
        if c.scale() == Scale::NORMAL {
            c.rescale(&beach, (0, 0), scale(9_999));
        }
        for _ in 0..200 {
            c.scroll_by(&beach, -300, -300);
        }
        let margin = 128 * scale(to).step() / ONE;
        let (wx, wy, _) = c.centre_point(&beach);
        // The pick on flat ground is 8 units off, at the levels too.
        assert!(
            wx >= margin - 8 && wy >= margin - 8,
            "{to}: {wx},{wy} margin {margin}"
        );
        // And with `view_in_map`, the window stays inside the box of the map.
        let mut c = inside(0, 0, (0, -4000), BEACH, &beach);
        c.rescale(&beach, (0, 0), scale(to));
        for dir in [(300, 0), (-300, -300), (0, 300), (-300, 300)] {
            for _ in 0..200 {
                c.scroll_by(&beach, dir.0, dir.1);
                let (map, window) = box_and_window(&beach, &c);
                let slack = 2 * ONE;
                assert!(
                    map[0] - slack <= window[0]
                        && map[1] - slack <= window[1]
                        && window[2] <= map[2] + slack
                        && window[3] <= map[3] + slack,
                    "{to} {dir:?}: {window:?} outside {map:?}"
                );
            }
        }
    }
}

#[test]
fn under_a_lens_the_buttons_go_to_the_next_level_that_way_and_keep_the_middle() {
    let beach = map(75, 75, 0);
    for (from, zoom_in, level) in [
        (8_000, true, 0),
        (8_000, false, -2),
        (15_000, true, 2),
        (15_000, false, 0),
    ] {
        let mut c = over_the_middle(&beach, BEACH);
        c.rescale(&beach, (512, 384), scale(from));
        let tile = c.tile_under(&beach, (512, 384)).unwrap();
        c.zoom(&beach, None, zoom_in);
        assert_eq!((c.zoom, c.lens), (level, None), "{from} in {zoom_in}");
        let now = window_point(&c, &beach, tile.0, tile.1);
        assert_eq!(now, (512, 384), "{from} in {zoom_in}");
    }
}

#[test]
fn a_turn_under_a_lens_keeps_the_scale_and_the_tile() {
    let beach = map(75, 75, 0);
    let mut c = over_the_middle(&beach, BEACH);
    c.rescale(&beach, (512, 384), scale(15_000));
    let tile = c.tile_under(&beach, (512, 384)).unwrap();
    c.rotate(&beach, None, true);
    assert_eq!(c.scale(), scale(15_000));
    let under = c.tile_under(&beach, (512, 384)).unwrap();
    assert!(
        under.0.abs_diff(tile.0) <= 2 && under.1.abs_diff(tile.1) <= 2,
        "{tile:?} became {under:?}"
    );
}

#[test]
fn a_save_under_a_lens_stores_the_nearest_level_with_the_same_middle() {
    let beach = map(75, 75, 0);
    for (to, level) in [(5_500, -2), (9_000, 0), (13_000, 0), (19_000, 2)] {
        let mut c = over_the_middle(&beach, BEACH);
        c.rescale(&beach, (100, 700), scale(to));
        let middle = c.view_point((512, 384));
        let stored = c.view();
        assert_eq!(stored.zoom, level, "{to}");
        let again = Camera::open(&stored, BEACH, Settings::default());
        let there = again.view_point((512, 384));
        assert!(
            (there.0 - middle.0).abs() <= 2 && (there.1 - middle.1).abs() <= 2,
            "{to}: {middle:?} stored as {there:?}"
        );
    }
}

#[test]
fn full_screen_at_800_wide_a_pinch_passes_normal_size_and_the_zoom_button_does_not() {
    let beach = map(75, 75, 0);
    let mut c = over_the_middle(&beach, (800, 600));
    // A lens above normal size goes to the normal level with the switch.
    c.rescale(&beach, (400, 300), scale(15_000));
    c.set_fullscreen(&beach, None, true);
    assert_eq!((c.zoom, c.lens), (0, None));
    for to in [19_000, 20_000, 10_001] {
        c.rescale(&beach, (400, 300), scale(to));
        assert_eq!(c.scale(), scale(to));
        // Its button offers no more, from a lens or the level.
        c.zoom(&beach, None, true);
        assert_eq!(c.scale(), scale(to), "zoom in refused at {to}");
        c.zoom(&beach, None, false);
        assert_eq!((c.zoom, c.lens), (0, None), "out from {to}");
        c.zoom(&beach, None, true);
        assert_eq!((c.zoom, c.lens), (0, None), "in refused at normal size");
    }
    // A switch of the screen mode takes a level above normal size back too.
    c.rescale(&beach, (400, 300), Scale::IN);
    assert_eq!((c.zoom, c.lens), (2, None));
    c.set_fullscreen(&beach, None, true);
    assert_eq!((c.zoom, c.lens), (0, None));
    // A lens below normal size stays through the switch, and its button goes to normal size.
    c.rescale(&beach, (400, 300), scale(7_000));
    c.set_fullscreen(&beach, None, true);
    assert_eq!(c.scale(), scale(7_000));
    c.zoom(&beach, None, true);
    assert_eq!((c.zoom, c.lens), (0, None));
}

#[test]
fn following_keeps_the_unit_in_the_middle_under_a_lens() {
    let beach = map(75, 75, 0);
    let mut c = over_the_middle(&beach, BEACH);
    c.rescale(&beach, (512, 384), scale(13_700));
    let unit = (64 * 20 + 17, 64 * 31 + 5, 0);
    c.centre_on_point(&beach, unit);
    let (at, middle) = (c.placed(unit), c.centre());
    assert!(
        (at.0 - middle.0).abs() <= 1 && (at.1 - middle.1).abs() <= 1,
        "{at:?} against {middle:?}"
    );
}

#[test]
fn a_pinch_on_absurd_positions_and_maps_never_panics() {
    let tiny = map(1, 1, 0);
    let empty = map(0, 0, 0);
    let extremes = [i32::MIN, -1, 0, i32::MAX];
    for m in [&tiny, &empty] {
        for scroll in [(i32::MIN, i32::MAX), (i32::MAX, i32::MIN), (0, 0)] {
            for zoom in [i32::MIN, -9, -2, 0, 2, 9, i32::MAX] {
                for size in [(0, 0), (-1, 5), (800, 600)] {
                    let mut c = camera(zoom, 1, scroll, 1, size);
                    for n in [5_001, 19_999, 10_001, 5_000, 20_000, 7_000] {
                        for x in extremes {
                            c.rescale(m, (x, x), scale(n));
                            c.scroll_by(m, x, x);
                            c.row((x, x));
                            c.view_point((x, x));
                            c.tile_under(m, (x, x));
                        }
                        c.need();
                        c.seen();
                        c.centre();
                        c.view();
                    }
                    c.set_inside(m, true);
                    c.rotate(m, None, true);
                }
            }
        }
    }
}
