use super::order::{Glass, Item, Kind, Object, Scene, TankSpec, paint_order, project, sort_key};
use super::*;
use crate::fixtures::Install;
use crate::sprite::screen;
use crate::zoo::Tile;

pub(crate) fn flat() -> Tile {
    Tile {
        elevation: 0,
        shape: 0,
        terrain: 0,
        edges: 0,
    }
}

/// A flat map of `width` by `height` tiles.
pub(crate) fn flat_map(width: usize, height: usize) -> Vec<Tile> {
    vec![flat(); width * height]
}

/// Marks the edge of tile `(x, y)` in map direction `d` (0, 2, 4 or 6) as a step, on both sides.
fn step(tiles: &mut [Tile], width: usize, x: usize, y: usize, d: usize) {
    let (dx, dy) = [(0, -1), (0, 0), (1, 0), (0, 0), (0, 1), (0, 0), (-1, 0)][d];
    let other = (x as i32 + dx, y as i32 + dy);
    let bits = |d: usize| 2 * (3 - d / 2);
    tiles[y * width + x].edges |= 2 << bits(d);
    tiles[other.1 as usize * width + other.0 as usize].edges |= 2 << bits((d + 4) % 8);
}

fn unit(x: i32, y: i32) -> Object {
    Object {
        kind: Kind::Unit,
        x,
        y,
        z: 0,
        facing: 0,
        footprint: (1, 1),
        late: false,
        height: 0,
        platform: false,
    }
}

/// A unit in the middle of tile `(x, y)`.
fn unit_on(x: i32, y: i32) -> Object {
    unit(64 * x + 32, 64 * y + 32)
}

#[test]
fn projection_matches_the_worked_examples() {
    // The screen-left corner of tile (74, 0) of a 75 by 75 map at the four rotations: the
    // corner is the map corner (0,0), (0,64), (64,64), (64,0) of the tile.
    let tile = (64 * 74, 0);
    for (r, corner, want) in [
        (0, (0, 0), (2368, -1184)),
        (1, (0, 64), (2336, 1200)),
        (2, (64, 64), (-2432, 1184)),
        (3, (64, 0), (-2400, -1200)),
    ] {
        assert_eq!(
            project(r, tile.0 + corner.0, tile.1 + corner.1, 0),
            want,
            "rotation {r}"
        );
    }
    // One height unit is one pixel up; division truncates toward zero.
    assert_eq!(project(0, 0, 0, 16), (0, -16));
    assert_eq!(project(0, -3, 0, 0), (-1, 0));
    assert_eq!(project(0, 0, -3, 0), (-1, 0));
    assert_eq!(project(0, 0, 7, 0), (3, 1));
}

#[test]
fn tiles_are_sorted_by_row_then_position() {
    // Tile (1, 2) at each rotation: (row, pos).
    assert_eq!(sort_key(0, 1, 2), (-1, 2));
    assert_eq!(sort_key(1, 1, 2), (2, 1));
    assert_eq!(sort_key(2, 1, 2), (1, -2));
    assert_eq!(sort_key(3, 1, 2), (-2, -1));
}

#[test]
fn the_kept_tile_order_is_made_again_when_the_map_size_or_rotation_changes() {
    let scene = |w: usize, h: usize, r| {
        let objects = (0..w * h).map(|t| unit_on((t % w) as i32, (t / w) as i32));
        Scene::new(w, h, r, &flat_map(w, h), objects.collect())
    };
    let mut cache = None;
    // The same size and rotation keep it; a rotation, a height, a width (same tile count) or a
    // shape seen before make it again.
    for (w, h, r) in [
        (3, 3, 0),
        (3, 3, 0),
        (3, 3, 1),
        (3, 4, 1),
        (4, 3, 1),
        (2, 6, 1),
        (3, 3, 0),
    ] {
        let scene = scene(w, h, r);
        let kept = TileOrder::cached(&mut cache, &scene);
        assert_eq!(*kept, TileOrder::new(&scene), "{w}x{h} rotation {r}");
        assert_eq!(paint_order_with(&scene, kept), paint_order(&scene));
    }
    // The order of another rotation or shape of as many tiles paints wrong.
    for (old, new) in [
        (scene(3, 3, 0), scene(3, 3, 1)),
        (scene(3, 4, 1), scene(4, 3, 1)),
    ] {
        assert_ne!(
            paint_order_with(&new, &TileOrder::new(&old)),
            paint_order(&new)
        );
    }
}

#[test]
fn a_map_without_steps_paints_all_ground_then_the_objects_row_by_row() {
    for r in 0..4u8 {
        let objects: Vec<Object> = (0..9).map(|t| unit_on(t % 3, t / 3)).collect();
        let scene = Scene::new(3, 3, r, &flat_map(3, 3), objects);
        let items = paint_order(&scene);
        let mut want: Vec<usize> = (0..9).collect();
        want.sort_by_key(|&t| sort_key(r, (t % 3) as i32, (t / 3) as i32));
        let ground: Vec<Item> = want.iter().map(|&t| Item::Terrain(t)).collect();
        // Object `t` stands on tile `t`.
        let things: Vec<Item> = want.iter().map(|&t| Item::Object(t)).collect();
        assert_eq!(items[..9], ground, "rotation {r}");
        assert_eq!(items[9..], things, "rotation {r}");
    }
}

#[test]
fn objects_of_a_tile_go_by_view_y_then_x_and_the_top_quadrant_goes_behind() {
    // Rotation 0: a unit higher up the screen than a one quarter tile object in the top quadrant.
    // By position the unit would be first; the top quadrant object is forced behind it.
    let tree = Object {
        kind: Kind::Fixed,
        x: 48,
        y: 16,
        z: 0,
        facing: 0,
        footprint: (1, 1),
        late: false,
        height: 0,
        platform: false,
    };
    let high = unit(48, 0);
    let low = unit(16, 48);
    let scene = Scene::new(1, 1, 0, &flat_map(1, 1), vec![low, tree, high]);
    let items = paint_order(&scene);
    assert_eq!(
        items,
        [
            Item::Terrain(0),
            Item::Object(1),
            Item::Object(2),
            Item::Object(0)
        ]
    );
    // The same tree in the left quadrant has no forced place: the unit above it goes first.
    let tree = Object {
        x: 16,
        y: 16,
        ..tree
    };
    let scene = Scene::new(1, 1, 0, &flat_map(1, 1), vec![low, tree, high]);
    let items = paint_order(&scene);
    assert_eq!(
        items[1..],
        [Item::Object(2), Item::Object(1), Item::Object(0)]
    );
}

