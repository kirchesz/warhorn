//! At what distance the original shows simpler meshes.
//!
//! Nothing in a script tells which mesh is on the screen. So every level of a
//! mesh is a box with another color and size, and soldiers who hold it stand in
//! a fan before the camera, each a bit further away than the one on his left.

use super::*;

/// The name of the resource, of its file and of the mesh.
pub const RESOURCE: &str = "warhorn_levels";
/// Red, green, blue, yellow and white, from the full mesh to the simplest.
const COLORS: [u32; 5] = [
    0xffff_0000,
    0xff00_ff00,
    0xff00_00ff,
    0xffff_ff00,
    0xffff_ffff,
];
/// Half the sides of the boxes, in meters.
const SIZES: [f32; 5] = [0.08, 0.12, 0.2, 0.35, 0.6];
/// The nearest soldier of each mission, in meters.
const NEAREST: [f64; 4] = [5.0, 11.0, 24.0, 50.0];
/// Soldiers in a mission, and how much further away each is.
const SOLDIERS: i32 = 13;
const STEP: f64 = 1.07;
/// Where the camera stands, in centimeters.
const CAMERA: [i64; 2] = [12_500, 500];
/// How high it is and how far it looks down, for those who are near and for
/// those who are far and would hide behind the hills.
const NEAR: [i64; 2] = [130, 0];
const HIGH: [i64; 2] = [1500, -15];

fn words(out: &mut Vec<u8>, words: &[u32]) {
    out.extend(words.iter().flat_map(|w| w.to_le_bytes()));
}

fn numbers(out: &mut Vec<u8>, numbers: &[f32]) {
    out.extend(numbers.iter().flat_map(|n| n.to_le_bytes()));
}

fn text(out: &mut Vec<u8>, text: &str) {
    words(out, &[text.len() as u32]);
    out.extend(text.as_bytes());
}

/// A file of meshes with a box for each level.
pub fn resource() -> Vec<u8> {
    const NO_TANGENTS: u32 = 0x2_0000;
    /// Any material of a weapon will do.
    const MATERIAL: &str = "weapons1a";
    const CORNERS: [[f32; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let out = &mut Vec::new();
    text(out, "rfver ");
    words(out, &[1]);
    text(out, "mesh");
    words(out, &[COLORS.len() as u32]);
    let sides: Vec<(usize, f32)> = (0..3).flat_map(|a| [(a, 1.0), (a, -1.0)]).collect();
    for (level, (color, size)) in COLORS.into_iter().zip(SIZES).enumerate() {
        let name = match level {
            0 => RESOURCE.to_owned(),
            n => format!("{RESOURCE}.lod{n}"),
        };
        text(out, &name);
        words(out, &[NO_TANGENTS]);
        text(out, MATERIAL);
        words(out, &[24]);
        for &(axis, sign) in &sides {
            for [a, b] in CORNERS {
                let mut corner = [0.0; 3];
                corner[axis] = sign * size;
                corner[(axis + 1) % 3] = a * size;
                corner[(axis + 2) % 3] = b * size;
                numbers(out, &corner);
            }
        }
        // No bones and no animation.
        words(out, &[0, 0, 24]);
        for (vertex, &(axis, sign)) in (0..).step_by(4).zip(&sides) {
            for corner in 0..4 {
                let mut normal = [0.0; 3];
                normal[axis] = sign;
                words(out, &[vertex + corner, color]);
                numbers(out, &normal);
                numbers(out, &[0.5, 0.5]);
            }
        }
        // Both ways round, so that it does not matter which one is the front.
        words(out, &[24]);
        for side in 0..6 {
            for corners in [[0, 1, 2], [0, 2, 3], [0, 2, 1], [0, 3, 2]] {
                words(out, &corners.map(|c| side * 4 + c));
            }
        }
    }
    text(out, "end");
    std::mem::take(out)
}
/// Holds the camera, and keeps the player out of the picture.
fn hold_camera(aperture: i64, [height, tilt]: [i64; 2]) -> Block {
    let player = local(0);
    let mut out = code![
        set_fixed_point_multiplier(100);
        get_player_agent_no(player);
    ];
    out.extend(at(1, [24_000, 500], 0));
    out.extend(code![agent_set_position(player, 1);]);
    out.extend(at(1, CAMERA, 0));
    out.extend(code![
        position_move_z(1, height);
        position_rotate_x(1, tilt);
        mission_cam_set_mode(1, 0, 0);
        mission_cam_set_position(1);
        mission_cam_set_aperture(aperture);
    ]);
    out
}

/// Says how far the box of everybody is from the camera, in centimeters.
fn tell_distances(text: i64, height: i64) -> Block {
    let (agent, kind, far) = (local(0), local(1), local(2));
    let mut out = code![set_fixed_point_multiplier(100);];
    out.extend(at(1, CAMERA, 0));
    out.extend(code![
        position_move_z(1, height);
        try_for_agents(agent);
        agent_is_human(agent);
        agent_slot_ge(agent, slot::KIND, 1);
        agent_get_slot(kind, agent, slot::KIND);
        agent_get_position(2, agent);
        position_move_z(2, 90);
        get_distance_between_positions(far, 1, 2);
    ]);
    out.extend(say(text, about::LEVEL, &[kind, far]));
    out.extend(code![try_end();]);
    out
}

impl Builder<'_> {
    pub(super) fn levels(&mut self) -> Option<()> {
        let line = self.line;
        let boxes = self.shop.make(SWORD, |item| {
            item.meshes = vec![(RESOURCE.to_owned(), 0)];
        })?;
        let troop = self.troop(&person(&[boxes]))?;
        // Zooming in must have the same effect as coming nearer.
        for aperture in [75, 40] {
            for nearest in NEAREST {
                let camera = if nearest < 20.0 { NEAR } else { HIGH };
                let mut gather = Block::new();
                for soldier in 0..SOLDIERS {
                    let far = nearest * STEP.powi(soldier);
                    // The narrow view has less room to the sides.
                    let wide = if aperture == 75 { 4.6 } else { 2.4 };
                    let middle = f64::from(SOLDIERS - 1) / 2.0;
                    let aside = ((f64::from(soldier) - middle) * wide).to_radians();
                    let kind = self.kind(format!("level, view {aperture}, {far:.1} meters"));
                    let x = CAMERA[0] + (far * aside.sin() * 100.0) as i64;
                    let y = CAMERA[1] + (far * aside.cos() * 100.0) as i64;
                    let who = local(1);
                    gather.extend(self.enter(who, troop, kind, 0, [x, y, 180]));
                    gather.extend(code![agent_set_slot(who, slot::ARMED, boxes);]);
                }
                self.missions.push(Mission {
                    id: "levels",
                    flags: 0,
                    visitors: Vec::new(),
                    player: None,
                    seconds: 12,
                    triggers: vec![
                        (0.5, ONCE, gather),
                        (0.0, ALWAYS, hold_camera(aperture, camera)),
                        (0.45, ALWAYS, hold_places()),
                        (8.0, ONCE, tell_distances(line, camera[0])),
                    ],
                });
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_level_is_a_box() {
        let brf = warhorn_formats::brf::Brf::parse(&resource()).unwrap();
        assert_eq!(brf.problems(), Vec::<String>::new());
        let names: Vec<&str> = brf.meshes.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names[..2], [RESOURCE, "warhorn_levels.lod1"]);
        assert_eq!(names.len(), COLORS.len());
        assert!(brf.meshes.iter().all(|m| m.triangles.len() == 24));
    }
}
