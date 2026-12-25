//! Builds small BRF, SCO and DDS files from scratch. No game data is used.

#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn u32(&mut self, value: u32) -> &mut Self {
        self.bytes(&value.to_le_bytes())
    }

    pub fn f32s(&mut self, values: &[f32]) -> &mut Self {
        for value in values {
            self.bytes(&value.to_le_bytes());
        }
        self
    }

    pub fn string(&mut self, text: &str) -> &mut Self {
        self.u32(text.len() as u32).bytes(text.as_bytes())
    }

    pub fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        self.0.extend_from_slice(bytes);
        self
    }
}

/// One record of every kind, with every optional part present.
pub fn brf() -> Vec<u8> {
    let mut w = Writer::default();
    w.string("rfver ").u32(1);
    w.string("texture").u32(1).string("test.dds").u32(3);

    w.string("shader").u32(1).string("test_shader");
    w.u32(0x20).u32(0).string("technique");
    w.u32(1).string("fallback");
    w.u32(1).u32(1).u32(u32::MAX).u32(2).u32(0);

    w.string("material").u32(1).string("test_material");
    w.u32(7).string("test_shader");
    for texture in ["test", "none", "none", "none", "none"] {
        w.string(texture);
    }
    w.f32s(&[1.0, 2.0, 3.0, 4.0]);

    w.string("mesh").u32(2);
    mesh(&mut w, "with_tangents", true);
    mesh(&mut w, "without_tangents", false);

    w.string("body").u32(2);
    w.string("single").string("sphere");
    w.f32s(&[0.5, 1.0, 2.0, 3.0]).u32(0);
    w.string("many").string("composite").u32(3);
    w.string("manifold").u32(3).f32s(&TRIANGLE);
    w.u32(1).u32(u32::MAX).u32(0).u32(3).u32(0).u32(1).u32(2);
    w.string("face").u32(3).f32s(&TRIANGLE).u32(9);
    w.string("capsule");
    w.f32s(&[0.25, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]).u32(0);

    w.string("skeleton").u32(1).string("test_skeleton").u32(2);
    for (parent, name) in [(u32::MAX, "root"), (0, "child")] {
        w.u32(parent).string(name).u32(0);
        w.f32s(&IDENTITY).f32s(&[0.0, 0.0, 1.0]);
    }

    w.string("skeleton_anim").u32(1).string("test_animation");
    w.u32(2);
    w.u32(1).u32(0).f32s(&[1.0, 0.0, 0.0, 0.0]);
    w.u32(1).u32(10).f32s(&[0.0, 1.0, 0.0, 0.0]);
    w.u32(1).u32(5).f32s(&[0.0, 0.0, 2.0]);

    w.string("end");
    w.0
}

const TRIANGLE: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
const IDENTITY: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

fn mesh(w: &mut Writer, name: &str, tangents: bool) {
    w.string(name);
    w.u32(if tangents { 0x3_0000 } else { 0x2_0000 });
    w.string("test_material");
    w.u32(3).f32s(&TRIANGLE);
    w.u32(1)
        .u32(4)
        .u32(2)
        .u32(0)
        .f32s(&[0.5])
        .u32(1)
        .f32s(&[1.0]);
    w.u32(1).u32(100);
    w.u32(3).f32s(&TRIANGLE);
    w.u32(3).f32s(&[0.0, 0.0, 1.0].repeat(3));
    w.u32(3);
    for index in 0..3 {
        w.u32(index).u32(0xFFFF_FFFF).f32s(&[0.0, 0.0, 1.0]);
        if tangents {
            w.f32s(&[1.0, 0.0, 0.0]).bytes(&[1]);
        }
        w.f32s(&[index as f32, 0.5]);
    }
    w.u32(1).u32(0).u32(1).u32(2);
}

/// A scene with two objects and terrain. Version 4 also has an AI mesh.
pub fn scene(version: u32) -> Vec<u8> {
    let mut w = Writer::default();
    if version > 0 {
        w.u32(0xFFFF_FD33).u32(version);
    }
    w.u32(2);
    for id in 0..2 {
        w.u32(1).u32(id).u32(0xCCCC_CCCC);
        w.f32s(&IDENTITY).f32s(&[id as f32, 2.0, 3.0]);
        if version >= 2 {
            w.string("test_prop");
        }
        w.u32(5).u32(6);
        if version >= 3 {
            w.f32s(&[2.0, 2.0, 2.0]);
        }
    }
    if version >= 4 {
        let mut ai = Writer::default();
        ai.u32(3).f32s(&TRIANGLE);
        ai.u32(3);
        for edge in 0..3 {
            ai.u32(edge).u32(0).u32(0).u32(0).u32(0);
        }
        ai.u32(2);
        for extra in [None, Some(7)] {
            ai.u32(3).u32(0).u32(1).u32(2).u32(0).u32(1).u32(2);
            match extra {
                Some(value) => ai.u32(1).u32(value),
                None => ai.u32(0),
            };
        }
        w.u32(ai.0.len() as u32).bytes(&ai.0);
    }
    if version >= 2 {
        let mut t = Writer::default();
        t.u32(4).u32(3).u32(2);
        // Skips 1 cell, has 2 values, then skips the last 3.
        t.u32(0).string("paint").u32(1);
        t.u32(1).u32(2).bytes(&[10, 20]).u32(3);
        t.u32(1).string("unused").u32(0);
        // Ends with values instead of a skip.
        t.u32(2).string("ground_elevation").u32(1);
        t.u32(5).u32(1).f32s(&[1.5]);
        t.u32(3).string("ground_leveling").u32(1);
        t.u32(0).u32(1).u32(0x12_3456).u32(5);
        w.u32(0xFF4A_D1A6).u32(t.0.len() as u32).bytes(&t.0);
    }
    w.0
}

/// A compressed 8x4 texture with all of its mip levels.
pub fn dds() -> Vec<u8> {
    dds_with(b"DXT1", 0, [0; 4], 4, 8 * (2 + 1 + 1 + 1))
}

pub fn dds_with(
    fourcc: &[u8; 4],
    bits: u32,
    masks: [u32; 4],
    levels: u32,
    payload: usize,
) -> Vec<u8> {
    let mut w = Writer::default();
    w.bytes(b"DDS ").u32(124).u32(0x1007);
    w.u32(4).u32(8).u32(0).u32(0).u32(levels);
    w.bytes(&[0; 44]);
    w.u32(32).u32(if bits == 0 { 4 } else { 0x40 });
    w.bytes(fourcc).u32(bits);
    for mask in masks {
        w.u32(mask);
    }
    w.u32(0x1000).u32(0).bytes(&[0; 12]);
    w.bytes(&vec![0; payload]);
    w.0
}