#[test]
fn a_big_object_is_painted_once_on_its_front_tile_and_in_front_of_the_units_there() {
    // A building two tiles by two, its centre on the corner shared by tiles (0,0) to (1,1).
    let building = Object {
        kind: Kind::Fixed,
        x: 64,
        y: 64,
        z: 0,
        facing: 0,
        footprint: (4, 4),
        late: false,
        height: 0,
        platform: false,
    };
    for r in 0..4u8 {
        let mut objects = vec![building];
        objects.extend([(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| unit_on(x, y)));
        let scene = Scene::new(3, 3, r, &flat_map(3, 3), objects);
        let items = paint_order(&scene);
        let at = |o: usize| items.iter().position(|&i| i == Item::Object(o)).unwrap();
        let big: Vec<usize> = (0..items.len())
            .filter(|&i| items[i] == Item::Object(0))
            .collect();
        assert_eq!(big.len(), 1, "painted once at rotation {r}");
        // The front tile is the one whose centre is lowest on the screen.
        let front = (1..5)
            .max_by_key(|&o| project(r, objects_xy(o).0, objects_xy(o).1, 0).1)
            .unwrap();
        assert_eq!(
            at(0),
            at(front) + 1,
            "rotation {r}: after the units of the front tile"
        );
        for o in (1..5).filter(|&o| o != front) {
            assert!(at(o) < at(0), "rotation {r}");
        }
    }
}

/// The position of unit `o` of the previous test (1 to 4).
fn objects_xy(o: usize) -> (i32, i32) {
    let (x, y) = [(0, 0), (1, 0), (0, 1), (1, 1)][o - 1];
    (64 * x + 32, 64 * y + 32)
}

/// Checks that the ground and units of the tiles with `y < 2` of a 5 by 5 map are all painted
/// before the ground of any other tile, at rotation 0, and that everything is painted once.
fn assert_group_behind_first(tiles: &[Tile], extra: Vec<Object>) {
    let mut objects: Vec<Object> = (0..25).map(|t| unit_on(t % 5, t / 5)).collect();
    objects.extend(extra);
    let scene = Scene::new(5, 5, 0, tiles, objects);
    let items = paint_order(&scene);
    let tile = |item: &Item| match *item {
        Item::Terrain(t) | Item::Object(t) if t < 25 => Some(t),
        _ => None,
    };
    let behind = |item: &Item| tile(item).is_some_and(|t| t / 5 < 2);
    let front = |item: &Item| tile(item).is_some_and(|t| t / 5 >= 2);
    let last_behind = items.iter().rposition(behind).unwrap();
    let first_front = items.iter().position(front).unwrap();
    assert!(last_behind < first_front);
    for t in 0..25 {
        for item in [Item::Terrain(t), Item::Object(t)] {
            assert_eq!(items.iter().filter(|&&i| i == item).count(), 1);
        }
    }
}

#[test]
fn a_step_ends_a_group_and_the_group_behind_is_painted_whole_first() {
    // At rotation 0 the tiles with y < 2 are behind those with y >= 2.
    let mut tiles = flat_map(5, 5);
    for x in 0..5 {
        step(&mut tiles, 5, x, 2, 0);
    }
    assert_group_behind_first(&tiles, Vec::new());
}

#[test]
fn a_fence_ends_a_group_like_a_step() {
    let fences = (0..5)
        .map(|x| Object {
            kind: Kind::Edge,
            x: 64 * x + 32,
            y: 128,
            z: 0,
            facing: 0,
            footprint: (1, 1),
            late: false,
            height: 0,
            platform: false,
        })
        .collect();
    assert_group_behind_first(&flat_map(5, 5), fences);
}

#[test]
fn a_fence_stands_on_the_edge_its_facing_names_and_is_painted_once() {
    let fence = |x: i32, y: i32, facing: u32| Object {
        kind: Kind::Edge,
        x,
        y,
        z: 0,
        facing,
        footprint: (1, 1),
        late: false,
        height: 0,
        platform: false,
    };
    // The upper-left and the lower-right edge of tile (1,1) at rotation 0, and a second fence on
    // the first edge, which finds the slot taken: the original drops it at load.
    let objects = vec![
        fence(64 + 32, 64, 0),
        fence(64 + 32, 64 + 63, 4),
        fence(64 + 32, 64, 0),
    ];
    let scene = Scene::new(2, 2, 0, &flat_map(2, 2), objects);
    assert_eq!(scene.edge_object(3, 0), Some(0));
    assert_eq!(scene.edge_object(3, 4), Some(1));
    let items = paint_order(&scene);
    for item in [Item::Edge(0), Item::Edge(1)] {
        assert_eq!(items.iter().filter(|&&i| i == item).count(), 1, "{item:?}");
    }
    assert!(!scene.is_placed(2));
    assert!(
        !items
            .iter()
            .any(|i| matches!(i, Item::Object(2) | Item::Edge(2)))
    );
    // A fence with an odd rotation takes no slot either.
    let scene = Scene::new(2, 2, 0, &flat_map(2, 2), vec![fence(64 + 32, 64, 1)]);
    assert!(!scene.is_placed(0));
}

#[test]
fn an_object_takes_exactly_its_quadrants_or_none() {
    let thing = |footprint: (i32, i32), x: i32, y: i32, facing: u32| Object {
        kind: Kind::Fixed,
        x,
        y,
        z: 0,
        facing,
        footprint,
        late: false,
        height: 0,
        platform: false,
    };
    let quadrants = |objects: Vec<Object>| {
        let scene = Scene::new(4, 4, 0, &flat_map(4, 4), objects);
        (0..scene.objects.len())
            .map(|o| (scene.is_placed(o), scene.quadrants(o)))
            .collect::<Vec<_>>()
    };
    // An odd footprint on a quadrant corner takes the quadrant that holds the point and one on
    // each side, never one more.
    assert_eq!(quadrants(vec![thing((3, 1), 128, 32, 0)]), [(true, 3)]);
    // The footprint swaps for every facing that is not 0 or 4: here 2 by 4 half tiles.
    assert_eq!(quadrants(vec![thing((4, 2), 32, 160, 1)]), [(true, 8)]);
    assert_eq!(quadrants(vec![thing((4, 2), 32, 160, 5)]), [(true, 8)]);
    assert_eq!(quadrants(vec![thing((4, 2), 64, 128, 4)]), [(true, 8)]);
    // Partly off the map: dropped. On a quadrant that is held: dropped, the first one wins.
    assert_eq!(quadrants(vec![thing((2, 2), 0, 0, 0)]), [(false, 0)]);
    let quarter = thing((1, 1), 16, 16, 0);
    assert_eq!(
        quadrants(vec![quarter, thing((2, 2), 32, 32, 0), quarter]),
        [(true, 1), (false, 0), (false, 0)]
    );
    let scene = Scene::new(4, 4, 0, &flat_map(4, 4), vec![quarter, quarter]);
    assert_eq!(paint_order(&scene).len(), 16 + 1);
}

#[test]
fn a_run_along_a_row_stops_at_the_tiles_of_a_big_object() {
    // A building two tiles by two on the tiles x 2 and 3, y 1 and 2 of a flat 4 by 4 map.
    let building = Object {
        kind: Kind::Fixed,
        x: 192,
        y: 128,
        z: 0,
        facing: 0,
        footprint: (4, 4),
        late: false,
        height: 0,
        platform: false,
    };
    let scene = Scene::new(4, 4, 0, &flat_map(4, 4), vec![building]);
    let t = |x: usize, y: usize| Item::Terrain(y * 4 + x);
    assert_eq!(
        paint_order(&scene),
        [
            t(3, 0),
            t(2, 0),
            t(1, 0),
            t(0, 0),
            t(3, 1),
            t(3, 2),
            t(2, 1),
            t(2, 2),
            Item::Object(0),
            t(3, 3),
            t(2, 3),
            t(1, 1),
            t(1, 2),
            t(1, 3),
            t(0, 1),
            t(0, 2),
            t(0, 3),
        ]
    );
}

#[test]
fn ambient_animals_are_overlays_painted_after_the_objects_of_their_tile() {
    let at = |kind| Object {
        kind,
        x: 16,
        y: 16,
        z: 0,
        facing: 0,
        footprint: (1, 1),
        late: false,
        height: 0,
        platform: false,
    };
    // The bird is first in the file but holds no quadrant and is painted after the scenery.
    let scene = Scene::new(
        1,
        1,
        0,
        &flat_map(1, 1),
        vec![at(Kind::Overlay), at(Kind::Fixed)],
    );
    assert_eq!(
        paint_order(&scene),
        [Item::Terrain(0), Item::Object(1), Item::Object(0)]
    );
}

/// Objects at the given points of a 6 by 6 map: the kind and the position of each.
fn flights_scene(rotation: u8, objects: &[(Kind, i32, i32)]) -> Scene {
    let objects = objects
        .iter()
        .map(|&(kind, x, y)| Object {
            kind,
            x,
            y,
            z: 0,
            facing: 0,
            footprint: (1, 1),
            late: false,
            height: 0,
            platform: false,
        })
        .collect();
    Scene::new(6, 6, rotation, &flat_map(6, 6), objects)
}

#[test]
fn flights_are_painted_after_the_whole_map_oldest_first() {
    // A flight over the first tile of the map, then a tree on the last one, then another flight.
    let scene = flights_scene(
        0,
        &[
            (Kind::Flight, 10, 10),
            (Kind::Fixed, 330, 330),
            (Kind::Flight, 330, 10),
        ],
    );
    let order = paint_order(&scene);
    let n = order.len();
    assert_eq!(order[n - 2..], [Item::Object(0), Item::Object(2)]);
    assert!(order.contains(&Item::Object(1)));
}

#[test]
fn a_flights_shadow_is_painted_with_the_tile_under_its_shadow_point_after_its_objects() {
    let at = |order: &[Item], item| order.iter().position(|&i| i == item);
    // The tile (0, 4) holds a tree; the flight, 300 units up and to the right of its shadow point
    // at rotation 0, has its shadow there.
    let tree = (Kind::Fixed, 16, 4 * 64 + 16);
    let scene = flights_scene(0, &[(Kind::Flight, 300, 0), tree]);
    let order = paint_order(&scene);
    assert_eq!(
        at(&order, Item::Object(1)).map(|p| p + 1),
        at(&order, Item::Shadow(0))
    );
    // Another rotation moves the point: (+300, +300) at rotation 1 is off the tile (0, 4).
    let scene = flights_scene(1, &[(Kind::Flight, 300, 0), tree]);
    assert_eq!(at(&paint_order(&scene), Item::Shadow(0)), None);
    // A point off the map has no shadow.
    let scene = flights_scene(0, &[(Kind::Flight, 10, 10)]);
    assert!(
        !paint_order(&scene)
            .iter()
            .any(|i| matches!(i, Item::Shadow(_)))
    );
}

#[test]
fn shadows_of_one_tile_are_drawn_oldest_first() {
    // Three flights over the same point: equal sort keys, so the list order shows.
    let scene = flights_scene(0, &[(Kind::Flight, 300, 0); 3]);
    let shadows: Vec<Item> = paint_order(&scene)
        .into_iter()
        .filter(|i| matches!(i, Item::Shadow(_)))
        .collect();
    assert_eq!(shadows, [Item::Shadow(0), Item::Shadow(1), Item::Shadow(2)]);
}

#[test]
fn a_flights_shadow_is_sorted_with_the_temporary_entities_of_its_tile() {
    // The shadow point (10, 310) is on tile (0, 4), the overlay stands there at view y 64.
    let flight = |z| Object {
        z,
        kind: Kind::Flight,
        ..unit(310, 10)
    };
    let paint = |z| {
        let overlay = Object {
            kind: Kind::Overlay,
            ..unit(10, 266)
        };
        let scene = Scene::new(6, 6, 0, &flat_map(6, 6), vec![flight(z), overlay]);
        let order = paint_order(&scene);
        let at = |item| order.iter().position(|&i| i == item).unwrap();
        at(Item::Shadow(0)) < at(Item::Object(1))
    };
    // View y -75 at z 0, 125 at z -200.
    assert!(paint(0));
    assert!(!paint(-200));
}

#[test]
fn a_flights_shadow_over_a_tank_is_painted_over_the_water_with_its_temporary_entities() {
    // The centre (352, 352) of the tank tile (5, 5) is the shadow point of this flight at rotation 1.
    let flight = Object {
        kind: Kind::Flight,
        ..unit(52, 52)
    };
    let afloat = Object {
        z: 48,
        ..unit_on(5, 5)
    };
    let overlay = Object {
        kind: Kind::Overlay,
        ..unit_on(5, 5)
    };
    let scene = tank_scene_on(8, 4, 1, 3, 2, vec![afloat, flight, overlay]);
    let items = paint_order(&scene);
    let at = |wanted: Item| position(&items, |&i| i == wanted);
    assert_eq!(
        items.iter().filter(|&&i| i == Item::Shadow(9)).count(),
        1,
        "once"
    );
    let last_surface = items
        .iter()
        .rposition(|i| matches!(i, Item::Surface { .. }))
        .unwrap();
    let first_face = position(&items, |i| matches!(i, Item::Face { .. }));
    // After the water and the afloat layer, before the overlays and the front walls.
    assert!(last_surface < at(Item::Shadow(9)));
    assert!(at(Item::Object(8)) < at(Item::Shadow(9)));
    assert!(at(Item::Shadow(9)) < at(Item::Object(10)));
    assert!(at(Item::Shadow(9)) < first_face);
}

#[test]
fn step_6_draws_the_temporary_entities_from_the_last_attached() {
    // Two overlays and a shadow on the tank tile (5, 5): the shadow, then the overlays, the later
    // one in the vector first.
    let flight = Object {
        kind: Kind::Flight,
        ..unit(52, 52)
    };
    let overlay = |dx| Object {
        kind: Kind::Overlay,
        ..unit(5 * 64 + 20 + dx, 5 * 64 + 20)
    };
    let scene = tank_scene_on(8, 4, 1, 3, 2, vec![overlay(0), overlay(10), flight]);
    let items = paint_order(&scene);
    let last = items
        .iter()
        .rposition(|i| matches!(i, Item::Surface { .. }))
        .unwrap();
    assert_eq!(
        items[last + 1..]
            .iter()
            .filter(|i| matches!(i, Item::Shadow(_) | Item::Object(8..=9)))
            .copied()
            .collect::<Vec<_>>(),
        [Item::Shadow(10), Item::Object(9), Item::Object(8)]
    );
}

#[test]
fn equal_temporary_entities_of_an_ordinary_tile_keep_the_reverse_of_attachment() {
    // Two overlays at the same point tie on every key: the later one is painted first.
    let overlay = Object {
        kind: Kind::Overlay,
        ..unit(10, 10)
    };
    let scene = Scene::new(2, 2, 0, &flat_map(2, 2), vec![overlay, overlay]);
    let order = paint_order(&scene);
    let at = |item| order.iter().position(|&i| i == item).unwrap();
    assert!(at(Item::Object(1)) < at(Item::Object(0)));
}

#[test]
fn a_flights_shadow_over_a_tile_painted_one_by_one_is_drawn_once() {
    let tree = Object {
        kind: Kind::Fixed,
        height: 5,
        ..unit_on(5, 5)
    };
    let flight = Object {
        kind: Kind::Flight,
        ..unit(52, 52)
    };
    let overlay = Object {
        kind: Kind::Overlay,
        ..unit_on(5, 5)
    };
    let items = paint_order(&tank_scene_on(8, 4, 1, 3, 2, vec![tree, flight, overlay]));
    let at = |wanted: Item| position(&items, |&i| i == wanted);
    assert_eq!(items.iter().filter(|i| **i == Item::Shadow(9)).count(), 1);
    assert!(at(Item::Object(8)) < at(Item::Shadow(9)));
    // The overlay comes in both passes, the shadow in the first only.
    assert_eq!(items.iter().filter(|i| **i == Item::Object(10)).count(), 2);
    let first = at(Item::Object(10));
    assert!(at(Item::Shadow(9)) < first);
}

#[test]
fn a_shadow_over_a_tank_is_placed_at_the_floor_not_the_water() {
    let mut tiles = flat_map(4, 4);
    tiles.iter_mut().for_each(|t| t.elevation = 3);
    let mut scene = Scene::new(4, 4, 0, &tiles, Vec::new());
    let spec = TankSpec {
        tile: (1, 1),
        gate: (-1, -1),
        height: 5,
        level: 4,
    };
    scene.set_tanks(&[spec], &[]);
    assert_eq!(scene.tank_of(5), Some(0));
    assert_eq!(scene.shadow_height(96, 96), Some(48));
    assert_eq!(scene.surface(5), Some(48 + 64));
    // Off the map, negative or huge: no height, no shadow.
    assert_eq!(scene.shadow_height(-1, 0), None);
    assert_eq!(scene.shadow_height(i32::MIN, i32::MAX), None);
    assert_eq!(scene.shadow_height(i32::MAX, 0), None);
}

#[test]
fn the_shadow_point_is_300_units_away_on_both_axes_for_each_rotation() {
    let at = |r| crate::render::order::shadow_point(r, 1000, 2000);
    assert_eq!(
        [at(0), at(1), at(2), at(3), at(4)],
        [
            (700, 2300),
            (1300, 2300),
            (1300, 1700),
            (700, 1700),
            (700, 2300)
        ]
    );
    assert_eq!(
        crate::render::order::shadow_point(0, i32::MIN, i32::MAX),
        (i32::MIN, i32::MAX)
    );
}

#[test]
fn an_object_that_paints_last_goes_after_the_others_of_its_tile() {
    let unit = |y: i32, late: bool| Object {
        late,
        ..unit(32, y)
    };
    // Rotation 0: the smaller y is higher on the screen and goes first, unless it paints last.
    let scene = Scene::new(
        1,
        1,
        0,
        &flat_map(1, 1),
        vec![unit(10, true), unit(50, false), unit(30, false)],
    );
    assert_eq!(
        paint_order(&scene)[1..],
        [Item::Object(2), Item::Object(1), Item::Object(0)]
    );
}

/// A frame of 2 pixels, palette index 1, with the given offsets.
pub(crate) fn frame_file() -> Vec<u8> {
    let mut out = Vec::new();
    for field in [1u16, 2, 0, 0, 0] {
        out.extend(field.to_le_bytes());
    }
    out.extend([1, 0, 2, 1, 1]);
    out
}

#[test]
fn a_map_is_drawn_from_the_cache_on_a_black_background() {
    let mut palette = 2u32.to_le_bytes().to_vec();
    palette.extend([0, 0, 0, 255, 200, 100, 50, 255]);
    let mut members = vec![
        (
            "terrain/tiletex.cfg".to_string(),
            b"[ttGrass]\ntype=0\n".to_vec(),
        ),
        ("ztats/00.pal".to_string(), palette),
    ];
    for variation in 0..9 {
        members.push((format!("ztats/0000{variation:02x}.lle"), frame_file()));
    }
    let members: Vec<(&str, Vec<u8>)> = members
        .iter()
        .map(|(n, c)| (n.as_str(), c.clone()))
        .collect();
    let install = Install::new("render", &members);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = Zoo {
        version: 106,
        locale: 1033,
        width: 2,
        height: 2,
        tiles: flat_map(2, 2),
        ..Default::default()
    };
    let (image, summary) = MapRenderer::new(&vfs, &catalogue).render(&zoo, 0).unwrap();
    assert_eq!(
        summary,
        Summary {
            width: 2,
            height: 2,
            tiles_cached: 4,
            ..Summary::default()
        }
    );
    // The canvas holds the four diamonds: 128 by 65 pixels, tile (0,0)'s ground picture with its
    // top left at (32, 0) of the view, which is (32, 32) here.
    assert_eq!((image.width, image.height), (128, 65));
    let at = |x: usize, y: usize| image.pixels[(y * 128 + x) * 4..][..4].to_vec();
    let [r, g, b] = screen([200, 100, 50]);
    assert_eq!(at(32, 32), [r, g, b, 255]);
    assert_eq!(at(33, 32), [r, g, b, 255]);
    assert_eq!(at(0, 0), [0, 0, 0, 255]);
}

/// A palette file of the given colours (R, G, B), with the fourth byte 255.
pub(crate) fn palette_file(colors: &[[u8; 3]]) -> Vec<u8> {
    let mut out = (colors.len() as u32).to_le_bytes().to_vec();
    for [r, g, b] in colors {
        out.extend([*r, *g, *b, 255]);
    }
    out
}

/// A map of one flat tile with the given entities, which all stand in its middle.
pub(crate) fn tile_with(entities: &[(&str, &str, &str)]) -> Zoo {
    let entity = |(class, type_name, subtype): &(&str, &str, &str)| crate::zoo::Entity {
        class: class.to_string(),
        type_name: type_name.to_string(),
        subtype: subtype.to_string(),
        body_size: None,
        common: Some(crate::zoo::Common {
            x: 32,
            y: 32,
            z: 0,
            rotation: 0,
            id: 1,
            name: String::new(),
            colors: Vec::new(),
            fence: None,
            ..Default::default()
        }),
    };
    Zoo {
        version: 106,
        locale: 1033,
        width: 1,
        height: 1,
        tiles: flat_map(1, 1),
        entities: entities.iter().map(entity).collect(),
        ..Default::default()
    }
}

/// An install whose terrain cache holds `frame` for the one grass tile.
pub(crate) fn cache_install(name: &str, frame: Vec<u8>) -> Install {
    cache_install_with(name, frame, &[])
}

/// As [`cache_install`], with more members.
pub(crate) fn cache_install_with(name: &str, frame: Vec<u8>, extra: &[(&str, Vec<u8>)]) -> Install {
    let mut palette = 2u32.to_le_bytes().to_vec();
    palette.extend([0, 0, 0, 255, 200, 100, 50, 255]);
    let mut members = vec![
        (
            "terrain/tiletex.cfg".to_string(),
            b"[ttGrass]\ntype=0\n".to_vec(),
        ),
        ("ztats/00.pal".to_string(), palette),
    ];
    for variation in 0..9 {
        members.push((format!("ztats/0000{variation:02x}.lle"), frame.clone()));
    }
    let mut members: Vec<(&str, Vec<u8>)> = members
        .iter()
        .map(|(n, c)| (n.as_str(), c.clone()))
        .collect();
    members.extend(extra.iter().cloned());
    Install::new(name, &members)
}

/// The members that give every shape of the one-tile map a grid line: a red pixel above the
/// ground picture's first pixel.
pub(crate) fn grid_members() -> Vec<(&'static str, Vec<u8>)> {
    use crate::bitmap::tests::{RED, WHITE, bmp24};
    let line = bmp24(&[vec![WHITE, RED], vec![WHITE, WHITE]], false);
    vec![
        (
            "tile.cfg",
            b"[0]\nnorthgrid=grid.bmp\neastgrid=grid.bmp\n".to_vec(),
        ),
        ("grid.bmp", line),
    ]
}

#[test]
fn a_window_of_the_view_is_drawn_from_its_top_left_view_space_point() {
    // The ground picture of the one tile is two pixels, its top left at the view-space point
    // (32, 0).
    let install = cache_install("render-window", frame_file());
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = tile_with(&[]);
    let draw = |window| {
        let options = Options {
            window: Some(window),
            ..Options::default()
        };
        MapRenderer::new(&vfs, &catalogue).render_with(&zoo, 0, &options)
    };
    let (image, summary) = draw((31, -1, 4, 3)).unwrap();
    assert_eq!((image.width, image.height), (4, 3));
    let [r, g, b] = screen([200, 100, 50]);
    let (black, ground) = ([0, 0, 0, 255], [r, g, b, 255]);
    let rows: Vec<&[[u8; 4]]> = image.pixels.as_chunks::<4>().0.chunks(4).collect();
    assert_eq!(rows[0], [black; 4]);
    assert_eq!(rows[1], [black, ground, ground, black]);
    assert_eq!(rows[2], [black; 4]);
    // The summary still counts the whole map.
    assert_eq!(summary.tiles_cached, 1);
    // A window far from the map, with extreme positions, is black and never panics.
    let (image, _) = draw((i32::MIN, i32::MAX, 3, 2)).unwrap();
    assert_eq!(image.pixels, [0, 0, 0, 255].repeat(6));
    // A window without area or beyond the pixel limit is an error.
    assert!(draw((0, 0, 0, 5)).is_err());
    assert!(draw((0, 0, u32::MAX, u32::MAX)).is_err());
}

/// Draws each window from `staged` and checks it against the same window cut from `whole`, the
/// picture of the whole map whose top left pixel is the view-space point `origin`, black outside.
fn check_windows(
    staged: &Staged,
    whole: &Framebuffer,
    origin: (i32, i32),
    windows: &[(i32, i32, u32, u32)],
) {
    for &(x, y, w, h) in windows {
        let mut canvas = Framebuffer::new(w, h);
        staged.draw(&mut canvas, x, y, 0, false);
        let mut want = Framebuffer::new(w, h);
        want.fill([0, 0, 0, 255]);
        for row in 0..h as i64 {
            for column in 0..w as i64 {
                let from = (
                    i64::from(x) + column - i64::from(origin.0),
                    i64::from(y) + row - i64::from(origin.1),
                );
                if (0..i64::from(whole.width)).contains(&from.0)
                    && (0..i64::from(whole.height)).contains(&from.1)
                {
                    let at = (from.1 as usize * whole.width as usize + from.0 as usize) * 4;
                    let to = (row as usize * w as usize + column as usize) * 4;
                    want.pixels[to..to + 4].copy_from_slice(&whole.pixels[at..at + 4]);
                }
            }
        }
        assert!(canvas.pixels == want.pixels, "window {x},{y} {w}x{h}");
    }
}

#[test]
fn staged_scroll_matches_full_draw_across_directions_and_zooms() {
    let install = cache_install_with("render-scroll", frame_file(), &grid_members());
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = Zoo {
        width: 8,
        height: 8,
        tiles: flat_map(8, 8),
        ..tile_with(&[])
    };
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    let staged = renderer.stage(&zoo, 0, false).unwrap();
    for grid in [false, true] {
        for zoom in [-2, 0, 2] {
            let mut canvas = Framebuffer::new(120, 90);
            let mut pos = (10, -20);
            staged.draw(&mut canvas, pos.0, pos.1, zoom, grid);
            for (dx, dy) in [
                (7, 0),
                (-11, 0),
                (0, 9),
                (0, -13),
                (15, 11),
                (-17, 13),
                (19, -7),
                (-5, -19),
                (80, 60),
                (-200, 0),
            ] {
                let next = (pos.0 + dx, pos.1 + dy);
                staged.scroll(&mut canvas, pos, next, zoom, grid);
                let mut want = Framebuffer::new(120, 90);
                staged.draw(&mut want, next.0, next.1, zoom, grid);
                assert!(
                    canvas.pixels == want.pixels,
                    "grid {grid} zoom {zoom} from {pos:?} by ({dx}, {dy})"
                );
                pos = next;
            }
        }
    }
}

#[test]
fn switching_the_blending_drops_the_staged_grounds() {
    let install = cache_install("render-blending", frame_file());
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = Zoo {
        width: 2,
        height: 2,
        tiles: flat_map(2, 2),
        ..tile_with(&[])
    };
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    renderer.stage(&zoo, 0, false).unwrap();
    assert!(!renderer.set_blending(true), "already on");
    assert!(renderer.grounds.is_some(), "no change keeps the grounds");
    assert!(renderer.set_blending(false));
    assert!(renderer.grounds.is_none(), "the other setting stages again");
}

#[test]
fn the_animations_of_a_type_are_made_once_per_renderer() {
    let install = cache_install("render-type-anims", frame_file());
    let vfs = Vfs::open(&install.0).unwrap();
    let mut catalogue = Catalogue::default();
    let ini = "[Animations]\nidle = idle\nunder2 = walls/u.ani\nempty\n";
    catalogue
        .types
        .push(crate::fixtures::ty("tankwall", "glass", "g", ini));
    let ty = &catalogue.types[0];
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    let first = renderer.animations_of(ty);
    assert_eq!(*first, *ty.animations());
    assert!(Rc::ptr_eq(&first, &renderer.animations_of(ty)), "made once");
    for name in ["idle", "under2", "empty", "missing"] {
        let member = ty.animation_named(name).and_then(|a| a.member);
        assert_eq!(renderer.animation_member(ty, name), member, "{name}");
    }
}

#[test]
fn one_staging_draws_any_window_like_the_whole_map() {
    let install = cache_install("render-staged", frame_file());
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = Zoo {
        width: 2,
        height: 2,
        tiles: flat_map(2, 2),
        ..tile_with(&[])
    };
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    let (whole, _) = renderer.render(&zoo, 0).unwrap();
    let staged = renderer.stage(&zoo, 0, false).unwrap();
    assert_eq!(staged.size().unwrap(), (whole.width, whole.height));
    let origin = staged.origin();
    // The ground of the first tile has its top left at (32, 0) of the view.
    assert_eq!(origin, (0, -32));
    let windows = [
        (origin.0, origin.1, whole.width, whole.height),
        (31, -1, 4, 3),
        (33, 0, 1, 1),
        (-5, -40, 200, 100),
        (60, 10, 30, 20),
        (i32::MIN, i32::MIN, 5, 5),
        (i32::MAX, i32::MAX, 5, 5),
        (i32::MIN, 0, 3, 3),
        (0, i32::MAX, 3, 3),
        (i32::MAX - 2, -1, 3, 3),
    ];
    check_windows(&staged, &whole, origin, &windows);
    // The same staging draws again, and the caches kept their pictures.
    assert!(!renderer.flats.is_empty());
    check_windows(&staged, &whole, origin, &windows[..3]);
}

#[test]
fn a_map_over_the_pixel_limit_is_refused_before_any_staging() {
    let install = cache_install("render-huge", frame_file());
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    // The largest map a 32 MiB file can hold: 1831 by 1831 tiles, 117184 by 58593 pixels.
    let zoo = Zoo {
        width: 1831,
        height: 1831,
        tiles: flat_map(1831, 1831),
        ..tile_with(&[])
    };
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    assert!(renderer.stage(&zoo, 0, false).is_err());
    assert!(renderer.flats.is_empty() && renderer.rendered.is_empty());
    let window = Options {
        window: Some((0, 0, 64, 64)),
        ..Options::default()
    };
    assert!(renderer.render_with(&zoo, 0, &window).is_err());
    assert!(renderer.render(&zoo, 0).is_err());
}

#[test]
fn windows_at_the_extremes_of_view_space_never_overflow() {
    // The picture has offsets, which are subtracted from a position that is already far away.
    let mut frame = Vec::new();
    for field in [1u16, 2, 5, 7, 0] {
        frame.extend(field.to_le_bytes());
    }
    frame.extend([1, 0, 2, 1, 1]);
    let install = cache_install("render-window-extreme", frame);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = tile_with(&[]);
    for x in [i32::MIN, 0, i32::MAX] {
        for y in [i32::MIN, 0, i32::MAX] {
            let options = Options {
                window: Some((x, y, 2, 2)),
                ..Options::default()
            };
            let _ = MapRenderer::new(&vfs, &catalogue).render_with(&zoo, 0, &options);
        }
    }
}

#[test]
fn no_units_leaves_out_animals_guests_staff_and_ambient_animals() {
    use crate::sprite::tests::{sized, sprite_file};
    let mut frame = Vec::new();
    for field in [1u16, 1, 0, 0, 0] {
        frame.extend(field.to_le_bytes());
    }
    frame.extend([1, 0, 1, 1]);
    let ani = b"[animation]\ndir0 = a\ndir1 = b\nanimation = N\nx1 = 3\n".to_vec();
    let definition = b"[Animations]\nidle = idle\n".to_vec();
    let install = Install::new(
        "render-no-units",
        &[
            (
                "scenery.cfg",
                b"[objects]\nfoliage\n[foliage]\ntree = tree.ai\n".to_vec(),
            ),
            ("guests.cfg", b"[guests]\nman = man.ai\n".to_vec()),
            ("ambient.cfg", b"[ambient]\nbird = bird.ai\n".to_vec()),
            ("tree.ai", definition.clone()),
            ("man.ai", definition.clone()),
            ("bird.ai", definition),
            ("objects/tree/idle/idle.ani", ani.clone()),
            ("guests/man/idle/idle.ani", ani.clone()),
            ("ambient/ambient/bird/idle/idle.ani", ani),
            ("a/b/N", sprite_file(None, 1, &[sized(&frame)])),
            (
                "animals/Lion/lion.pal",
                palette_file(&[[255, 0, 255], [1, 2, 3]]),
            ),
        ],
    );
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = tile_with(&[
        ("objects", "foliage", "tree"),
        ("guests", "man", ""),
        ("ambient", "ambient", "bird"),
    ]);
    let drawn = |no_units| {
        let options = Options {
            no_units,
            ..Options::default()
        };
        let (_, summary) = MapRenderer::new(&vfs, &catalogue)
            .render_with(&zoo, 0, &options)
            .unwrap();
        (summary.objects_drawn, summary.objects_missing)
    };
    assert_eq!(drawn(false), (3, 0));
    assert_eq!(drawn(true), (1, 0));
}

#[test]
fn a_unit_is_drawn_with_the_animation_and_frame_it_holds() {
    use crate::sprite::tests::{sized, sprite_file};
    let mut frame = Vec::new();
    for field in [1u16, 1, 0, 0, 0] {
        frame.extend(field.to_le_bytes());
    }
    frame.extend([1, 0, 1, 1]);
    let ani =
        |dir: &str| format!("[animation]\ndir0 = a\ndir1 = {dir}\nanimation = N\n").into_bytes();
    let install = Install::new(
        "render-shown",
        &[
            ("guests.cfg", b"[guests]\nman = man.ai\n".to_vec()),
            (
                "man.ai",
                b"[Animations]\nidle = idle\nwalk = walk\n".to_vec(),
            ),
            ("guests/man/idle/idle.ani", ani("idle")),
            ("guests/man/walk/walk.ani", ani("walk")),
            ("a/idle/N", sprite_file(None, 1, &[sized(&frame)])),
            (
                "a/walk/N",
                sprite_file(None, 3, &[sized(&frame), sized(&frame), sized(&frame)]),
            ),
            (
                "animals/Lion/lion.pal",
                palette_file(&[[255, 0, 255], [1, 2, 3]]),
            ),
        ],
    );
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = tile_with(&[("guests", "man", "")]);
    // The member and the frame of the picture of the guest, whose id is 1.
    let drawn = |shown: Option<(&str, u32)>| {
        let extra = Extra {
            shown: (shown.into_iter())
                .map(|(animation, frame)| Shown {
                    id: 1,
                    animation: animation.into(),
                    frame,
                })
                .collect(),
            ..Extra::default()
        };
        let staged = MapRenderer::new(&vfs, &catalogue)
            .stage_with(&zoo, 0, false, &extra)
            .unwrap();
        let pics: Vec<_> = staged
            .pictures()
            .filter_map(|(p, _)| match &p.pic {
                Pic::Anim(anim, _, _, frame) => Some((anim.set.files[0].clone(), *frame)),
                _ => None,
            })
            .collect();
        assert_eq!(pics.len(), 1);
        pics[0].clone()
    };
    let at = |file: &str, frame| (file.to_string(), frame);
    assert_eq!(drawn(None), at("a/idle/N", 0));
    assert_eq!(drawn(Some(("walk", 2))), at("a/walk/N", 2));
    // A frame the picture lacks is the last one; an animation the type lacks is the idle one.
    assert_eq!(drawn(Some(("walk", 99))), at("a/walk/N", 2));
    assert_eq!(drawn(Some(("run", 1))), at("a/idle/N", 0));
}

#[test]
fn a_helicopter_is_drawn_with_the_animation_and_frame_it_holds_in_every_phase() {
    use crate::sprite::tests::{sized, sprite_file};
    let mut frame = Vec::new();
    for field in [1u16, 1, 0, 0, 0] {
        frame.extend(field.to_le_bytes());
    }
    frame.extend([1, 0, 1, 1]);
    let phases = ["idle", "warmup", "level", "fly", "fire"];
    let mut files = vec![
        ("staff.cfg", b"[staff]\nhelicopter = h.ai\n".to_vec()),
        (
            "h.ai",
            b"[Animations]\nidle = idle/idle.ani\nwarmup = warmup/warmup.ani\nlevel = level/level.ani\nfly = fly/fly.ani\nfire = fire/fire.ani\n"
                .to_vec(),
        ),
    ];
    let paths: Vec<_> = phases
        .iter()
        .map(|n| (format!("{n}/{n}.ani"), format!("a/{n}/N")))
        .collect();
    for (name, (ani_path, sprite_path)) in phases.iter().zip(&paths) {
        let ani = format!("[animation]\ndir0 = a\ndir1 = {name}\nanimation = N\n");
        files.push((ani_path.as_str(), ani.into_bytes()));
        files.push((
            sprite_path.as_str(),
            sprite_file(None, 3, &[sized(&frame), sized(&frame), sized(&frame)]),
        ));
    }
    let install = Install::new("render-helicopter", &files);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = tile_with(&[("helicopter", "helicopter", "")]);
    let drawn = |animation: &str, frame| {
        let extra = Extra {
            shown: vec![Shown {
                id: 1,
                animation: animation.into(),
                frame,
            }],
            ..Extra::default()
        };
        let staged = MapRenderer::new(&vfs, &catalogue)
            .stage_with(&zoo, 0, false, &extra)
            .unwrap();
        let pics: Vec<_> = staged
            .pictures()
            .filter_map(|(p, _)| match &p.pic {
                Pic::Anim(anim, _, _, frame) => Some((anim.set.files[0].clone(), *frame)),
                _ => None,
            })
            .collect();
        assert_eq!(pics.len(), 1);
        pics[0].clone()
    };
    // Taking off, flying, hovering, firing and resting: the held animation, and its frame.
    for (n, phase) in phases.iter().enumerate() {
        for frame in 0..3 {
            assert_eq!(
                drawn(phase, frame as u32),
                (format!("a/{phase}/N"), frame),
                "phase {n}"
            );
        }
    }
}

#[test]
fn a_tank_animal_is_drawn_with_the_animation_and_frame_its_player_holds() {
    use crate::sprite::tests::{sized, sprite_file};
    let mut frame = Vec::new();
    for field in [1u16, 1, 0, 0, 0] {
        frame.extend(field.to_le_bytes());
    }
    frame.extend([1, 0, 1, 1]);
    let ani =
        |dir: &str| format!("[animation]\ndir0 = a\ndir1 = {dir}\nanimation = N\n").into_bytes();
    let names = ["idle", "subidle", "surfidle", "surfswim", "undersurfswim"];
    let mut files = vec![
        ("animals.cfg", b"[animals]\nlion = lion.ai\n".to_vec()),
        (
            "lion.ai",
            b"[Animations]\nidle = idle\nsubidle = subidle\nsurfidle = surfidle\nsurfswim = surfswim\nundersurfswim = undersurfswim\n\n[Characteristics/Integers]\ncHasUnderwaterSection = 1\n"
                .to_vec(),
        ),
    ];
    let paths: Vec<_> = names
        .iter()
        .map(|n| (format!("{n}/{n}.ani"), format!("a/{n}/N")))
        .collect();
    for (name, (ani_path, sprite_path)) in names.iter().zip(&paths) {
        files.push((ani_path.as_str(), ani(name)));
        files.push((
            sprite_path.as_str(),
            sprite_file(None, 3, &[sized(&frame), sized(&frame), sized(&frame)]),
        ));
    }
    let install = Install::new("render-tank-held", &files);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let mut zoo = tile_with(&[("animals", "lion", "")]);
    // In a tank (mode 3), at a height that is neither the floor nor the surface.
    let common = zoo.entities[0].common.as_mut().unwrap();
    (common.movement_mode, common.z) = (3, 20);
    let drawn = |shown: Option<(&str, u32)>| {
        let extra = Extra {
            shown: (shown.into_iter())
                .map(|(animation, frame)| Shown {
                    id: 1,
                    animation: animation.into(),
                    frame,
                })
                .collect(),
            ..Extra::default()
        };
        let staged = MapRenderer::new(&vfs, &catalogue)
            .stage_with(&zoo, 0, false, &extra)
            .unwrap();
        let pics: Vec<_> = staged
            .pictures()
            .filter_map(|(p, _)| match &p.pic {
                Pic::Anim(anim, _, _, frame) => Some((anim.set.files[0].clone(), *frame)),
                _ => None,
            })
            .collect();
        assert_eq!(pics.len(), 1);
        pics[0].clone()
    };
    let at = |file: &str, frame| (file.to_string(), frame);
    // What the player holds, whatever the height: its move animation, or its base.
    assert_eq!(drawn(Some(("surfswim", 2))), at("a/surfswim/N", 2));
    assert_eq!(drawn(Some(("subidle", 1))), at("a/subidle/N", 1));
    assert_eq!(drawn(Some(("surfidle", 0))), at("a/surfidle/N", 0));
    // Nothing held: the plain idle, no rest picture chosen by the height.
    assert_eq!(drawn(None), at("a/idle/N", 0));
    // The under picture is named from the directory of the held animation's file, with its frame.
    let scene = Scene::new(
        4,
        4,
        0,
        &flat_map(4, 4),
        vec![Object {
            z: 20,
            ..unit_on(1, 1)
        }],
    );
    let under = |name: &str, frame| {
        let meta = Meta {
            ty: &catalogue.types[0],
            colors: &[],
            life: None,
            off: false,
            clock: None,
            mode: 3,
            portal: false,
            food: 0,
            tint: None,
            wall: 0,
            connector: false,
            shown: Some((name, frame)),
            idle: None,
            look: None,
        };
        let mut out = Vec::new();
        MapRenderer::new(&vfs, &catalogue).under(&scene, &meta, 0, &mut out);
        out.into_iter()
            .map(|p| match p.pic {
                Pic::Anim(anim, _, _, frame) => (anim.set.files[0].clone(), frame),
                _ => panic!("not an animation"),
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(under("surfswim", 2), [at("a/undersurfswim/N", 2)]);
    assert_eq!(under("surfswim", 99), [at("a/undersurfswim/N", 2)]);
    assert!(
        under("surfidle", 1).is_empty(),
        "this type has no undersurfidle"
    );
}

#[test]
fn a_trash_can_shows_empty_up_to_12_pieces_and_half_from_13_and_never_full() {
    use crate::sprite::tests::{sized, sprite_file};
    let mut frame = Vec::new();
    for field in [1u16, 1, 0, 0, 0] {
        frame.extend(field.to_le_bytes());
    }
    frame.extend([1, 0, 1, 1]);
    let ani =
        |dir: &str| format!("[animation]\ndir0 = a\ndir1 = {dir}\nanimation = N\n").into_bytes();
    let picture = || sprite_file(None, 1, &[sized(&frame)]);
    let install = Install::new(
        "render-can",
        &[
            ("bldg.cfg", b"[building]\ntrshcan = can.ai\n".to_vec()),
            (
                "can.ai",
                b"[Animations]\nempty = idle\nhalf = half\nfull = full\n".to_vec(),
            ),
            ("objects/trshcan/idle/idle.ani", ani("idle")),
            ("objects/trshcan/half/half.ani", ani("half")),
            ("objects/trshcan/full/full.ani", ani("full")),
            ("a/idle/N", picture()),
            ("a/half/N", picture()),
            ("a/full/N", picture()),
        ],
    );
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let drawn = |pieces: i32, fixes: bool| {
        let mut zoo = tile_with(&[("building", "building", "trshcan")]);
        zoo.entities[0].common.as_mut().unwrap().food = pieces;
        let mut renderer = MapRenderer::new(&vfs, &catalogue);
        renderer.fixes = fixes;
        let staged = renderer
            .stage_with(&zoo, 0, false, &Extra::default())
            .unwrap();
        let pics: Vec<_> = staged
            .pictures()
            .filter_map(|(p, _)| match &p.pic {
                Pic::Anim(anim, ..) => Some(anim.set.files[0].clone()),
                _ => None,
            })
            .collect();
        assert_eq!(pics.len(), 1);
        pics[0].clone()
    };
    for (pieces, member) in [
        (0, "a/idle/N"),
        (12, "a/idle/N"),
        (13, "a/half/N"),
        (25, "a/half/N"),
        (i32::MAX, "a/half/N"),
        (-1, "a/idle/N"),
    ] {
        assert_eq!(drawn(pieces, false), member, "{pieces} pieces");
    }
    assert_eq!(drawn(24, true), "a/half/N");
    assert_eq!(drawn(25, true), "a/full/N");
}

#[test]
fn a_trash_can_shows_full_above_24_pieces_in_the_enhanced_build() {
    // #319: the original tests `half` first; the enhanced build shows `full` above 24.
    let rest = |pieces, fixes| {
        let can = crate::fixtures::ty("building", "building", "trshcan", "");
        rest_name(&can, None, false, pieces, fixes).unwrap()
    };
    for (pieces, want) in [
        (0, "empty"),
        (12, "empty"),
        (13, "half"),
        (24, "half"),
        (25, "full"),
        (i32::MAX, "full"),
        (-1, "empty"),
        (i32::MIN, "empty"),
    ] {
        assert_eq!(rest(pieces, true), want, "{pieces} pieces");
        assert_eq!(rest(pieces, false), want.replace("full", "half"));
    }
}

/// An install with four guest types (`small`, `mid`, `big` and `huge` by footprint, `small` with
/// the height 10, faces offsets of 20 for `mid`, -5 for `big` and 99999999999 for `huge`) whose pictures are one frame of height 1 with the offsets
/// (8, 4), the three marker pictures of one frame of height `marker` with its offsets at its
/// middle, and the two faces of three frames of 125 ms.
fn marker_install(name: &str, marker: u16) -> Install {
    use crate::sprite::tests::{sized, sprite_file};
    let record = |height: u16, (y, x): (u16, u16)| {
        let mut frame = Vec::new();
        for field in [height, 1, y, x, 0] {
            frame.extend(field.to_le_bytes());
        }
        // Each row covers its one pixel.
        frame.extend([1, 0, 1, 1].repeat(usize::from(height)));
        sized(&frame)
    };
    let one_frame = |height, offsets| sprite_file(None, 1, &[record(height, offsets)]);
    let (unit, selection) = (
        one_frame(1, (4, 8)),
        one_frame(marker, (marker / 2, marker / 2)),
    );
    let ani = |dirs: &str| format!("[animation]\n{dirs}animation = N\n").into_bytes();
    let ai = |keys: &str| format!("[Animations]\nidle = idle\n[Characteristics/Integers]\n{keys}");
    let mut members: Vec<(String, Vec<u8>)> = vec![
        (
            "guests.cfg".into(),
            b"[guests]\nsmall = small.ai\nmid = mid.ai\nbig = big.ai\nhuge = huge.ai\n".to_vec(),
        ),
        (
            "small.ai".into(),
            ai("cHeight = 10\ncEggFootprintX = 3\ncEggFootprintY = 1\ncBoxFootprintX = 6\n")
                .into_bytes(),
        ),
        ("bldg.cfg".into(), b"[building]\npost = post.ai\n".to_vec()),
        ("post.ai".into(), ai("cFootprintX = 2\n").into_bytes()),
        (
            "objects/post/idle/idle.ani".into(),
            ani("dir0 = a\ndir1 = idle\n"),
        ),
        // The post's animated frame is empty; its background frame (offsets 10, 8) is the one a
        // marker follows (9.2).
        (
            "a/idle/N".into(),
            sprite_file(Some(1), 1, &[record(0, (0, 0)), record(1, (10, 8))]),
        ),
        (
            "mid.ai".into(),
            ai("cFootprintX = 2\ncFootprintY = 4\ncFacesYOffset = 20\n").into_bytes(),
        ),
        (
            "big.ai".into(),
            ai("cFootprintX = 5\ncFacesYOffset = -5\n").into_bytes(),
        ),
        (
            "huge.ai".into(),
            ai("cFootprintX = 5\ncFacesYOffset = 99999999999\n").into_bytes(),
        ),
        (
            "animals/Lion/lion.pal".into(),
            palette_file(&[[255, 0, 255], [200, 100, 50]]),
        ),
    ];
    for name in ["small", "mid", "big", "huge"] {
        let dirs = format!("dir0 = guests\ndir1 = {name}\ndir2 = idle\n");
        members.push((format!("guests/{name}/idle/idle.ani"), ani(&dirs)));
        members.push((format!("guests/{name}/idle/N"), unit.clone()));
    }
    for name in ["selsmall", "selmed", "sellarge"] {
        let dirs = format!("dir0 = ui\ndir1 = select\ndir2 = {name}\n");
        members.push((format!("ui/select/{name}/{name}.ani"), ani(&dirs)));
        members.push((format!("ui/select/{name}/N"), selection.clone()));
    }
    let face = record(1, (0, 0));
    for name in ["smile", "frown"] {
        let dirs = format!("dir0 = objects\ndir1 = {name}\ndir2 = idle\n");
        members.push((format!("objects/{name}/idle/idle.ani"), ani(&dirs)));
        let frames = sprite_file(None, 3, &[face.clone(), face.clone(), face.clone()]);
        members.push((format!("objects/{name}/idle/N"), frames));
    }
    let members: Vec<_> = members
        .iter()
        .map(|(n, d)| (n.as_str(), d.clone()))
        .collect();
    Install::new(name, &members)
}

/// The sprite members, anchors and frames of the pictures of a zoo with one guest of type `ty`,
/// whose id is 1, with `extra`, and the number of pictures that pick an entity.
fn extra_pics(
    install: &Install,
    ty: &str,
    extra: &Extra,
) -> (Vec<(String, i32, i32, usize)>, usize) {
    extra_pics_of(install, ("guests", ty, ""), extra)
}

/// [`extra_pics`] for the one entity `(class, type, subtype)`.
fn extra_pics_of(
    install: &Install,
    entity: (&str, &str, &str),
    extra: &Extra,
) -> (Vec<(String, i32, i32, usize)>, usize) {
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let staged = MapRenderer::new(&vfs, &catalogue)
        .stage_with(&tile_with(&[entity]), 0, false, extra)
        .unwrap();
    let pics = staged
        .pictures()
        .filter_map(|(p, _)| match &p.pic {
            Pic::Anim(anim, _, _, at) => Some((anim.set.files[0].clone(), p.x, p.y - p.lift, *at)),
            _ => None,
        })
        .collect();
    (pics, staged.hits.iter().flatten().count())
}

/// [`extra_pics`] without the frames, when `selected` carries the marker.
fn marker_pics(
    install: &Install,
    ty: &str,
    selected: Option<u32>,
) -> (Vec<(String, i32, i32)>, usize) {
    let extra = Extra {
        selected,
        ..Extra::default()
    };
    let (pics, picks) = extra_pics(install, ty, &extra);
    let pics = pics.into_iter().map(|(m, x, y, _)| (m, x, y)).collect();
    (pics, picks)
}

#[test]
fn the_selected_unit_gets_a_marker_by_its_footprint_after_its_picture() {
    let install = marker_install("render-marker", 1);
    let (alone, picks) = marker_pics(&install, "small", None);
    assert_eq!(alone.len(), 1);
    let (unit, x, y) = alone[0].clone();
    // Nothing selected, or another unit: no marker.
    assert_eq!(marker_pics(&install, "small", Some(2)).0, alone);
    // The unit frame's offsets are (8, 4): left 2, up 4 + 5 + half the marker's height (0).
    let (pics, marked) = marker_pics(&install, "small", Some(1));
    assert_eq!(
        pics,
        [(unit, x, y), ("ui/select/selsmall/N".into(), x - 2, y - 9)]
    );
    // The marker is not a picture of the unit: a pick cannot land on it.
    assert_eq!(marked, picks);
    assert_eq!(
        marker_pics(&install, "mid", Some(1)).0[1].0,
        "ui/select/selmed/N"
    );
    assert_eq!(
        marker_pics(&install, "big", Some(1)).0[1].0,
        "ui/select/sellarge/N"
    );
}

#[test]
fn a_selected_building_gets_the_marker_too_and_an_egg_or_a_crate_its_own_footprint() {
    let install = marker_install("render-marker-kinds", 1);
    let pics = |entity, form| {
        let extra = Extra {
            selected: Some(1),
            form,
            ..Extra::default()
        };
        let (pics, picks) = extra_pics_of(&install, entity, &extra);
        (pics.get(1).map(|p| p.0.clone()), pics.len(), picks)
    };
    // A building of footprint 2 gets the medium marker, not picked.
    let building = ("building", "building", "post");
    assert_eq!(
        pics(building, Form::Plain),
        (Some("ui/select/selmed/N".into()), 2, 1)
    );
    // Nothing selected: its picture alone.
    let extra = Extra::default();
    assert_eq!(extra_pics_of(&install, building, &extra).0.len(), 1);
    // The unit `small` is 1 x 1; its egg is 3 x 1 and its crate 6 x 2 (the other number is 2).
    let small = ("guests", "small", "");
    for (form, marker) in [
        (Form::Plain, "selsmall"),
        (Form::Egg, "selmed"),
        (Form::Crate, "sellarge"),
    ] {
        assert_eq!(
            pics(small, form).0,
            Some(format!("ui/select/{marker}/N")),
            "{form:?}"
        );
    }
    // A type with no egg or crate keys has 2 x 2 for both: the medium marker for a 5 x 1 one.
    let big = ("guests", "big", "");
    assert_eq!(
        pics(big, Form::Plain).0,
        Some("ui/select/sellarge/N".into())
    );
    for form in [Form::Egg, Form::Crate] {
        assert_eq!(pics(big, form).0, Some("ui/select/selmed/N".into()));
    }
}

#[test]
fn the_marker_of_an_object_with_a_background_frame_follows_that_frame() {
    // The marker is 6 high (half 3): up by 10 + 5 + 3 and left by 8 / 4, from the anchor.
    let install = marker_install("render-marker-background", 6);
    let extra = Extra {
        selected: Some(1),
        ..Extra::default()
    };
    let (pics, _) = extra_pics_of(&install, ("building", "building", "post"), &extra);
    let (building, marker) = (&pics[0], &pics[1]);
    assert_eq!(marker.0, "ui/select/selmed/N");
    assert_eq!((marker.1, marker.2), (building.1 - 2, building.2 - 18));
}

#[test]
fn the_marker_height_is_its_own_frame_height() {
    // The marker is 6 high and the type 10 (half 5): the shift is 4 + 5 + 3, and the marker's
    // bottom edge (anchor - offset + height, its offset being 3) ends 5 above the unit's frame.
    let install = marker_install("render-marker-height", 6);
    let pics = marker_pics(&install, "small", Some(1)).0;
    let (unit, marker) = (&pics[0], &pics[1]);
    assert_eq!(marker.2, unit.2 - 12);
    assert_eq!(marker.2 - 3 + 6, unit.2 - 4 - 5);
}

#[test]
fn a_window_mended_where_a_staging_differs_is_the_window_drawn_again() {
    use crate::sprite::tests::{sized, sprite_file};
    // A one pixel frame of the palette colour `index`.
    let frame = |index: u8| {
        let mut data = Vec::new();
        for field in [1u16, 1, 0, 0, 0] {
            data.extend(field.to_le_bytes());
        }
        data.extend([1, 0, 1, index]);
        sized(&data)
    };
    let ani =
        |dir: &str| format!("[animation]\ndir0 = a\ndir1 = {dir}\nanimation = N\n").into_bytes();
    let install = cache_install_with(
        "render-mend",
        frame_file(),
        &[
            ("guests.cfg", b"[guests]\nman = man.ai\n".to_vec()),
            (
                "man.ai",
                b"[Animations]\nidle = idle\nwalk = walk\n".to_vec(),
            ),
            ("guests/man/idle/idle.ani", ani("idle")),
            ("guests/man/walk/walk.ani", ani("walk")),
            ("a/idle/N", sprite_file(None, 1, &[frame(1)])),
            (
                "a/walk/N",
                sprite_file(None, 3, &[frame(1), frame(2), frame(1)]),
            ),
            (
                "animals/Lion/lion.pal",
                palette_file(&[[255, 0, 255], [200, 0, 0], [0, 200, 0]]),
            ),
        ],
    );
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = tile_with(&[("guests", "man", "")]);
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    let mut elsewhere = tile_with(&[("guests", "man", "")]);
    if let Some(common) = elsewhere.entities[0].common.as_mut() {
        (common.x, common.y) = (44, 20);
    }
    let mut stage = |zoo: &Zoo, frame: Option<u32>, rotation| {
        let extra = Extra {
            shown: frame
                .into_iter()
                .map(|frame| Shown {
                    id: 1,
                    animation: "walk".into(),
                    frame,
                })
                .collect(),
            ..Extra::default()
        };
        renderer.stage_with(zoo, rotation, false, &extra).unwrap()
    };
    let (idle, step1, step2, same, away) = (
        stage(&zoo, None, 0),
        stage(&zoo, Some(1), 0),
        stage(&zoo, Some(2), 0),
        stage(&zoo, Some(2), 0),
        stage(&elsewhere, Some(1), 0),
    );
    for zoom in [-2, 0, 2] {
        for grid in [false, true] {
            let b = idle.bounds_at(zoom);
            let (x, y) = (b[0] as i32 - 8, b[1] as i32 - 8);
            let size = (160, 120);
            let draw = |staged: &Staged| {
                let mut canvas = Framebuffer::new(size.0, size.1);
                staged.draw(&mut canvas, x, y, zoom, grid);
                canvas
            };
            // The third pair has the same pixels: the frame of the walk is the idle one.
            let pairs = [(&idle, &step1), (&step1, &step2), (&step2, &idle)];
            // A unit that moved leaves its old place.
            let pairs = pairs.into_iter().chain([(&step1, &away), (&away, &idle)]);
            for (k, (old, new)) in pairs.enumerate() {
                let mut canvas = draw(old);
                let rects = new.changes(old, size, (x, y), zoom, grid).unwrap();
                assert!(!rects.is_empty(), "zoom {zoom}");
                new.redraw(&mut canvas, x, y, zoom, grid, &rects);
                assert!(canvas.pixels == draw(new).pixels, "zoom {zoom} grid {grid}");
                // A picture one pixel high is not drawn zoomed out.
                assert!(zoom < 0 || k == 2 || canvas.pixels != draw(old).pixels);
            }
            // Nothing differs between two stagings of the same things.
            assert_eq!(step2.changes(&same, size, (x, y), zoom, grid), Some(vec![]));
        }
    }
    // Another rotation or another map cannot be mended.
    let turned = stage(&zoo, Some(1), 1);
    assert_eq!(turned.changes(&step1, (160, 120), (0, 0), 0, false), None);
    // A rectangle is clipped to the window, and nothing outside is left to draw.
    assert_eq!(
        step1.changes(&idle, (1, 1), (i32::MIN, i32::MIN), 0, false),
        Some(vec![])
    );
}

#[test]
fn each_reaction_draws_its_face_over_its_unit_at_the_frame_of_its_age() {
    let install = marker_install("render-faces", 1);
    let faces = |ty: &str, faces: &[(u32, bool, u32)]| {
        let extra = Extra {
            faces: faces.to_vec(),
            ..Extra::default()
        };
        extra_pics(&install, ty, &extra)
    };
    let (alone, picks) = faces("small", &[]);
    let (x, y) = (alone[0].1, alone[0].2);
    // Another unit's reaction draws nothing here.
    assert_eq!(faces("small", &[(2, true, 0)]).0, alone);
    // At the unit's anchor (no offset), a frame per 125 ms, held on the last one; not picked.
    let (pics, n) = faces("small", &[(1, true, 0), (1, false, 250), (1, true, 1249)]);
    let face = |m: &str, f| (format!("objects/{m}/idle/N"), x, y, f);
    assert_eq!(
        pics[1..],
        [face("smile", 0), face("frown", 2), face("smile", 2)]
    );
    assert_eq!(n, picks);
    // Up by the type's faces offset, after the marker.
    let extra = Extra {
        selected: Some(1),
        faces: vec![(1, false, 124)],
        ..Extra::default()
    };
    let pics = extra_pics(&install, "mid", &extra).0;
    assert_eq!(pics.len(), 3);
    assert_eq!(
        pics[2],
        ("objects/frown/idle/N".into(), pics[0].1, pics[0].2 - 20, 0)
    );
    // A negative offset puts it lower; a huge one is clamped, not a failure.
    let pics = extra_pics(&install, "big", &extra).0;
    assert_eq!(pics[2].2, pics[0].2 + 5);
    let pics = extra_pics(&install, "huge", &extra).0;
    assert_eq!(pics[2].2, pics[0].2.saturating_sub(i32::MAX));
}

#[test]
fn a_face_that_ends_is_mended_where_it_was_drawn() {
    use crate::sprite::tests::{sized, sprite_file};
    // A one pixel frame of the palette colour `index`.
    let frame = |index: u8| {
        let mut data = Vec::new();
        for field in [1u16, 1, 0, 0, 0] {
            data.extend(field.to_le_bytes());
        }
        data.extend([1, 0, 1, index]);
        sized(&data)
    };
    let ani = |dirs: &str| format!("[animation]\n{dirs}animation = N\n").into_bytes();
    let face = |name: &str| {
        let dirs = format!("dir0 = objects\ndir1 = {name}\ndir2 = idle\n");
        [
            (format!("objects/{name}/idle/idle.ani"), ani(&dirs)),
            (
                format!("objects/{name}/idle/N"),
                sprite_file(None, 3, &[frame(1), frame(1), frame(2)]),
            ),
        ]
    };
    let mut members = vec![
        (
            "guests.cfg".to_string(),
            b"[guests]\nman = man.ai\n".to_vec(),
        ),
        (
            "man.ai".to_string(),
            b"[Animations]\nidle = idle\n[Characteristics/Integers]\ncFacesYOffset = 20\n".to_vec(),
        ),
        (
            "guests/man/idle/idle.ani".to_string(),
            ani("dir0 = a\ndir1 = idle\n"),
        ),
        ("a/idle/N".to_string(), sprite_file(None, 1, &[frame(1)])),
        (
            "animals/Lion/lion.pal".to_string(),
            palette_file(&[[255, 0, 255], [200, 0, 0], [0, 200, 0]]),
        ),
    ];
    members.extend(face("smile"));
    members.extend(face("frown"));
    let members: Vec<_> = members
        .iter()
        .map(|(n, d)| (n.as_str(), d.clone()))
        .collect();
    let install = cache_install_with("render-face-mend", frame_file(), &members);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    let mut stage = |faces: Vec<(u32, bool, u32)>| {
        let extra = Extra {
            faces,
            ..Extra::default()
        };
        let zoo = tile_with(&[("guests", "man", "")]);
        renderer.stage_with(&zoo, 0, false, &extra).unwrap()
    };
    // The face rises 20 pixels above its unit: a smile, a frown at another frame, none.
    let (smile, frown, none) = (
        stage(vec![(1, true, 0)]),
        stage(vec![(1, false, 250)]),
        stage(vec![]),
    );
    for zoom in [0, 2] {
        let b = none.bounds_at(zoom);
        let (x, y) = (b[0] as i32 - 8, b[1] as i32 - 60);
        let size = (160, 160);
        let draw = |staged: &Staged| {
            let mut canvas = Framebuffer::new(size.0, size.1);
            staged.draw(&mut canvas, x, y, zoom, false);
            canvas
        };
        for (old, new) in [(&smile, &none), (&none, &smile), (&smile, &frown)] {
            let mut canvas = draw(old);
            assert!(canvas.pixels != draw(new).pixels, "zoom {zoom}");
            let rects = new.changes(old, size, (x, y), zoom, false).unwrap();
            new.redraw(&mut canvas, x, y, zoom, false, &rects);
            assert!(canvas.pixels == draw(new).pixels, "zoom {zoom}");
        }
    }
}

#[test]
fn the_faces_offset_is_in_pixels_of_the_zoom() {
    let install = marker_install("render-faces-zoom", 1);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let extra = Extra {
        faces: vec![(1, true, 0)],
        ..Extra::default()
    };
    let staged = MapRenderer::new(&vfs, &catalogue)
        .stage_with(&tile_with(&[("guests", "mid", "")]), 0, false, &extra)
        .unwrap();
    assert_eq!(staged.own.len(), 2);
    // The face rises by the offset (20) at every zoom, and is not scaled with the unit.
    for zoom in [-2, 0, 2] {
        let level = Zoom::from_value(zoom);
        let [unit, face] = [0, 1].map(|i| staged.own[i].0.anchor(0, zoom, level));
        assert_eq!((unit.0, unit.1 - face.1), (face.0, 20), "zoom {zoom}");
    }
}

#[test]
fn a_raised_face_is_drawn_when_its_lifted_box_meets_the_window() {
    let install = marker_install("render-faces-cull", 1);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let extra = Extra {
        faces: vec![(1, true, 0)],
        ..Extra::default()
    };
    let staged = MapRenderer::new(&vfs, &catalogue)
        .stage_with(&tile_with(&[("guests", "mid", "")]), 0, false, &extra)
        .unwrap();
    let (face, b) = &staged.own[1];
    assert_eq!(face.lift, 20);
    // The frame is one pixel at the anchor, which is already raised.
    let (x, y) = (b[0] as i32, face.anchor(0, 0, Zoom::Normal).1 as i32);
    // A window of that row, far above where the unraised face would be.
    let (mut window, mut whole) = (Framebuffer::new(1, 1), Framebuffer::new(1, 41));
    staged.draw(&mut window, x, y, 0, false);
    staged.draw(&mut whole, x, y, 0, false);
    assert!(window.pixels.chunks(4).any(|p| p != [0, 0, 0, 255]));
    assert!(window.pixels == whole.pixels[..window.pixels.len()]);
}

/// A small deterministic pseudo-random sequence.
fn random(seed: &mut u64) -> u64 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *seed >> 33
}

#[test]
fn every_tile_and_object_is_painted_exactly_once_on_a_messy_map() {
    let mut seed = 7;
    for round in 0..40 {
        let size = 12;
        let mut tiles = flat_map(size, size);
        for _ in 0..30 {
            let (x, y) = (
                random(&mut seed) as usize % size,
                random(&mut seed) as usize % size,
            );
            let d = 2 * (random(&mut seed) as usize % 4);
            let (dx, dy) = [(0, -1), (0, 0), (1, 0), (0, 0), (0, 1), (0, 0), (-1, 0)][d];
            if x as i32 + dx >= 0
                && y as i32 + dy >= 0
                && x as i32 + dx < size as i32
                && y as i32 + dy < size as i32
            {
                step(&mut tiles, size, x, y, d);
            }
        }
        let mut objects = Vec::new();
        for _ in 0..120 {
            let kind = [
                Kind::Unit,
                Kind::Fixed,
                Kind::Edge,
                Kind::Path,
                Kind::Overlay,
            ][random(&mut seed) as usize % 5];
            objects.push(Object {
                kind,
                x: random(&mut seed) as i32 % (64 * size as i32),
                y: random(&mut seed) as i32 % (64 * size as i32),
                z: 0,
                facing: random(&mut seed) as u32 % 8,
                footprint: (
                    1 + random(&mut seed) as i32 % 6,
                    1 + random(&mut seed) as i32 % 6,
                ),
                late: random(&mut seed).is_multiple_of(4),
                height: 0,
                platform: false,
            });
        }
        let r = (round % 4) as u8;
        let scene = Scene::new(size, size, r, &tiles, objects);
        let items = paint_order(&scene);
        let count = |item: Item| items.iter().filter(|&&i| i == item).count();
        for t in 0..size * size {
            assert_eq!(count(Item::Terrain(t)), 1, "round {round}, tile {t}");
        }
        for (o, object) in scene.objects.iter().enumerate() {
            let item = match object.kind {
                _ if !scene.is_placed(o) => continue,
                Kind::Edge
                    if scene.edge_object(
                        scene.tile_at(object.x, object.y).unwrap(),
                        object.facing as usize,
                    ) == Some(o) =>
                {
                    Item::Edge(o)
                }
                Kind::Path
                    if scene.path_of(scene.tile_at(object.x, object.y).unwrap()) == Some(o) =>
                {
                    Item::Path(o)
                }
                _ => Item::Object(o),
            };
            assert_eq!(count(item), 1, "round {round}, object {o}");
        }
    }
}

#[test]
fn absurd_heights_and_positions_give_an_error_or_a_picture_never_a_panic() {
    let install = Install::new("render-absurd", &[]);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let mut tiles = flat_map(3, 3);
    for (i, tile) in tiles.iter_mut().enumerate() {
        tile.elevation = [i32::MAX, i32::MIN, 1_000_000, -7, 5][i % 5];
        tile.shape = (i * 37) as u8;
        tile.edges = (i * 91) as u8;
        tile.terrain = (i * 53) as u8;
    }
    let entity = |class: &str, x: i32, y: i32, z: i32| crate::zoo::Entity {
        class: class.into(),
        type_name: "x".into(),
        subtype: "y".into(),
        body_size: None,
        common: Some(crate::zoo::Common {
            x,
            y,
            z,
            rotation: u32::MAX,
            id: 1,
            name: String::new(),
            colors: Vec::new(),
            fence: None,
            ..Default::default()
        }),
    };
    let zoo = Zoo {
        version: 106,
        locale: 1033,
        width: 3,
        height: 3,
        tiles,
        entities: vec![
            entity("objects", i32::MAX, i32::MIN, i32::MAX),
            entity("fences", -1, 5, i32::MIN),
            entity("paths", 100, 100, 0),
        ],
        ..Default::default()
    };
    for r in 0..8 {
        let _ = MapRenderer::new(&vfs, &catalogue).render(&zoo, r);
    }
}

#[test]
fn a_tile_the_cache_lacks_is_rendered_at_run_time() {
    // A 6 by 6 red texture, 24 bits, rows bottom up.
    let mut texture = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 6, 0, 24, 0];
    texture.extend([0, 0, 255].repeat(36));
    let install = Install::new(
        "render-ground",
        &[
            (
                "terrain/tiletex.cfg",
                b"[ttGrass]\ntype=0\ntexture=terrain/g.tga\n".to_vec(),
            ),
            ("terrain/g.tga", texture),
        ],
    );
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = Zoo {
        version: 106,
        locale: 1033,
        width: 2,
        height: 2,
        tiles: flat_map(2, 2),
        ..Default::default()
    };
    let (image, summary) = MapRenderer::new(&vfs, &catalogue).render(&zoo, 0).unwrap();
    assert_eq!(
        (
            summary.tiles_cached,
            summary.tiles_rendered,
            summary.ground_missing
        ),
        (0, 4, 0)
    );
    assert_eq!(
        image.pixels[(32 * image.width as usize + 32) * 4..][..4],
        [255, 0, 0, 255]
    );
}

#[test]
fn cliffs_are_drawn_from_the_root_bitmaps_when_the_converted_copies_are_missing() {
    use crate::bitmap::tests::{RED, WHITE, bmp24};
    let mut fringe = String::new();
    for piece in (1..=5).chain(11..=15) {
        fringe += &format!("[{piece}]\nimage=fringe\\f.bmp\n");
    }
    let bitmap = bmp24(&[vec![WHITE, RED], vec![WHITE, WHITE]], false);
    let mut tiles = flat_map(2, 2);
    tiles[0].elevation = 2;
    step(&mut tiles, 2, 0, 0, 2);
    step(&mut tiles, 2, 0, 0, 4);
    let zoo = Zoo {
        version: 106,
        locale: 1033,
        width: 2,
        height: 2,
        tiles,
        ..Default::default()
    };
    let cliffs = |members: &[(&str, Vec<u8>)]| {
        let install = Install::new("render-bitmaps", members);
        let vfs = Vfs::open(&install.0).unwrap();
        let catalogue = Catalogue::load(&vfs).unwrap();
        let (_, summary) = MapRenderer::new(&vfs, &catalogue).render(&zoo, 0).unwrap();
        (summary.cliffs_drawn, summary.cliffs_missing)
    };
    let config = ("fringe.cfg", fringe.into_bytes());
    let without = cliffs(std::slice::from_ref(&config));
    assert!(without.1 > 0 && without.0 == 0, "{without:?}");
    let with = cliffs(&[config, ("fringe/f.bmp", bitmap)]);
    assert_eq!(with, (without.1, 0));
}

#[test]
fn the_grid_lines_of_every_tile_are_drawn_only_with_the_grid_on() {
    let install = cache_install_with("render-grid", frame_file(), &grid_members());
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = tile_with(&[]);
    for zoom in [-2, 0, 2] {
        let draw = |grid| {
            let options = Options {
                grid,
                zoom,
                ..Options::default()
            };
            let (image, _) = MapRenderer::new(&vfs, &catalogue)
                .render_with(&zoo, 0, &options)
                .unwrap();
            image
        };
        let (off, on) = (draw(false), draw(true));
        assert_eq!(
            (off.width, off.height),
            (on.width, on.height),
            "zoom {zoom}"
        );
        let red = |image: &Framebuffer| {
            image
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[..3] == [255, 0, 0])
                .count()
        };
        assert_eq!(red(&off), 0, "zoom {zoom}");
        // A one-pixel line is thinned away when zoomed out (map drawing 8).
        assert_eq!(red(&on) > 0, zoom >= 0, "zoom {zoom}");
    }
}

#[test]
fn a_renderer_keeps_the_tiles_of_a_staging_only_while_the_ground_and_the_rotation_are_the_same() {
    let install = cache_install_with("render-again", frame_file(), &grid_members());
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let mut zoo = Zoo {
        width: 2,
        height: 1,
        tiles: flat_map(2, 1),
        ..tile_with(&[])
    };
    let picture = |renderer: &mut MapRenderer, zoo: &Zoo, rotation| {
        let staged = renderer.stage(zoo, rotation, false).unwrap();
        let (w, h) = staged.size().unwrap();
        let mut canvas = Framebuffer::new(w, h);
        let (x, y) = staged.origin();
        staged.draw(&mut canvas, x, y, 0, true);
        (canvas.pixels, staged.summary)
    };
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    let first = picture(&mut renderer, &zoo, 0);
    assert_eq!(picture(&mut renderer, &zoo, 0), first);
    // A raised corner: no picture in the cache and no grid lines for the shape.
    zoo.tiles[1].shape = 1;
    for rotation in [0, 1] {
        let fresh = picture(&mut MapRenderer::new(&vfs, &catalogue), &zoo, rotation);
        assert_ne!(fresh, first, "rotation {rotation}");
        assert_eq!(picture(&mut renderer, &zoo, rotation), fresh);
    }
}

#[test]
fn a_renderer_takes_no_picture_from_a_staging_whose_ground_edges_objects_or_marks_differ() {
    use crate::bitmap::tests::{WHITE, bmp24};
    const BLUE: [u8; 3] = [0, 0, 255];
    let palette = |c: [u8; 3]| {
        let mut p = 2u32.to_le_bytes().to_vec();
        p.extend([0, 0, 0, 255, c[0], c[1], c[2], 255]);
        p
    };
    // Two terrain types that blend. The first tile has a plain picture of its own and one for the
    // blend with its east neighbour; the picture of the second tile is rendered.
    let mut members = vec![
        (
            "terrain/tiletex.cfg".to_string(),
            b"[ttGrass]\ntype=0\n[ttSand]\ntype=1\n".to_vec(),
        ),
        ("ztats/00.pal".into(), palette([200, 0, 0])),
        (
            "ztatb/00/00000100/00000000/0000.pal".into(),
            palette([0, 200, 0]),
        ),
        ("ztatb/00/00000100/00000000/0000.lle".into(), frame_file()),
        (
            "fences.cfg".into(),
            b"[fences]\nrail = fence.ai\n[rail/subtypes]\nf\n".to_vec(),
        ),
        ("fence.ai".into(), Vec::new()),
        ("tile.cfg".into(), b"[0]\nhighlight=hl.bmp\n".to_vec()),
        (
            "hl.bmp".into(),
            bmp24(&[vec![WHITE, BLUE], vec![WHITE, WHITE]], false),
        ),
    ];
    for variation in 0..9 {
        members.push((format!("ztats/0000{variation:02x}.lle"), frame_file()));
    }
    let members: Vec<(&str, Vec<u8>)> = members
        .iter()
        .map(|(n, c)| (n.as_str(), c.clone()))
        .collect();
    let install = Install::new("render-inputs", &members);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let mut zoo = Zoo {
        width: 2,
        height: 1,
        tiles: flat_map(2, 1),
        ..tile_with(&[])
    };
    zoo.tiles[1].terrain = 1;
    let picture = |renderer: &mut MapRenderer, zoo: &Zoo, extra: &Extra| {
        let staged = renderer.stage_with(zoo, 0, false, extra).unwrap();
        let (w, h) = staged.size().unwrap();
        let mut canvas = Framebuffer::new(w, h);
        let (x, y) = staged.origin();
        staged.draw(&mut canvas, x, y, 0, true);
        canvas.pixels
    };
    // Each input changes what one renderer draws, as a fresh renderer draws it.
    let edit = |f: &dyn Fn(&mut Zoo)| {
        let mut next = zoo.clone();
        f(&mut next);
        next
    };
    // On the east edge of the first tile.
    let fence = || {
        let mut fence = tile_with(&[("fences", "rail", "f")]).entities;
        fence[0].common.as_mut().unwrap().rotation = 2;
        fence
    };
    let no = Extra::default();
    let marked = Extra {
        marks: vec![Mark {
            tile: 1,
            color: [64, 32, 96],
        }],
        ..no.clone()
    };
    let hidden = Extra {
        hidden: vec![1],
        ..no.clone()
    };
    let cases = [
        (zoo.clone(), no.clone()),
        (edit(&|z| z.entities = fence()), no.clone()),
        (edit(&|z| z.entities = fence()), hidden),
        (zoo.clone(), marked.clone()),
        (edit(&|z| z.tiles[1].terrain = 0), marked.clone()),
        (edit(&|z| step(&mut z.tiles, 2, 0, 0, 2)), marked.clone()),
    ];
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    let mut last = None;
    for (n, (zoo, extra)) in cases.iter().enumerate() {
        let fresh = picture(&mut MapRenderer::new(&vfs, &catalogue), zoo, extra);
        assert!(picture(&mut renderer, zoo, extra) == fresh, "case {n}");
        assert!(
            last.replace(fresh.clone()) != Some(fresh),
            "case {n} changes the picture"
        );
    }
}

#[test]
fn a_marked_tile_gets_its_highlight_in_the_colour_of_the_mark_and_frees_the_grid_behind_it() {
    use crate::bitmap::tests::{WHITE, bmp24};
    const BLUE: [u8; 3] = [0, 0, 255];
    let mut members = grid_members();
    members[0].1 = b"[0]\nnorthgrid=grid.bmp\neastgrid=grid.bmp\nhighlight=hl.bmp\n".to_vec();
    members.push((
        "hl.bmp",
        bmp24(&[vec![WHITE, BLUE], vec![WHITE, WHITE]], false),
    ));
    let install = cache_install_with("render-marks", frame_file(), &members);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = Zoo {
        width: 2,
        height: 1,
        tiles: flat_map(2, 1),
        ..tile_with(&[])
    };
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    let mut count = |marks: &[Mark], colour: [u8; 3]| {
        let staged = renderer
            .stage_with(
                &zoo,
                0,
                false,
                &Extra {
                    marks: marks.to_vec(),
                    ..Extra::default()
                },
            )
            .unwrap();
        let (w, h) = staged.size().unwrap();
        let mut canvas = Framebuffer::new(w, h);
        let (x, y) = staged.origin();
        staged.draw(&mut canvas, x, y, 0, true);
        let n = |c: [u8; 3]| {
            canvas
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[..3] == c)
                .count()
        };
        (n(colour), n(BLUE), n([255, 0, 0]))
    };
    let mark = |tile| Mark {
        tile,
        color: [64, 32, 96],
    };
    let (none, _, lines) = count(&[], screen([64, 32, 96]));
    assert_eq!(none, 0, "nothing is marked");
    let (marked, blue, _) = count(&[mark(0)], screen([64, 32, 96]));
    assert_eq!(
        (marked, blue),
        (1, 0),
        "one pixel, in the colour of the mark"
    );
    // The second tile is marked: the first one, behind it, draws one grid line less.
    let (_, _, fewer) = count(&[mark(1)], screen([64, 32, 96]));
    assert!(fewer < lines, "{fewer} against {lines}");
    // A mark on a tile that is not on the map is ignored.
    assert_eq!(count(&[mark(7)], screen([64, 32, 96])), (0, 0, lines));
}

#[test]
fn a_recoloured_building_is_drawn_with_the_colours_its_record_stores() {
    use crate::sprite::tests::{sized, sprite_file};
    const MARKER: [u8; 3] = [255, 0, 255];
    // One row of three pixels with the palette values 1, 2 and 3, anchored at their left end.
    let mut frame = Vec::new();
    for field in [1u16, 3, 0, 0, 0] {
        frame.extend(field.to_le_bytes());
    }
    frame.extend([1, 0, 3, 1, 2, 3]);
    let sprite = sprite_file(None, 1, &[sized(&frame)]);
    let definition = |flag: &str, fullpal: &str| {
        format!(
            "[Characteristics/Integers]\ncIsColorReplaced = {flag}\n[Animations]\nidle = idle\n\
             [colorrep]\ncolor = cr_color\nreplace = cr_part1\ndefaultpal = Pals\\Blue.pal\n\
             [cr_color]\nncolors = 2\nfullpal = {fullpal}\ncolorpal = color.pal\n"
        )
        .into_bytes()
    };
    let members = |flag: &str, fullpal: &str| {
        vec![
            ("bldg.cfg", b"[building]\nshed = shed.ai\n".to_vec()),
            ("shed.ai", definition(flag, fullpal)),
            // A group of two colours after two fixed ones (16 in the real data).
            (
                "building.ai",
                b"[cr_part1]\nncolors = 2\npal = pals/red.pal\npal = pals/blue.pal\n".to_vec(),
            ),
            (
                "objects/shed/idle/idle.ani",
                b"[animation]\ndir0 = a\ndir1 = b\nanimation = N\nx1 = 3\n".to_vec(),
            ),
            ("a/b/N", sprite.clone()),
            (
                "animals/Lion/lion.pal",
                palette_file(&[MARKER, [16; 3], [32; 3], [48; 3]]),
            ),
            ("color.pal", palette_file(&[MARKER, [80; 3]])),
            (
                "pals/red.pal",
                palette_file(&[MARKER, [96, 0, 0], [112, 0, 0]]),
            ),
            (
                "pals/blue.pal",
                palette_file(&[MARKER, [0, 0, 192], [0, 0, 208]]),
            ),
        ]
    };
    // The colours of the three pixels, from the left of the sprite file (this view is mirrored).
    let draw = |name: &str, flag: &str, fullpal: &str, stored: &[u8]| {
        let install = Install::new(name, &members(flag, fullpal));
        let vfs = Vfs::open(&install.0).unwrap();
        let catalogue = Catalogue::load(&vfs).unwrap();
        let zoo = Zoo {
            version: 106,
            locale: 1033,
            width: 1,
            height: 1,
            tiles: flat_map(1, 1),
            entities: vec![crate::zoo::Entity {
                class: "building".into(),
                type_name: "building".into(),
                subtype: "shed".into(),
                body_size: None,
                common: Some(crate::zoo::Common {
                    x: 32,
                    y: 32,
                    z: 0,
                    rotation: 0,
                    id: 1,
                    name: String::new(),
                    colors: stored.to_vec(),
                    fence: None,
                    ..Default::default()
                }),
            }],
            ..Default::default()
        };
        let (image, summary) = MapRenderer::new(&vfs, &catalogue).render(&zoo, 0).unwrap();
        assert_eq!(summary.objects_drawn, 1, "{summary}");
        let mut lit: Vec<[u8; 3]> = image
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| [p[0], p[1], p[2]])
            .filter(|p| *p != [0, 0, 0])
            .collect();
        lit.reverse();
        lit
    };
    // The palette of the sprite file is the one `fullpal` names, written with other letters and
    // another separator.
    let full = "Animals\\LION\\lion.pal";
    // Nothing stored: the default variant, which the definition names the same way.
    // The screen shows the colours reduced to 5-6-5.
    let blue = [[80; 3], [0, 0, 192], [0, 0, 208]].map(screen);
    let red = [[80; 3], [96, 0, 0], [112, 0, 0]].map(screen);
    assert_eq!(draw("recolour-default", "1", full, &[]), blue);
    assert_eq!(draw("recolour-first", "1", full, &[0]), red);
    assert_eq!(draw("recolour-second", "1", full, &[1, 7]), blue);
    // A choice beyond the variants, or a type that does not ask for it, keeps the plain palette.
    let plain = [[32; 3], [48; 3]].map(screen);
    assert_eq!(
        draw("recolour-beyond", "1", full, &[5]),
        [blue[0], plain[0], plain[1]]
    );
    assert_eq!(
        draw("recolour-off", "0", full, &[0]),
        [screen([16; 3]), plain[0], plain[1]]
    );
    // A sprite whose palette is not the `fullpal` one keeps its own fixed colours; only the
    // group takes the variant.
    let other = draw("recolour-other", "1", "objects/other/other.pal", &[0]);
    assert_eq!(other, [screen([16; 3]), red[1], red[2]]);
}

#[test]
fn a_new_building_starts_with_the_default_variant_of_each_colour_group() {
    let shed = |flag: &str, defaults: &str| {
        format!(
            "[Characteristics/Integers]\ncIsColorReplaced = {flag}\n\
             [colorrep]\ncolor = cr_color\nreplace = cr_part1\nreplace = cr_part2\n{defaults}\
             [cr_color]\nncolors = 2\n"
        )
        .into_bytes()
    };
    let groups = b"[cr_part1]\nncolors = 2\npal = pals/red.pal\npal = pals/blue.pal\n\
                   [cr_part2]\nncolors = 2\npal = pals/one.pal\npal = pals/two.pal\n"
        .to_vec();
    let choices = |name: &str, flag: &str, defaults: &str| {
        let install = Install::new(
            name,
            &[
                ("bldg.cfg", b"[building]\nshed = shed.ai\n".to_vec()),
                ("shed.ai", shed(flag, defaults)),
                ("building.ai", groups.clone()),
            ],
        );
        let vfs = Vfs::open(&install.0).unwrap();
        let catalogue = Catalogue::load(&vfs).unwrap();
        let ty = catalogue.types.iter().find(|t| t.subtype == b"shed");
        MapRenderer::new(&vfs, &catalogue).default_colors(ty.expect("the type exists"))
    };
    let both = "defaultpal = PALS\\Blue.pal\ndefaultpal = pals/two.pal\n";
    assert_eq!(choices("colours-both", "1", both), [1, 1]);
    // A default that is not among the variants, or none at all, is the first variant.
    let odd = "defaultpal = pals/blue.pal\ndefaultpal = pals/none.pal\n";
    assert_eq!(choices("colours-odd", "1", odd), [1, 0]);
    assert_eq!(choices("colours-none", "1", ""), [0, 0]);
    // A type that is not recoloured has nothing to store.
    assert!(choices("colours-off", "0", both).is_empty());
    assert!(choices("colours-missing", "x", both).is_empty());
}

/// A 4 by 4 map with a tank on the middle four tiles, `height` and `level` steps, a wall on every
/// outer edge of it (objects 0 to 7) and then the `extra` objects.
fn tank_scene(r: u8, height: i32, level: i32, extra: Vec<Object>) -> Scene {
    tank_scene_on(4, 1, r, height, level, extra)
}

/// The same on a `size` by `size` map, the tank on the four tiles from `(at, at)`.
fn tank_scene_on(size: i32, at: i32, r: u8, height: i32, level: i32, extra: Vec<Object>) -> Scene {
    let mut objects = Vec::new();
    for (tx, ty) in [(at, at), (at + 1, at), (at, at + 1), (at + 1, at + 1)] {
        for facing in [0u32, 2, 4, 6] {
            // The wall stands on the edge if there is no tank tile across it.
            let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][facing as usize / 2];
            if (at..=at + 1).contains(&(tx + dx)) && (at..=at + 1).contains(&(ty + dy)) {
                continue;
            }
            let (x, y) = match facing {
                0 => (64 * tx + 32, 64 * ty),
                2 => (64 * tx + 63, 64 * ty + 32),
                4 => (64 * tx + 32, 64 * ty + 63),
                _ => (64 * tx, 64 * ty + 32),
            };
            objects.push(Object {
                kind: Kind::Wall,
                facing,
                ..unit(x, y)
            });
        }
    }
    assert_eq!(objects.len(), 8);
    objects.extend(extra);
    let fences: Vec<bool> = objects.iter().map(|o| o.kind == Kind::Wall).collect();
    let n = size as usize;
    let mut scene = Scene::new(n, n, r, &flat_map(n, n), objects);
    scene.set_tanks(
        &[TankSpec {
            tile: (at, at),
            gate: (-1, -1),
            height,
            level,
        }],
        &fences,
    );
    scene
}

#[test]
fn ripples_come_with_the_water_and_go_with_the_level_and_the_purity() {
    let look = |scum| tank::Look {
        water: "salt".into(),
        glass: "glass".into(),
        scum,
    };
    let ripples = |level: i32, look: tank::Look| {
        let mut scene = tank_scene(0, 5, level, Vec::new());
        let before = scene.objects.len();
        let added = add_ripples(&mut scene, &[look], 16);
        assert_eq!(scene.objects.len(), before + added.len());
        added.len()
    };
    // One for each of the eight walls on the edges of the four tiles, at any level above 0.
    assert_eq!(ripples(0, look(None)), 0);
    assert_eq!(ripples(1, look(None)), 8);
    assert_eq!(ripples(4, look(None)), 8);
    // Not on water below the murky purity, and none for a tank without a look.
    assert_eq!(ripples(3, look(Some(([220, 230, 240], 200)))), 0);
    let mut scene = tank_scene(0, 5, 3, Vec::new());
    assert!(add_ripples(&mut scene, &[], 16).is_empty());
    // Each is against its own wall: the eight walls of the scene, each once.
    let mut scene = tank_scene(0, 5, 3, Vec::new());
    let mut walls = add_ripples(&mut scene, &[look(None)], 16);
    walls.sort_unstable();
    assert_eq!(walls, (0..8).collect::<Vec<_>>());
}

fn position(items: &[Item], wanted: impl Fn(&Item) -> bool) -> usize {
    items.iter().position(wanted).expect("the item is painted")
}

/// The tank scene with its gate on tile `(2, 2)`.
fn gated_scene(r: u8, extra: Vec<Object>) -> Scene {
    let mut scene = tank_scene(r, 3, 2, extra);
    let fences: Vec<bool> = scene.objects.iter().map(|o| o.kind == Kind::Wall).collect();
    scene.set_tanks(
        &[TankSpec {
            tile: (1, 1),
            gate: (2, 2),
            height: 3,
            level: 2,
        }],
        &fences,
    );
    scene
}

#[test]
fn a_unit_on_the_platform_is_drawn_after_it_and_the_others_before() {
    // Three units of the gate tile above the water: two on the platform, the one that a sort
    // would draw first listed last, and one on the ladder.
    let at = |y: i32, platform: bool| Object {
        y: 64 * 2 + y,
        z: 48,
        platform,
        ..unit_on(2, 2)
    };
    let (low, high, ladder) = (at(40, true), at(10, true), at(20, false));
    for r in 0..4u8 {
        let scene = gated_scene(r, vec![low, high, ladder]);
        let items = paint_order(&scene);
        let platform = position(&items, |i| matches!(i, Item::Platform(_)));
        let at = |o: usize| position(&items, |i| *i == Item::Object(o));
        assert!(at(10) < platform, "the ladder unit is cut by the platform");
        assert_eq!((at(8), at(9)), (platform + 1, platform + 2), "rotation {r}");
        let count = |o: usize| items.iter().filter(|&&i| i == Item::Object(o)).count();
        assert_eq!((count(8), count(9), count(10)), (1, 1, 1));
    }
}

#[test]
fn a_platform_unit_of_a_tile_by_tile_group_is_drawn_twice() {
    // An object under the water as tall as it is deep, on the gate tile.
    let pillar = Object {
        kind: Kind::Fixed,
        z: 8,
        height: 5,
        ..unit_on(2, 2)
    };
    let keeper = Object {
        z: 48,
        platform: true,
        ..unit_on(2, 2)
    };
    let ladder = Object {
        z: 48,
        ..unit_on(2, 2)
    };
    let scene = gated_scene(0, vec![pillar, keeper, ladder]);
    let items = paint_order(&scene);
    let platform = position(&items, |i| matches!(i, Item::Platform(_)));
    let seen = |o: usize| -> Vec<usize> {
        (0..items.len())
            .filter(|&n| items[n] == Item::Object(o))
            .collect()
    };
    assert_eq!(seen(9).len(), 2, "the sorted list keeps the unit");
    assert!(seen(9)[0] < platform && seen(9)[1] == platform + 1);
    assert_eq!(seen(10).len(), 1);
    assert!(seen(10)[0] < platform);
}

#[test]
fn a_tank_is_painted_in_layers_floor_walls_water_contents_front_walls() {
    // A unit under the water (surface at 16 * 2 = 32), one above it.
    let under = Object {
        z: 8,
        ..unit_on(1, 1)
    };
    let above = Object {
        z: 48,
        ..unit_on(2, 2)
    };
    for r in 0..4u8 {
        let scene = tank_scene(r, 3, 2, vec![under, above]);
        // The tiles of the tank and its eight walls are found.
        assert!(
            (0..8).all(|w| scene.wall_tank(w) == Some(0)),
            "rotation {r}"
        );
        let tiles = [5, 6, 9, 10];
        assert!(tiles.iter().all(|&t| scene.tank_of(t) == Some(0)));
        assert_eq!(scene.tank_of(0), None);
        let items = paint_order(&scene);
        let at = |wanted: Item| position(&items, |&i| i == wanted);
        let count = |wanted: fn(&Item) -> bool| items.iter().filter(|i| wanted(i)).count();
        // Which walls are at the back and at the front of the view.
        let front = [
            (4 + 8 - 2 * usize::from(r)) % 8,
            (6 + 8 - 2 * usize::from(r)) % 8,
        ];
        let is_front = |w: usize| front.contains(&(scene.objects[w].facing as usize));
        let (back, front): (Vec<usize>, Vec<usize>) = (0..8).partition(|&w| !is_front(w));

        let floor = tiles.iter().map(|&t| at(Item::Terrain(t))).max().unwrap();
        let (u, a) = (at(Item::Object(8)), at(Item::Object(9)));
        let surface = position(&items, |i| matches!(i, Item::Surface { .. }));
        let last_surface = items
            .iter()
            .rposition(|i| matches!(i, Item::Surface { .. }))
            .unwrap();
        for &w in &back {
            assert!(
                floor < at(Item::Edge(w)) && at(Item::Edge(w)) < u,
                "back wall {w}"
            );
        }
        // The shadow, then the submerged unit, the underwater pictures of the unit above, the
        // four pieces of the surface, and the unit above after all of them.
        assert!(at(Item::Shadow(8)) < u && u < at(Item::Under(9)));
        assert!(at(Item::Under(9)) < surface);
        assert!(last_surface < a);
        // The front walls come last, each after its faces.
        for &w in &front {
            assert!(a < at(Item::Edge(w)), "front wall {w}");
        }
        let first_face = position(&items, |i| matches!(i, Item::Face { .. }));
        assert!(a < first_face);
        assert_eq!(count(|i| matches!(i, Item::Surface { .. })), 4);
        assert_eq!(count(|i| matches!(i, Item::Quarter { .. })), 0);
        // Water faces up to the level and glass from there to the top of the walls.
        assert_eq!(count(|i| matches!(i, Item::Face { .. })), 4 * 2);
        let panes = |glass: fn(&Glass) -> bool| {
            items
                .iter()
                .filter(|i| matches!(i, Item::Pane { glass: g, .. } if glass(g)))
                .count()
        };
        assert_eq!(
            panes(|g| matches!(g, Glass::UpperLeft | Glass::UpperRight)),
            4
        );
        assert_eq!(
            panes(|g| matches!(g, Glass::LowerLeft | Glass::LowerRight)),
            4
        );
        // Every wall is painted once.
        for w in 0..8 {
            assert_eq!(items.iter().filter(|&&i| i == Item::Edge(w)).count(), 1);
        }
    }
}

#[test]
fn a_sparkle_is_painted_once_after_the_water_surface_whatever_its_height() {
    // One on the floor (a fresh water sparkle) and one at the surface, on the tank tile (1, 1).
    let sparkle = |z| Object {
        kind: Kind::Sparkle,
        z,
        ..unit_on(1, 1)
    };
    for r in 0..4u8 {
        let scene = tank_scene(r, 3, 2, vec![sparkle(0), sparkle(32)]);
        let items = paint_order(&scene);
        let last_surface = items
            .iter()
            .rposition(|i| matches!(i, Item::Surface { .. }))
            .unwrap();
        for o in [8, 9] {
            let drawn: Vec<usize> = (items.iter().enumerate())
                .filter(|(_, i)| **i == Item::Object(o))
                .map(|(at, _)| at)
                .collect();
            assert_eq!(drawn.len(), 1, "rotation {r} object {o}");
            assert!(last_surface < drawn[0], "after the water surface");
        }
    }
}

#[test]
fn a_tank_without_water_has_no_surface_and_no_shadows() {
    let scene = tank_scene(0, 3, 0, vec![unit_on(1, 1)]);
    let items = paint_order(&scene);
    assert!(!items.iter().any(|i| matches!(
        i,
        Item::Surface { .. } | Item::Face { .. } | Item::Shadow(_)
    )));
    // The glass goes all the way down.
    let panes = items
        .iter()
        .filter(|i| matches!(i, Item::Pane { .. }))
        .count();
    assert_eq!(panes, 8 * 3);
}

#[test]
fn an_object_that_reaches_the_surface_is_painted_with_quarters_of_the_water() {
    let quarters_of = |items: &[Item]| -> Vec<(usize, u8)> {
        items
            .iter()
            .filter_map(|i| match i {
                Item::Quarter { tile, quad, .. } => Some((*tile, *quad)),
                _ => None,
            })
            .collect()
    };
    let whole = |items: &[Item]| {
        items
            .iter()
            .filter(|i| matches!(i, Item::Surface { .. }))
            .count()
    };
    // A tree 5 steps tall in a tank with 2 steps of water. A tile with such an object starts a
    // sub-group of its own, painted tile by tile: the three other tiles keep a whole surface,
    // and the tile of the tree gets the quarters of the top and of the right quadrant (the tree
    // stands in the right one at this rotation) before the tree, the others after it.
    let tree = |tx, ty| Object {
        kind: Kind::Fixed,
        height: 5,
        ..unit_on(tx, ty)
    };
    for (tx, ty, tile) in [(1, 1, 5), (2, 2, 10), (2, 1, 6), (1, 2, 9)] {
        let items = paint_order(&tank_scene(0, 3, 2, vec![tree(tx, ty)]));
        let quarters = quarters_of(&items);
        assert_eq!(quarters.len(), 4, "tree on tile {tile}");
        assert!(quarters.iter().all(|&(t, _)| t == tile));
        assert_eq!(whole(&items), 3, "tree on tile {tile}");
        let tree_at = position(&items, |&i| i == Item::Object(8));
        assert_eq!(quarters_of(&items[..tree_at]), [(tile, 0), (tile, 1)]);
    }
}

#[test]
fn a_big_object_that_reaches_the_surface_keeps_its_tiles_in_one_sub_group() {
    // A statue of 2 by 2 tiles in the middle of the tank, taller than the water is deep: its
    // sub-group goes on over the tiles it stands on, so the whole tank is painted tile by tile.
    let statue = Object {
        kind: Kind::Fixed,
        height: 5,
        footprint: (4, 4),
        ..unit(128, 128)
    };
    let items = paint_order(&tank_scene(0, 3, 2, vec![statue]));
    let quarters = items
        .iter()
        .filter(|i| matches!(i, Item::Quarter { .. }))
        .count();
    assert_eq!(quarters, 16);
    assert!(!items.iter().any(|i| matches!(i, Item::Surface { .. })));
    // The statue is painted once.
    assert_eq!(items.iter().filter(|&&i| i == Item::Object(8)).count(), 1);
}

#[test]
fn the_area_of_a_tank_is_filled_up_to_the_habitat_fences_whatever_the_heights() {
    // A 4 by 4 map with a fence around the 2 by 2 tiles at the top left, and a cliff between two
    // of them: the fill does not look at heights.
    let mut tiles = flat_map(4, 4);
    step(&mut tiles, 4, 1, 0, 6);
    let mut fences = Vec::new();
    let mut objects = Vec::new();
    for (x, y, facing) in [
        (32, 128 - 1, 4),
        (96, 128 - 1, 4),
        (128 - 1, 32, 2),
        (128 - 1, 96, 2),
    ] {
        objects.push(Object {
            kind: Kind::Edge,
            facing,
            ..unit(x, y)
        });
        fences.push(true);
    }
    // A fence that is not a habitat fence ends nothing.
    objects.push(Object {
        kind: Kind::Edge,
        facing: 2,
        ..unit(64 * 2 + 63, 32)
    });
    fences.push(false);
    let mut scene = Scene::new(4, 4, 0, &tiles, objects);
    let spec = |tile| TankSpec {
        tile,
        gate: (-1, -1),
        height: 3,
        level: 2,
    };
    scene.set_tanks(&[spec((0, 0))], &fences);
    let inside: Vec<usize> = (0..16).filter(|&t| scene.tank_of(t).is_some()).collect();
    assert_eq!(inside, [0, 1, 4, 5]);
    // A second exhibit that starts inside takes the tiles over; one that starts outside stays
    // outside the fence.
    scene.set_tanks(&[spec((0, 0)), spec((1, 1))], &fences);
    assert!(inside.iter().all(|&t| scene.tank_of(t) == Some(1)));
    scene.set_tanks(&[spec((0, 0)), spec((3, 3))], &fences);
    assert_eq!(scene.tank_of(15), Some(1));
    assert_eq!(scene.tank_of(0), Some(0));
    assert_eq!((0..16).filter(|&t| scene.tank_of(t) == Some(1)).count(), 12);
}

#[test]
fn the_ground_height_follows_the_shape() {
    use super::order::ground_height;
    let tile = |elevation, shape| Tile {
        elevation,
        shape,
        ..flat()
    };
    assert_eq!(ground_height(&tile(3, 0x00), 32, 32), 48);
    assert_eq!(ground_height(&tile(0, 0x50), 64, 0), 16);
    assert_eq!(ground_height(&tile(0, 0x50), 32, 32), 8);
    assert_eq!(ground_height(&tile(0, 0x54), 32, 32), 16);
    assert_eq!(ground_height(&tile(-2, 0x01), 32, 32), -48);
}

#[test]
fn odd_tank_values_never_break_the_order() {
    let under = Object {
        z: -500,
        ..unit_on(1, 1)
    };
    for (height, level) in [(0, 0), (0, 5), (1, 1), (3, 9), (64, 64), (64, 0), (-3, -2)] {
        for r in 0..4u8 {
            let scene = tank_scene(r, height, level, vec![under]);
            let items = paint_order(&scene);
            for t in 0..16 {
                let n = items.iter().filter(|&&i| i == Item::Terrain(t)).count();
                assert_eq!(n, 1, "tile {t} at height {height}, level {level}");
            }
        }
    }
    // A tank whose tile is off the map owns no tile.
    let mut scene = Scene::new(2, 2, 0, &flat_map(2, 2), Vec::new());
    scene.set_tanks(
        &[TankSpec {
            tile: (-1, 7),
            gate: (5, 5),
            height: 3,
            level: 2,
        }],
        &[],
    );
    assert!((0..4).all(|t| scene.tank_of(t).is_none()));
    assert_eq!(paint_order(&scene).len(), 4);
}

#[test]
fn an_animal_outside_the_tank_movement_mode_casts_no_shadow() {
    let config = std::sync::Arc::new(
        Config::parse(b"[Characteristics/Integers]\ncUsesRealShadows = 1\n").unwrap(),
    );
    let ty = |class| EntityType {
        class,
        type_name: Vec::new(),
        subtype: Vec::new(),
        file: None,
        config: Some(config.clone()),
        name_id: 0,
        footprint: [1, 1, 1],
        height: 0,
    };
    let meta = |ty, mode| Meta {
        ty,
        colors: &[],
        life: None,
        off: false,
        clock: None,
        mode,
        portal: false,
        connector: false,
        food: 0,
        tint: None,
        wall: 0,
        shown: None,
        idle: None,
        look: None,
    };
    let (animal, guest) = (ty("animals"), ty("guests"));
    assert!(tank::casts_shadow(&meta(&animal, 3)));
    assert!(!tank::casts_shadow(&meta(&animal, 2)));
    assert!(tank::casts_shadow(&meta(&guest, 2)));
    let plain = EntityType {
        config: None,
        ..ty("animals")
    };
    assert!(!tank::casts_shadow(&meta(&plain, 3)));
}

#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn on_real_maps_any_window_of_one_staging_is_a_window_of_the_whole_map() {
    let dir = std::env::var_os("ZT_DATA_DIR").expect("ZT_DATA_DIR is not set");
    let vfs = Vfs::open(std::path::Path::new(&dir)).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    // The base game has no `med_kids`.
    let members = ["maps/default.zoo", "maps/med_kids.zoo"];
    for member in members
        .into_iter()
        .filter(|m| !crate::fixtures::base_lacks(&vfs, m))
    {
        let zoo = Zoo::parse(&vfs.read(member).unwrap()).unwrap();
        for rotation in [0, 1] {
            let (whole, _) = renderer.render(&zoo, rotation).unwrap();
            let staged = renderer.stage(&zoo, rotation, false).unwrap();
            let origin = staged.origin();
            let (w, h) = (whole.width as i32, whole.height as i32);
            let windows = [
                (origin.0, origin.1, whole.width, whole.height),
                (origin.0 + w / 2 - 512, origin.1 + h / 2 - 384, 1024, 768),
                (origin.0 - 100, origin.1 - 100, 1024, 768),
                (origin.0 + w - 900, origin.1 + h - 700, 1024, 768),
                (origin.0 + 1000, origin.1 + 300, 1, 1),
                (origin.0 + 777, origin.1 + 555, 640, 480),
                (i32::MIN, i32::MIN, 1024, 768),
                (i32::MAX, i32::MAX, 1024, 768),
                (i32::MAX - 500, origin.1, 1024, 768),
            ];
            check_windows(&staged, &whole, origin, &windows);
            let mut canvas = Framebuffer::new(1024, 768);
            let start = std::time::Instant::now();
            for _ in 0..20 {
                staged.draw(
                    &mut canvas,
                    origin.0 + w / 2 - 512,
                    origin.1 + h / 2 - 384,
                    0,
                    false,
                );
            }
            eprintln!(
                "{member} rotation {rotation}: {:?} per 1024x768 draw",
                start.elapsed() / 20
            );
        }
    }
}

/// Draws the one-tile map `zoo` whole at a zoom value; the picture and the view-space point of
/// its top left pixel.
fn at_zoom(vfs: &Vfs, zoo: &Zoo, zoom: i32) -> (Framebuffer, (i64, i64)) {
    let catalogue = Catalogue::load(vfs).unwrap();
    let options = Options {
        zoom,
        ..Options::default()
    };
    let mut renderer = MapRenderer::new(vfs, &catalogue);
    let (image, _) = renderer.render_with(zoo, 0, &options).unwrap();
    let b = renderer.stage(zoo, 0, false).unwrap().bounds_at(zoom);
    (image, (b[0], b[1]))
}

/// The view-space points of the pixels of `image` that are not black.
fn lit(image: &Framebuffer, (left, top): (i64, i64)) -> Vec<(i64, i64)> {
    let w = image.width as usize;
    let mut points = Vec::new();
    for (i, pixel) in image.pixels.as_chunks::<4>().0.iter().enumerate() {
        if pixel[..3] != [0, 0, 0] {
            points.push((left + (i % w) as i64, top + (i / w) as i64));
        }
    }
    points
}

#[test]
fn a_cached_ground_picture_is_doubled_in_place_zoomed_in_and_thinned_zoomed_out() {
    // The two pixels of the picture are at the view-space points (32, 0) and (33, 0) at normal
    // zoom, the anchor being (32, 0) and the offsets 0.
    let install = cache_install("render-zoom-cached", frame_file());
    let vfs = Vfs::open(&install.0).unwrap();
    let zoo = tile_with(&[]);
    let (image, at) = at_zoom(&vfs, &zoo, 0);
    assert_eq!(lit(&image, at), [(32, 0), (33, 0)]);
    // In: each pixel is a block of 2 by 2 from (2 * 32, 0).
    let (image, at) = at_zoom(&vfs, &zoo, 2);
    let want: Vec<(i64, i64)> = (0..2).flat_map(|y| (64..68).map(move |x| (x, y))).collect();
    let mut got = lit(&image, at);
    got.sort_by_key(|&(x, y)| (y, x));
    assert_eq!(got, want);
    // Out: the column of an even distance to the anchor is kept, but a picture one row high
    // keeps no row.
    let (image, at) = at_zoom(&vfs, &zoo, -2);
    assert!(lit(&image, at).is_empty());
}

#[test]
fn a_ground_picture_rendered_at_run_time_follows_the_same_rules_at_every_zoom() {
    // A 6 by 6 red texture, 24 bits, rows bottom up.
    let mut texture = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 0, 6, 0, 24, 0];
    texture.extend([0, 0, 255].repeat(36));
    let install = Install::new(
        "render-zoom-rendered",
        &[
            (
                "terrain/tiletex.cfg",
                b"[ttGrass]\ntype=0\ntexture=terrain/g.tga\n".to_vec(),
            ),
            ("terrain/g.tga", texture),
        ],
    );
    let vfs = Vfs::open(&install.0).unwrap();
    let zoo = tile_with(&[]);
    let (image, at) = at_zoom(&vfs, &zoo, 0);
    let normal = lit(&image, at);
    assert!(normal.len() > 1000);
    // The anchor of the ground is (32, 0) at normal zoom; its offsets are 32 and 16, as the
    // diamond's. In: every pixel becomes a block of 2 by 2 about twice as far from the anchor.
    let (image, at) = at_zoom(&vfs, &zoo, 2);
    let mut got = lit(&image, at);
    got.sort();
    let mut want: Vec<(i64, i64)> = normal
        .iter()
        .flat_map(|&(x, y)| {
            let (x, y) = (2 * (x - 32) + 64, 2 * y);
            [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)]
        })
        .collect();
    want.sort();
    assert_eq!(got, want);
    // Out: the pixels at an even distance from the anchor in both directions go to half of it; the
    // 33 rows of the picture keep 16, those from the row of the offset 16 (even) up by pairs.
    let (image, at) = at_zoom(&vfs, &zoo, -2);
    let mut got = lit(&image, at);
    got.sort();
    let mut want: Vec<(i64, i64)> = normal
        .iter()
        .filter(|&&(x, y)| (x - 32) % 2 == 0 && y % 2 == 0 && y < 16)
        .map(|&(x, y)| (16 + (x - 32) / 2, y / 2))
        .collect();
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn a_huge_zoom_factor_puts_no_tile_where_a_clamp_would() {
    // Every tile but the first is at least 32 view-space pixels from the origin, so 2^36 and
    // more at this factor: far from the window at 2^30, where a clamp of the corner would put
    // them.
    let install = cache_install("render-zoom-huge", frame_file());
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = Zoo {
        width: 40,
        height: 40,
        tiles: flat_map(40, 40),
        ..tile_with(&[])
    };
    let options = Options {
        zoom: i32::MAX,
        window: Some(((1 << 30) - 200, (1 << 30) - 200, 400, 400)),
        ..Options::default()
    };
    let (image, _) = MapRenderer::new(&vfs, &catalogue)
        .render_with(&zoo, 0, &options)
        .unwrap();
    assert!(lit(&image, (0, 0)).is_empty());
}

#[test]
fn a_path_picture_follows_the_slope_or_the_neighbours_that_hold_a_path() {
    // A flat tile: 100 plus a bit for each side with a path, the first side highest.
    assert_eq!(path_key(0, 0, [false; 4]), 100);
    assert_eq!(path_key(0, 0, [true, false, true, false]), 110);
    assert_eq!(path_key(0, 0, [false, false, false, true]), 101);
    assert_eq!(path_key(0, 3, [true; 4]), 115);
    // A tile with one side raised keys its shape byte turned to the view, whatever the neighbours.
    assert_eq!(path_key(0x05, 0, [true; 4]), 5);
    assert_eq!(path_key(0x05, 1, [false; 4]), 0x41);
    assert_eq!(path_key(0x14, 2, [false; 4]), 0x41);
    assert_eq!(path_key(0x50, 4, [false; 4]), 0x50);
    // The pictures are found by key, the isolated piece stands in for a missing one.
    let codes = [Some(5), Some(100), None, Some(110)];
    assert_eq!(shape_index(&codes, 110), 3);
    assert_eq!(shape_index(&codes, 5), 0);
    assert_eq!(shape_index(&codes, 107), 1);
    assert_eq!(shape_index(&[Some(5)], 107), 0);
    assert_eq!(shape_index(&[], 100), 0);
}

#[test]
fn a_piece_on_a_sloping_edge_takes_the_30p_or_30n_name_of_its_row() {
    let tile = Tile {
        shape: 0b11_00_00_00,
        ..flat()
    };
    // Corner 1 stands 3 steps above the others: edge 0 (corners 7, 1) rises, edge 1 (1, 3) falls.
    assert_eq!(slope_name("idle", &tile, 0), "idle30p");
    assert_eq!(slope_name("det", &tile, 3), "det30n");
    assert_eq!(slope_name("idle", &tile, 4), "idle");
    assert_eq!(slope_name("broke", &flat(), 0), "broke");
}

#[test]
fn a_tank_filter_shows_off_broken_decayed_or_idle_by_its_water_and_its_health() {
    use crate::sprite::tests::{sized, sprite_file};
    let mut frame = Vec::new();
    for field in [1u16, 1, 0, 0, 0] {
        frame.extend(field.to_le_bytes());
    }
    frame.extend([1, 0, 1, 1]);
    let ani =
        |dir: &str| format!("[animation]\ndir0 = a\ndir1 = {dir}\nanimation = N\n").into_bytes();
    let picture = || sprite_file(None, 1, &[sized(&frame)]);
    let mut members = vec![
        (
            "filter.cfg",
            b"[filter]\nfilter1\n[filter1]\nf = f.ai\n".to_vec(),
        ),
        (
            "f.ai",
            b"[Characteristics/Integers]\ncDecayedHealth = 3\n[Animations]\n\
              idle = objects/filter/idle/idle.ani\ndecayed = objects/filter/used/used.ani\n\
              off = objects/filter/off/off.ani\nbroken = objects/filter/off/off.ani\n"
                .to_vec(),
        ),
    ];
    for dir in ["idle", "used", "off"] {
        members.push((
            Box::leak(format!("objects/filter/{dir}/{dir}.ani").into_boxed_str()),
            ani(dir),
        ));
        members.push((Box::leak(format!("a/{dir}/N").into_boxed_str()), picture()));
    }
    let install = Install::new("render-filter", &members);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let drawn = |health: Option<u32>, off: bool| {
        let mut zoo = tile_with(&[("filter", "filter1", "f")]);
        let c = zoo.entities[0].common.as_mut().unwrap();
        c.filter = health.map(|health| crate::zoo::Filter {
            health,
            timers: None,
            ..Default::default()
        });
        let extra = Extra {
            filters: vec![FilterLook {
                id: 1,
                off,
                bubbles: false,
            }],
            ..Extra::default()
        };
        let staged = MapRenderer::new(&vfs, &catalogue)
            .stage_with(&zoo, 0, false, &extra)
            .unwrap();
        let pics: Vec<_> = staged
            .pictures()
            .filter_map(|(p, _)| match &p.pic {
                Pic::Anim(anim, ..) => Some(anim.set.files[0].clone()),
                _ => None,
            })
            .collect();
        assert_eq!(pics.len(), 1);
        pics[0].clone()
    };
    // Above the type's threshold of 3 it is idle, at or below it decayed, below 1 broken, which
    // shares the picture of the off one in the shipped type; off wins over any health.
    for (health, off, member) in [
        (Some(10), false, "a/idle/N"),
        (Some(4), false, "a/idle/N"),
        (Some(3), false, "a/used/N"),
        (Some(1), false, "a/used/N"),
        (Some(0), false, "a/off/N"),
        (Some(10), true, "a/off/N"),
        (Some(3), true, "a/off/N"),
        (Some(u32::MAX), false, "a/idle/N"),
        (None, false, "a/idle/N"),
        (None, true, "a/off/N"),
    ] {
        assert_eq!(drawn(health, off), member, "{health:?} off {off}");
    }
}

/// A catalogue with the type of the bubbles.
fn bubble_catalogue() -> Catalogue {
    let mut cat = Catalogue::default();
    cat.push(EntityType {
        class: "objects",
        type_name: b"other".to_vec(),
        subtype: b"tankbub1".to_vec(),
        file: None,
        config: None,
        name_id: 0,
        footprint: [1, 1, 1],
        height: 0,
    });
    cat
}

#[test]
fn the_bubbles_of_a_filter_face_away_from_it_and_stand_at_the_wall_edge_facing_it() {
    // A filter on tile (0, 1) of the 4 by 4 map of `tank_scene`, centred at (32, 96).
    let mut zoo = tile_with(&[("filter", "filter1", "f")]);
    let place = |zoo: &mut Zoo, x: i32, y: i32, rotation: u32| {
        let c = zoo.entities[0].common.as_mut().unwrap();
        (c.x, c.y, c.rotation) = (x, y, rotation);
    };
    place(&mut zoo, 32, 96, 2);
    let cat = bubble_catalogue();
    let scene = tank_scene(0, 5, 3, Vec::new());
    let extra = |id, off, bubbles| Extra {
        filters: vec![FilterLook { id, off, bubbles }],
        ..Extra::default()
    };
    let found = |zoo: &Zoo, cat: &Catalogue, extra: &Extra| {
        (bubbles(&scene, zoo, cat, extra).into_iter())
            .map(|(_, tile, id, o)| (tile, id, o.x, o.y, o.z, o.facing))
            .collect::<Vec<_>>()
    };
    // On tank tile (1, 1), at the middle of its west edge, which faces the filter: its wall is
    // there. They face away from the filter (2 + 4).
    assert_eq!(
        found(&zoo, &cat, &extra(1, false, true)),
        [(5, 1, 64, 96, 0, 6)]
    );
    // None when off, when the filter shows none, or for another id.
    assert!(found(&zoo, &cat, &extra(1, true, true)).is_empty());
    assert!(found(&zoo, &cat, &extra(1, false, false)).is_empty());
    assert!(found(&zoo, &cat, &extra(2, false, true)).is_empty());
    // None when it faces a tile that is no tank, is off the map, or the catalogue has no `tankbub1`.
    let some = extra(1, false, true);
    place(&mut zoo, 32, 96, 0);
    assert!(found(&zoo, &cat, &some).is_empty());
    place(&mut zoo, 32, 96, 6);
    assert!(found(&zoo, &cat, &some).is_empty());
    place(&mut zoo, -500, i32::MAX, 2);
    assert!(found(&zoo, &cat, &some).is_empty());
    place(&mut zoo, 32, 96, 2);
    assert!(found(&zoo, &Catalogue::default(), &some).is_empty());
    assert_eq!(found(&zoo, &cat, &some).len(), 1);
    // The other sides: the middle of the north edge, of the south edge and of the east edge.
    place(&mut zoo, 96, 32, 4);
    assert_eq!(found(&zoo, &cat, &some), [(5, 1, 96, 64, 0, 0)]);
    place(&mut zoo, 224, 160, 6);
    assert_eq!(found(&zoo, &cat, &some), [(10, 1, 191, 160, 0, 2)]);
    place(&mut zoo, 96, 224, 0);
    assert_eq!(found(&zoo, &cat, &some), [(9, 1, 96, 191, 0, 4)]);
    // From inside the tank no piece stands on the edge: the centre of the tank tile.
    place(&mut zoo, 160, 160, 6);
    assert_eq!(found(&zoo, &cat, &some), [(9, 1, 96, 160, 0, 2)]);
}

#[test]
fn the_bubbles_stand_three_steps_under_the_water_and_never_over_the_filter() {
    let mut zoo = tile_with(&[("filter", "filter1", "f")]);
    let cat = bubble_catalogue();
    let extra = Extra {
        filters: vec![FilterLook {
            id: 1,
            off: false,
            bubbles: true,
        }],
        ..Extra::default()
    };
    let height = |zoo: &mut Zoo, level: i32, filter_z: i32| {
        let c = zoo.entities[0].common.as_mut().unwrap();
        (c.x, c.y, c.rotation, c.z) = (32, 96, 2, filter_z);
        let scene = tank_scene(0, 5, level, Vec::new());
        bubbles(&scene, zoo, &cat, &extra)[0].3.z
    };
    // The floor is at 0 and the surface at 16 times the level. At the height of the filter the
    // bubbles are not adjusted; otherwise the lower of the filter and 48 under the surface.
    for (level, filter_z, z) in [
        (5, 200, 32),
        (5, 20, 20),
        (5, 32, 32),
        (4, 200, 16),
        (3, 200, 0),
        (1, 20, -32),
        (1, 0, 0),
        (0, 20, -48),
        (5, i32::MIN, i32::MIN),
    ] {
        assert_eq!(height(&mut zoo, level, filter_z), z, "{level} {filter_z}");
    }
}

#[test]
#[ignore = "needs the game or the expansion trial: set ZT_DATA_DIR to the install folder"]
fn a_portal_wall_draws_the_frame_its_player_shows() {
    // Shows 32.6 point 5: frame 0 closed, the last frame open; a wall with no player shows frame 0.
    let dir = std::env::var_os("ZT_DATA_DIR").expect("ZT_DATA_DIR is not set");
    let vfs = Vfs::open(std::path::Path::new(&dir)).unwrap();
    if !crate::fixtures::has_member("a_portal_wall", &vfs, "maps/scn28.zoo") {
        return;
    }
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = Zoo::parse_in(&vfs.read("maps/scn28.zoo").unwrap(), &catalogue).unwrap();
    let portals: Vec<u32> = (zoo.entities.iter())
        .filter_map(|e| e.common.as_ref())
        .filter(|c| c.fence.is_some_and(|f| f.portal))
        .map(|c| c.id)
        .collect();
    assert_eq!(portals.len(), 2, "one pair");
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    let mut stage = |frame: Option<u32>| {
        let shown = (portals.iter())
            .filter_map(|&id| {
                frame.map(|frame| Shown {
                    id,
                    animation: "portal".into(),
                    frame,
                })
            })
            .collect();
        let extra = Extra {
            shown,
            ..Extra::default()
        };
        renderer.stage_with(&zoo, 0, false, &extra).unwrap()
    };
    let (rest, first, last) = (stage(None), stage(Some(0)), stage(Some(u32::MAX)));
    let b = rest.bounds_at(0);
    let (size, at) = (
        ((b[2] - b[0]) as u32, (b[3] - b[1]) as u32),
        (b[0] as i32, b[1] as i32),
    );
    let changed = |new: &Staged, old: &Staged| new.changes(old, size, at, 0, false).unwrap();
    assert!(changed(&first, &rest).is_empty(), "no player is frame 0");
    assert!(
        !changed(&last, &first).is_empty(),
        "the last frame is another picture"
    );
}

/// An install with one scenery type whose idle animation has 3 frames of 125 ms, and a map with
/// one such object (id 1).
fn idle_install() -> (Install, Zoo) {
    use crate::sprite::tests::{sized, sprite_file};
    let mut frame = Vec::new();
    for field in [1u16, 1, 0, 0, 0] {
        frame.extend(field.to_le_bytes());
    }
    frame.extend([1, 0, 1, 1]);
    let ani = b"[animation]\ndir0 = a\ndir1 = idle\nanimation = N\n".to_vec();
    let install = Install::new(
        "render-idle",
        &[
            (
                "scenery.cfg",
                b"[objects]\nother\n[other]\nwaterwv1 = wave.ai\n".to_vec(),
            ),
            ("wave.ai", b"[Animations]\nidle = idle\n".to_vec()),
            ("objects/waterwv1/idle/idle.ani", ani),
            (
                "a/idle/N",
                sprite_file(None, 3, &[sized(&frame), sized(&frame), sized(&frame)]),
            ),
        ],
    );
    (install, tile_with(&[("objects", "other", "waterwv1")]))
}

/// The frames of the animated pictures of a staging.
fn shown_frames_of(staged: &Staged) -> Vec<usize> {
    (staged.pictures())
        .filter_map(|(p, _)| match &p.pic {
            Pic::Anim(_, _, _, frame) => Some(*frame),
            _ => None,
        })
        .collect()
}

#[test]
fn an_object_shows_the_frame_its_clock_gives() {
    let (install, zoo) = idle_install();
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let drawn = |frames: &[(u32, u32)]| {
        let extra = Extra {
            idle: Frames(frames.iter().copied().collect()),
            ..Extra::default()
        };
        let staged = MapRenderer::new(&vfs, &catalogue)
            .stage_with(&zoo, 0, false, &extra)
            .unwrap();
        shown_frames_of(&staged)
    };
    // Another entity's clock, and none, leave frame 0; a frame past the end shows the last.
    assert_eq!(drawn(&[]), [0]);
    assert_eq!(drawn(&[(2, 1)]), [0]);
    assert_eq!(drawn(&[(1, 1)]), [1]);
    assert_eq!(drawn(&[(1, 2)]), [2]);
    assert_eq!(drawn(&[(1, u32::MAX)]), [2]);
}

/// A decayed filter animates, and a food object too: the picture takes the frame of the clock
/// whichever animation the state chose, not only `idle`.
#[test]
fn the_animation_a_state_chooses_shows_the_frame_its_clock_gives() {
    use crate::sprite::tests::{sized, sprite_file};
    let mut frame = Vec::new();
    for field in [1u16, 1, 0, 0, 0] {
        frame.extend(field.to_le_bytes());
    }
    frame.extend([1, 0, 1, 1]);
    let ani = |dir: &str| format!("[animation]\ndir0 = a\ndir1 = {dir}\nanimation = N\n");
    let three = || sprite_file(None, 3, &[sized(&frame), sized(&frame), sized(&frame)]);
    let install = Install::new(
        "render-state-frames",
        &[
            (
                "filter.cfg",
                b"[filter]\nfilter1\n[filter1]\nf = f.ai\n".to_vec(),
            ),
            (
                "f.ai",
                b"[Characteristics/Integers]\ncDecayedHealth = 3\n[Animations]\n\
                  idle = objects/filter/idle/idle.ani\ndecayed = objects/filter/used/used.ani\n\
                  broken = objects/filter/off/off.ani\noff = objects/filter/off/off.ani\n"
                    .to_vec(),
            ),
            ("objects/filter/idle/idle.ani", ani("idle").into_bytes()),
            ("objects/filter/used/used.ani", ani("used").into_bytes()),
            ("objects/filter/off/off.ani", ani("off").into_bytes()),
            ("a/idle/N", three()),
            ("a/used/N", three()),
            ("a/off/N", sprite_file(None, 1, &[sized(&frame)])),
        ],
    );
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let drawn = |health: u32, off: bool| {
        let mut zoo = tile_with(&[("filter", "filter1", "f")]);
        let c = zoo.entities[0].common.as_mut().unwrap();
        c.filter = Some(crate::zoo::Filter {
            health,
            timers: None,
            ..Default::default()
        });
        let extra = Extra {
            filters: vec![FilterLook {
                id: 1,
                off,
                bubbles: false,
            }],
            idle: Frames(HashMap::from([(1, 2)])),
            ..Extra::default()
        };
        let staged = MapRenderer::new(&vfs, &catalogue)
            .stage_with(&zoo, 0, false, &extra)
            .unwrap();
        shown_frames_of(&staged)
    };
    assert_eq!(drawn(10, false), [2], "idle");
    assert_eq!(drawn(3, false), [2], "decayed");
    // A one-frame picture shows its frame, whatever the clock says.
    assert_eq!(drawn(10, true), [0], "off");
    assert_eq!(drawn(0, false), [0], "broken");
}

#[test]
fn a_new_frame_is_applied_without_staging_again() {
    let (install, zoo) = idle_install();
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    let at = |frame: u32| Extra {
        idle: Frames(HashMap::from([(1, frame)])),
        ..Extra::default()
    };
    let mut staged = renderer.stage_with(&zoo, 0, false, &at(0)).unwrap();
    let (x, y) = staged.origin();
    let size = (64, 64);
    let view = (x, y);
    // The object is one picture: a new frame changes only its own rectangle.
    let rects = staged.reframe(&at(1).idle, size, view, 0).unwrap();
    assert!(!rects.is_empty(), "{rects:?}");
    assert_eq!(shown_frames_of(&staged), [1]);
    // The same frame again changes nothing; a frame past the end clamps; an unknown id is ignored.
    assert_eq!(staged.reframe(&at(1).idle, size, view, 0), Some(vec![]));
    staged.reframe(&at(9).idle, size, view, 0);
    assert_eq!(shown_frames_of(&staged), [2]);
    let other = Frames(HashMap::from([(7, 0)]));
    assert_eq!(staged.reframe(&other, size, view, 0), Some(vec![]));
    assert_eq!(shown_frames_of(&staged), [2]);
    // What a new staging at that frame draws is what the reframed one draws.
    let fresh = renderer.stage_with(&zoo, 0, false, &at(2)).unwrap();
    let (a, b) = (staged.others(true), fresh.others(true));
    assert_eq!(a.len(), b.len());
    assert!(
        a.iter()
            .zip(&b)
            .all(|(p, q)| staged.own[p.2].0.same(&fresh.own[q.2].0))
    );
}

/// A fence and a building whose `idle` has 3 frames and `used` 2, in files of their own.
fn variant_install() -> Install {
    use crate::sprite::tests::{sized, sprite_file};
    let mut frame = Vec::new();
    for field in [1u16, 1, 0, 0, 0] {
        frame.extend(field.to_le_bytes());
    }
    frame.extend([1, 0, 1, 1]);
    let ani = |dir: &str, set: &str| {
        format!("[animation]\ndir0 = {set}\ndir1 = {dir}\nanimation = N\n").into_bytes()
    };
    let frames = |n: usize| sprite_file(None, n as u32, &vec![sized(&frame); n]);
    Install::new(
        "render-variants",
        &[
            ("bldg.cfg", b"[building]\nhut = hut.ai\n".to_vec()),
            (
                "hut.ai",
                b"[Animations]\nidle = idle\nused = used\n".to_vec(),
            ),
            ("objects/hut/idle/idle.ani", ani("idle", "i")),
            ("objects/hut/used/used.ani", ani("used", "u")),
            ("i/idle/N", frames(3)),
            ("u/used/N", frames(2)),
            (
                "fences.cfg",
                b"[fences]\nrail = rail.ai\n[rail/subtypes]\nf\n".to_vec(),
            ),
            ("rail.ai", b"[Animations]\nidle = idle\n".to_vec()),
            ("fences/rail/f/idle/idle.ani", ani("idle", "r")),
            ("r/idle/N", frames(3)),
        ],
    )
}

/// The file and frame of the one animated picture of a staging.
fn shown_of(staged: &Staged) -> Vec<(String, usize)> {
    (staged.pictures())
        .filter_map(|(p, _)| match &p.pic {
            Pic::Anim(anim, _, _, frame) => Some((anim.set.files[0].clone(), *frame)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_building_in_use_shows_used_and_a_fence_plays_its_idle_frames() {
    let install = variant_install();
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let drawn = |zoo: &Zoo, look: Option<&'static str>, frame: u32| {
        let extra = Extra {
            idle: Frames(HashMap::from([(1, frame)])),
            looks: look.map(|l| (1, l)).into_iter().collect(),
            ..Extra::default()
        };
        let staged = MapRenderer::new(&vfs, &catalogue)
            .stage_with(zoo, 0, false, &extra)
            .unwrap();
        shown_of(&staged)
    };
    let hut = tile_with(&[("building", "building", "hut")]);
    assert_eq!(drawn(&hut, None, 2), [("i/idle/N".to_string(), 2)]);
    // `used` has 2 frames: a frame past its end shows its last.
    assert_eq!(drawn(&hut, Some("used"), 1), [("u/used/N".to_string(), 1)]);
    assert_eq!(drawn(&hut, Some("used"), 2), [("u/used/N".to_string(), 1)]);
    // A name the type does not have shows the base animation.
    assert_eq!(
        drawn(&hut, Some("idledead"), 0),
        [("i/idle/N".to_string(), 0)]
    );
    let mut fence = tile_with(&[("fences", "rail", "f")]);
    fence.entities[0].common.as_mut().unwrap().rotation = 2;
    assert_eq!(drawn(&fence, None, 0), [("r/idle/N".to_string(), 0)]);
    assert_eq!(drawn(&fence, None, 2), [("r/idle/N".to_string(), 2)]);
    // The picture of a fence is one the clock moves, without staging again.
    let extra = |frame| Extra {
        idle: Frames(HashMap::from([(1, frame)])),
        ..Extra::default()
    };
    let mut staged = MapRenderer::new(&vfs, &catalogue)
        .stage_with(&fence, 0, false, &extra(0))
        .unwrap();
    let (x, y) = staged.origin();
    let rects = staged.reframe(&extra(1).idle, (64, 64), (x, y), 0).unwrap();
    assert!(!rects.is_empty());
    assert_eq!(shown_of(&staged), [("r/idle/N".to_string(), 1)]);
}

/// A dung pile shows `small` for size 1, `giant` for 2 and `idle` for any other size, negative and
/// huge included (sprite drawing 3.6).
#[test]
fn a_dung_pile_shows_small_giant_or_idle_by_its_size() {
    let poo = crate::fixtures::ty("objects", "other", "poo", "");
    let name = |size| rest_name(&poo, None, false, size, false).unwrap();
    for (size, want) in [
        (0, "idle"),
        (1, "small"),
        (2, "giant"),
        (3, "idle"),
        (i32::MAX, "idle"),
        (-1, "idle"),
        (i32::MIN, "idle"),
    ] {
        assert_eq!(name(size), want, "size {size}");
    }
}

/// A rubble piece shows `idle`, and `explode` while its look says it plays (sprite drawing 3.6).
#[test]
fn a_rubble_piece_draws_explode_only_while_its_look_says_so() {
    use crate::sprite::tests::{sized, sprite_file};
    let mut frame = Vec::new();
    for field in [1u16, 1, 0, 0, 0] {
        frame.extend(field.to_le_bytes());
    }
    frame.extend([1, 0, 1, 1]);
    let ani = |dir: &str| format!("[animation]\ndir0 = a\ndir1 = {dir}\nanimation = N\n");
    let install = Install::new(
        "render-rubble",
        &[
            (
                "rubble.cfg",
                b"[rubble]\nrubl\n[rubl]\nr = r.ai\n".to_vec(),
            ),
            (
                "r.ai",
                b"[Animations]\nidle = objects/r/idle/idle.ani\nexplode = objects/r/boom/boom.ani\n"
                    .to_vec(),
            ),
            ("objects/r/idle/idle.ani", ani("idle").into_bytes()),
            ("objects/r/boom/boom.ani", ani("boom").into_bytes()),
            ("a/idle/N", sprite_file(None, 1, &[sized(&frame)])),
            (
                "a/boom/N",
                sprite_file(None, 3, &[sized(&frame), sized(&frame), sized(&frame)]),
            ),
        ],
    );
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = tile_with(&[("rubble", "rubl", "r")]);
    let drawn = |playing: bool| {
        let extra = Extra {
            looks: playing.then_some((1, "explode")).into_iter().collect(),
            idle: Frames(HashMap::from([(1, 2)])),
            ..Extra::default()
        };
        let staged = MapRenderer::new(&vfs, &catalogue)
            .stage_with(&zoo, 0, false, &extra)
            .unwrap();
        shown_of(&staged).iter().map(|s| s.1).collect::<Vec<_>>()
    };
    // `idle` has one frame, whatever the clock says; `explode` takes the clock's frame.
    assert_eq!(drawn(false), [0]);
    assert_eq!(drawn(true), [2]);
}

#[test]
fn a_connector_wall_takes_the_connector_keys_for_its_top_and_single_pieces() {
    use super::tank::wall_pieces;
    let names = |e, h, has: &dyn Fn(&str) -> bool| {
        wall_pieces(e, h, false, has)
            .into_iter()
            .map(|(n, _)| n)
            .collect::<Vec<_>>()
    };
    let all = |_: &str| true;
    let none = |_: &str| false;
    for (e, top, single) in [
        ("l", "lcrtopsl", "lcrlowsl"),
        ("r", "rcrtopsl", "rcrlowsl"),
        ("m", "midtopsl", "midlowsl"),
        ("lr", "coltopsl", "idlesl"),
    ] {
        let tall = names(e, 3, &all);
        assert_eq!(tall, [format!("b{e}idle"), format!("m{e}idle"), top.into()]);
        assert_eq!(names(e, 1, &all), [single]);
        // Not a connector, or a missing key: the plain keys.
        let plain = [
            format!("b{e}idle"),
            format!("m{e}idle"),
            format!("t{e}idle"),
        ];
        assert_eq!(names(e, 3, &none), plain);
    }
    assert_eq!(names("l", 1, &none), ["tblidle"]);
    assert_eq!(names("lr", 1, &none), ["idle"]);
}

fn ripple_install() -> (Install, Zoo) {
    use crate::sprite::tests::{sized, sprite_file};
    let mut frame = Vec::new();
    for field in [1u16, 1, 0, 0, 0] {
        frame.extend(field.to_le_bytes());
    }
    frame.extend([1, 0, 1, 1]);
    let ani = b"[animation]\ndir0 = a\ndir1 = idle\nanimation = N\n".to_vec();
    let install = Install::new(
        "ripple",
        &[
            (
                "scenery.cfg",
                b"[objects]\nother\n[other]\nwaterwv1 = wave.ai\n".to_vec(),
            ),
            (
                "wave.ai",
                b"[Characteristics/Integers]\ncIsTransient = 1\n[Animations]\nidle = idle\n"
                    .to_vec(),
            ),
            ("objects/waterwv1/idle/idle.ani", ani),
            (
                "a/idle/N",
                sprite_file(None, 3, &[sized(&frame), sized(&frame), sized(&frame)]),
            ),
        ],
    );
    (install, tile_with(&[("objects", "other", "waterwv1")]))
}

#[test]
fn a_ripple_of_the_flat_water_outside_a_tank_is_painted_once() {
    let (install, zoo) = ripple_install();
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let staged = MapRenderer::new(&vfs, &catalogue)
        .stage_with(&zoo, 0, false, &Extra::default())
        .unwrap();
    assert_eq!(shown_frames_of(&staged), [0]);
}

#[test]
fn a_ripple_of_the_flat_water_holds_no_quadrant() {
    let (install, zoo) = ripple_install();
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let world = crate::world::World::new(zoo, |e| shape_of(&catalogue, e));
    let t = world.tile_index(0, 0).unwrap();
    assert!(world.is_empty(t) && (0..4).all(|q| world.quadrant(t, q).is_none()));
}

/// Windows of `size` at `zoom` whose top left or bottom right corner is the centre of the box of
/// an idle picture of `staged`, so that the edge cuts it; the pictures that overlap another idle
/// one first, `count` of them spread over the list.
fn edge_windows(staged: &Staged, size: (u32, u32), zoom: i32, count: usize) -> Vec<(i32, i32)> {
    let level = Zoom::from_value(zoom);
    let boxes: Vec<[i64; 4]> = (staged.idle.iter())
        .map(|&(i, _)| {
            let (placed, b) = &staged.own[i];
            placed.zoomed_box(b, placed.anchor(staged.rotation, zoom, level), level)
        })
        .collect();
    let overlaps = |k: usize| {
        (0..boxes.len()).any(|j| {
            let (a, b) = (boxes[k], boxes[j]);
            j != k && a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
        })
    };
    let mut order: Vec<usize> = (0..boxes.len()).filter(|&k| overlaps(k)).collect();
    order.extend((0..boxes.len()).filter(|&k| !overlaps(k)));
    let step = order.len().div_ceil(count).max(1);
    (order.iter().step_by(step).enumerate())
        .map(|(n, &k)| {
            let (cx, cy) = (
                (boxes[k][0] + boxes[k][2]) / 2,
                (boxes[k][1] + boxes[k][3]) / 2,
            );
            let (dx, dy) = match n % 2 {
                0 => (0, 0),
                _ => (i64::from(size.0), i64::from(size.1)),
            };
            ((cx - dx) as i32, (cy - dy) as i32)
        })
        .collect()
}

/// Moves the idle frames of the map back and forth between two sets, window after window, and
/// checks that reframing the staging and drawing again only what changed gives the window a fresh
/// staging at those frames draws whole, at the four rotations, three zooms, grid on and off, for
/// each of `sizes` and `count` windows cut by their edge. Returns how many windows were mended in
/// parts and how many rectangles that took.
fn reframe_equals_fresh(
    renderer: &mut MapRenderer,
    zoo: &Zoo,
    sizes: &[(u32, u32)],
    count: usize,
) -> (usize, usize) {
    let (mut mended, mut rectangles) = (0, 0);
    for rotation in 0..4 {
        // An object plays an idle animation once the clocks hold its id.
        let all = Extra {
            idle: Frames(
                (zoo.entities.iter().filter_map(|e| e.common.as_ref()))
                    .map(|c| (c.id, 0))
                    .collect(),
            ),
            ..Extra::default()
        };
        let staged = renderer.stage_with(zoo, rotation, false, &all).unwrap();
        let ids: Vec<u32> = staged.idle.iter().map(|&(_, id)| id).collect();
        let extra = |set: u32| Extra {
            idle: Frames(ids.iter().map(|&id| (id, set * (1 + id % 3))).collect()),
            ..Extra::default()
        };
        let mut stage = |set| {
            renderer
                .stage_with(zoo, rotation, false, &extra(set))
                .unwrap()
        };
        let fresh = [stage(0), stage(1)];
        let mut staged = stage(0);
        let mut at = 0;
        for zoom in [-2, 0, 2] {
            for grid in [false, true] {
                for &size in sizes {
                    for view in edge_windows(&fresh[1], size, zoom, count) {
                        let to = 1 - at;
                        let mut canvas = Framebuffer::new(size.0, size.1);
                        fresh[at].draw(&mut canvas, view.0, view.1, zoom, grid);
                        let rects = staged.reframe(&extra(to as u32).idle, size, view, zoom);
                        match rects {
                            Some(rects) => {
                                staged.redraw(&mut canvas, view.0, view.1, zoom, grid, &rects);
                                mended += 1;
                                rectangles += rects.len();
                            }
                            None => staged.draw(&mut canvas, view.0, view.1, zoom, grid),
                        }
                        let mut want = Framebuffer::new(size.0, size.1);
                        fresh[to].draw(&mut want, view.0, view.1, zoom, grid);
                        assert!(
                            canvas.pixels == want.pixels,
                            "rotation {rotation} zoom {zoom} grid {grid} {size:?} at {view:?}"
                        );
                        at = to;
                    }
                }
            }
        }
    }
    (mended, rectangles)
}

#[test]
fn a_reframed_window_equals_a_fresh_staging_drawn_whole() {
    use crate::sprite::tests::{sized, sprite_file};
    // Three overlapping objects whose 3 idle frames are of other colours and sizes.
    let frame = |n: u8| {
        let side = 8 * n;
        let mut f = Vec::new();
        for field in [u16::from(side), u16::from(side), 0, 0, 0] {
            f.extend(field.to_le_bytes());
        }
        for _ in 0..side {
            f.extend([1, 0, side]);
            f.extend(vec![n; side.into()]);
        }
        sized(&f)
    };
    let mut palette = 5u32.to_le_bytes().to_vec();
    for c in [
        [9u8, 9, 9],
        [200, 0, 0],
        [0, 200, 0],
        [0, 0, 200],
        [200, 200, 0],
    ] {
        palette.extend([c[0], c[1], c[2], 255]);
    }
    let ani = b"[animation]\ndir0 = a\ndir1 = idle\nanimation = N\n".to_vec();
    let install = Install::new(
        "render-reframe",
        &[
            (
                "scenery.cfg",
                b"[objects]\nother\n[other]\nwaterwv1 = wave.ai\n".to_vec(),
            ),
            ("wave.ai", b"[Animations]\nidle = idle\n".to_vec()),
            ("objects/waterwv1/idle/idle.ani", ani),
            ("animals/Lion/lion.pal", palette),
            (
                "a/idle/N",
                sprite_file(None, 3, &[frame(1), frame(2), frame(3)]),
            ),
        ],
    );
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let mut zoo = tile_with(&[("objects", "other", "waterwv1"); 3]);
    for (n, e) in zoo.entities.iter_mut().enumerate() {
        let c = e.common.as_mut().unwrap();
        (c.id, c.x, c.y) = (1 + n as u32, 20 + 12 * n as i32, 32 + 6 * n as i32);
    }
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    let (mended, rectangles) = reframe_equals_fresh(&mut renderer, &zoo, &[(40, 30), (13, 7)], 3);
    assert!(mended > 20 && rectangles > 20, "{mended} {rectangles}");
}

#[test]
#[ignore = "needs the game: set ZT_DATA_DIR to the install folder"]
fn on_real_maps_a_reframed_window_equals_a_fresh_staging_drawn_whole() {
    let dir = std::env::var_os("ZT_DATA_DIR").expect("ZT_DATA_DIR is not set");
    let vfs = Vfs::open(std::path::Path::new(&dir)).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    // 8 windows of each size, zoom and grid at each rotation (a sample of the 1632 that 34 would
    // give, which takes minutes in a debug build).
    for member in ["maps/lg_resrt.zoo", "maps/large.zoo", "maps/default.zoo"] {
        let zoo = Zoo::parse_in(&vfs.read(member).unwrap(), &catalogue).unwrap();
        let start = std::time::Instant::now();
        let (mended, rectangles) =
            reframe_equals_fresh(&mut renderer, &zoo, &[(512, 384), (160, 120)], 8);
        eprintln!(
            "{member}: {mended} windows mended in parts, {rectangles} rectangles, {:?}",
            start.elapsed()
        );
        assert!(mended > 0, "{member}");
        // The map `default` has nothing that plays an idle animation.
        assert!(
            rectangles > 0 || member.ends_with("default.zoo"),
            "{member}"
        );
    }
}

/// A tile with the post (id 2) and the small guest (id 3) at the same point.
fn post_and_guest() -> Zoo {
    let mut zoo = tile_with(&[("building", "building", "post"), ("guests", "small", "")]);
    for (e, id) in zoo.entities.iter_mut().zip([2, 3]) {
        e.common.as_mut().unwrap().id = id;
    }
    // Lowered by 6, the building's pixel falls on the guest's.
    zoo.entities[0].common.as_mut().unwrap().z = -6;
    zoo
}

#[test]
fn a_user_a_building_draws_is_painted_again_right_after_it_and_wins_the_pick() {
    let install = marker_install("render-pad", 1);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = post_and_guest();
    let ids = |pad: Vec<(u32, u32)>| {
        let extra = Extra {
            pad,
            ..Extra::default()
        };
        let staged = MapRenderer::new(&vfs, &catalogue)
            .stage_with(&zoo, 0, false, &extra)
            .unwrap();
        let order: Vec<u32> = staged.hits.iter().flatten().map(|h| h.id).collect();
        // A pick over the one pixel both pictures cover: the last one drawn.
        let guest = staged
            .hits
            .iter()
            .position(|h| h.is_some_and(|h| h.id == 3));
        let point = guest.map(|i| (staged.own[i].1[0], staged.own[i].1[1]));
        (order, point.and_then(|p| staged.pick(p, 1, |_| true)))
    };
    // The building stands over the guest of its tile.
    assert_eq!(ids(vec![]), (vec![3, 2], Some(2)));
    // Drawn by the building, the guest comes again right after it: it is the last, so it is
    // the one a pick finds.
    assert_eq!(ids(vec![(2, 3)]), (vec![3, 2, 3], Some(3)));
    // A pair that names an entity that is not drawn changes nothing.
    assert_eq!(ids(vec![(2, 9), (9, 3)]), (vec![3, 2], Some(2)));
}

#[test]
fn a_building_paints_its_pad_users_right_after_itself_and_nothing_else_moves() {
    // One tile: a unit higher up the screen than a building in the left quadrant, so the unit is
    // painted first; a second unit that is not a user of the building.
    let building = Object {
        kind: Kind::Fixed,
        x: 16,
        y: 16,
        footprint: (1, 1),
        ..unit(0, 0)
    };
    let pad = unit(48, 0);
    let other = unit(48, 8);
    let mut scene = Scene::new(1, 1, 0, &flat_map(1, 1), vec![building, pad, other]);
    let plain = paint_order(&scene);
    assert_eq!(
        plain,
        [
            Item::Terrain(0),
            Item::Object(1),
            Item::Object(2),
            Item::Object(0)
        ]
    );
    scene.add_pad_user(0, 1);
    assert_eq!(
        paint_order(&scene),
        [
            Item::Terrain(0),
            Item::Object(1),
            Item::Object(2),
            Item::Object(0),
            Item::Object(1)
        ]
    );
}

#[test]
fn a_building_without_its_picture_is_not_drawn_but_still_picked_through_it() {
    let install = marker_install("render-bare", 1);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let zoo = post_and_guest();
    let stage = |bare: Vec<u32>, pad: Vec<(u32, u32)>| {
        let extra = Extra {
            bare,
            pad,
            ..Extra::default()
        };
        let staged = MapRenderer::new(&vfs, &catalogue)
            .stage_with(&zoo, 0, false, &extra)
            .unwrap();
        let guest = staged
            .hits
            .iter()
            .position(|h| h.is_some_and(|h| h.id == 3));
        let point = guest.map(|i| (staged.own[i].1[0], staged.own[i].1[1]));
        let picked = point.and_then(|p| staged.pick(p, 1, |_| true));
        (staged.pictures().count(), staged.unseen.len(), picked)
    };
    let (all, ..) = stage(vec![], vec![]);
    // Not drawn: one picture less, and the pick finds the building over the guest as before.
    assert_eq!(stage(vec![2], vec![]), (all - 1, 1, Some(2)));
    // The user the building draws comes after it and wins the pick.
    assert_eq!(stage(vec![2], vec![(2, 3)]), (all, 1, Some(3)));
    // A building that is not named is drawn.
    assert_eq!(stage(vec![9], vec![]), (all, 0, Some(2)));
}

#[test]
fn a_building_is_in_view_when_a_picture_of_it_meets_the_enlarged_window() {
    let install = marker_install("render-view", 1);
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let staged = MapRenderer::new(&vfs, &catalogue)
        .stage_with(&post_and_guest(), 0, false, &Extra::default())
        .unwrap();
    let i = staged
        .hits
        .iter()
        .position(|h| h.is_some_and(|h| h.id == 2));
    let b = staged.own[i.unwrap()].1;
    let (x, y) = (b[0] as i32, b[1] as i32);
    assert!(staged.in_view(2, (4, 4), (x, y), 0));
    // The margin: 50 pixels around, 275 more above the window (a building above it is in view).
    assert!(staged.in_view(2, (4, 4), (x + 4 + 40, y), 0));
    assert!(!staged.in_view(2, (4, 4), (x + 4 + 200, y), 0));
    assert!(staged.in_view(2, (4, 4), (x, y + 300), 0));
    assert!(!staged.in_view(2, (4, 4), (x, y + 1000), 0));
    assert!(!staged.in_view(2, (4, 4), (x, y - 300), 0));
    // Another entity, or none: never.
    assert!(!staged.in_view(9, (4, 4), (x, y), 0));
}

/// The water set by purity: the original reads `extremelyMurkyWaterPurity` into the very murky
/// limit and keeps 1 as the extreme one; the enhanced build reads each key into its own limit.
#[test]
fn the_enhanced_build_reads_each_murky_limit_into_its_own_setting() {
    let cfg = |text: &str| {
        let install = cache_install_with(
            "render-murky-limits",
            frame_file(),
            &[("tanks.cfg", text.as_bytes().to_vec())],
        );
        let vfs = Vfs::open(&install.0).unwrap();
        let catalogue = Catalogue::default();
        let mut renderer = MapRenderer::new(&vfs, &catalogue);
        let mut sets = Vec::new();
        for fixes in [false, true] {
            renderer.set_fixes(fixes);
            let water = |p| renderer.look(true, p).water;
            sets.push([100, 60, 59, 20, 19, 2, 1, 0, u32::MAX].map(water));
        }
        sets
    };
    let shipped =
        "[tank]\nmurkyWaterPurity=60\nveryMurkyWaterPurity=20\nextremelyMurkyWaterPurity=1\n";
    let [old, new] = cfg(shipped).try_into().unwrap();
    assert_eq!(
        old,
        [
            "salt", "salt", "saltls", "saltls", "saltls", "saltls", "saltls", "saltes", "salt"
        ]
    );
    assert_eq!(
        new,
        [
            "salt", "salt", "saltls", "saltls", "salths", "salths", "saltes", "saltes", "salt"
        ]
    );
    // A missing file keeps 60, 30 and 1; a limit of 0, a negative and a huge one never panic.
    let [_, none] = cfg("").try_into().unwrap();
    assert_eq!(none[3], "salths");
    assert_eq!(none[2], "saltls");
    for text in [
        "[tank]\nveryMurkyWaterPurity=0\nextremelyMurkyWaterPurity=0\n",
        "[tank]\nveryMurkyWaterPurity=-5\nextremelyMurkyWaterPurity=-9\n",
        "[tank]\nveryMurkyWaterPurity=2147483647\nextremelyMurkyWaterPurity=2147483647\n",
    ] {
        let [_, new] = cfg(text).try_into().unwrap();
        assert_eq!(new.len(), 9);
    }
}

/// A ground frame of 64 by 32 pixels in an uneven pattern, so that a pixel out of place shows.
pub(crate) fn patterned_frame() -> Vec<u8> {
    let mut out = Vec::new();
    for field in [32u16, 64, 0, 0, 0] {
        out.extend(field.to_le_bytes());
    }
    for row in 0..32u32 {
        out.extend([1, 0, 64]);
        out.extend((0..64u32).map(|x| u8::from((x * x + 5 * row) % 7 < 3)));
    }
    out
}

#[test]
fn covering_a_box_after_any_others_gives_the_pixels_of_a_fresh_drawing_of_it() {
    let install = cache_install_with("render-cover", patterned_frame(), &grid_members());
    let vfs = Vfs::open(&install.0).unwrap();
    let catalogue = Catalogue::load(&vfs).unwrap();
    let mut tiles = flat_map(12, 12);
    for (n, tile) in tiles.iter_mut().enumerate() {
        tile.elevation = (n % 5) as i32;
    }
    let zoo = Zoo {
        width: 12,
        height: 12,
        tiles,
        ..tile_with(&[])
    };
    let mut renderer = MapRenderer::new(&vfs, &catalogue);
    let staged = renderer.stage(&zoo, 0, false).unwrap();
    let mut state = 3u64;
    let mut roll = move |below: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        ((state >> 33) % below) as i32
    };
    for grid in [false, true] {
        let mut held = Framebuffer::new(0, 0);
        let mut at = (0, 0);
        // Left, top, width, height.
        let mut want = [100, -100, 200, 150];
        for n in 0..600 {
            want = match roll(8) {
                // Somewhere else entirely, at any size.
                0 => [
                    roll(1000) - 200,
                    roll(700) - 400,
                    1 + roll(300),
                    1 + roll(200),
                ],
                // Twice the size or half of it, about the same point.
                1 => [
                    want[0] - want[2] / 2,
                    want[1] - want[3] / 2,
                    want[2] * 2,
                    want[3] * 2,
                ],
                2 => [
                    want[0] + want[2] / 4,
                    want[1] + want[3] / 4,
                    want[2] / 2,
                    want[3] / 2,
                ],
                // A step of a pinch or of a drag.
                _ => [
                    want[0] + roll(41) - 20,
                    want[1] + roll(31) - 15,
                    want[2] + roll(25) - 12,
                    want[3] + roll(19) - 9,
                ],
            };
            want[2] = want[2].clamp(1, 500);
            want[3] = want[3].clamp(1, 400);
            let [left, top, width, height] = want;
            at = staged.cover(&mut held, at, [left, top, left + width, top + height], grid);
            let (x, y) = (left - at.0, top - at.1);
            assert!(
                x >= 0
                    && y >= 0
                    && x + width <= held.width as i32
                    && y + height <= held.height as i32,
                "box {n} {want:?} is not held"
            );
            assert!(
                held.width as i32 <= 2 * width && held.height as i32 <= 2 * height,
                "box {n} {want:?} holds {}x{}",
                held.width,
                held.height
            );
            let mut fresh = Framebuffer::new(width as u32, height as u32);
            staged.draw(&mut fresh, left, top, 0, grid);
            let row = width as usize * 4;
            for (k, line) in fresh.pixels.chunks_exact(row).enumerate() {
                let start = ((y as usize + k) * held.width as usize + x as usize) * 4;
                assert!(
                    held.pixels[start..start + row] == *line,
                    "box {n} {want:?} grid {grid} row {k}"
                );
            }
        }
    }
}
