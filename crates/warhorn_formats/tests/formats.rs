mod support;

use support::{Writer, brf, dds, dds_with, scene};
use warhorn_formats::brf::{BodyPart, Brf};
use warhorn_formats::dds::{Dds, PixelFormat};
use warhorn_formats::sco::{LayerCells, Scene};

#[test]
fn brf_records_are_read() {
    let brf = Brf::parse(&brf()).unwrap();
    assert_eq!(brf.textures[0].name, "test.dds");
    assert_eq!(brf.shaders[0].fallbacks, ["fallback"]);
    assert_eq!(brf.materials[0].textures[0], "test");
    assert_eq!(brf.materials[0].parameters, [1.0, 2.0, 3.0, 4.0]);

    let [with, without] = brf.meshes.as_slice() else {
        panic!("expected two meshes");
    };
    assert_eq!(with.vertices[2].tangent.unwrap().handedness, 1);
    assert_eq!(without.vertices[2].tangent, None);
    assert_eq!(without.vertices[2].uv, [2.0, 0.5]);
    assert_eq!(with.triangles, [[0, 1, 2]]);
    assert_eq!(with.skinning[0].weights, [(0, 0.5), (1, 1.0)]);
    assert_eq!(with.frames[0].time, 100);

    assert_eq!(brf.bodies[0].parts.len(), 1);
    assert_eq!(brf.bodies[1].parts.len(), 3);
    assert!(matches!(
        &brf.bodies[1].parts[2],
        BodyPart::Capsule { end, .. } if *end == [0.0, 0.0, 1.0]
    ));
    assert_eq!(brf.skeletons[0].bones[0].parent, -1);
    assert_eq!(brf.animations[0].bones[1][0].frame, 10);
    assert_eq!(brf.animations[0].translations[0].offset, [0.0, 0.0, 2.0]);
    assert_eq!(brf.problems(), Vec::<String>::new());
}

#[test]
fn scenes_of_every_version_are_read() {
    for version in [0, 2, 3, 4] {
        let scene = Scene::parse(&scene(version)).unwrap();
        assert_eq!(scene.version, version);
        assert_eq!(scene.objects.len(), 2);
        let object = &scene.objects[1];
        assert_eq!(object.position, [1.0, 2.0, 3.0]);
        assert_eq!((object.entry, object.menu_entry), (5, 6));
        assert_eq!(object.name, if version == 0 { "" } else { "test_prop" });
        let scale = if version >= 3 { 2.0 } else { 1.0 };
        assert_eq!(object.scale, [scale; 3]);
        assert_eq!(scene.ai_mesh.is_some(), version == 4);
        assert_eq!(scene.terrain.is_some(), version != 0);
        assert_eq!(scene.problems(), Vec::<String>::new());
    }
}

#[test]
fn terrain_runs_are_expanded() {
    let terrain = Scene::parse(&scene(4)).unwrap().terrain.unwrap();
    assert_eq!((terrain.width, terrain.height), (3, 2));
    let cells: Vec<_> = terrain.layers.into_iter().map(|l| l.cells).collect();
    assert_eq!(
        cells,
        [
            Some(LayerCells::Paint(vec![0, 10, 20, 0, 0, 0])),
            None,
            Some(LayerCells::Elevation(vec![0.0, 0.0, 0.0, 0.0, 0.0, 1.5])),
            Some(LayerCells::Color(vec![0x12_3456, 0, 0, 0, 0, 0])),
        ]
    );
}

#[test]
fn ai_mesh_faces_keep_their_optional_value() {
    let mesh = Scene::parse(&scene(4)).unwrap().ai_mesh.unwrap();
    assert_eq!(mesh.faces[0].extra, None);
    assert_eq!(mesh.faces[1].extra, Some(7));
}

#[test]
fn dds_levels_are_located() {
    let dds = Dds::parse(&dds()).unwrap();
    assert_eq!(
        (dds.width, dds.height, dds.format),
        (8, 4, PixelFormat::Bc1)
    );
    assert_eq!(dds.levels, [128..144, 144..152, 152..160, 160..168]);
}

#[test]
fn dds_formats_are_told_apart() {
    let none = b"\0\0\0\0";
    let cases = [
        (dds_with(b"DXT3", 0, [0; 4], 0, 32), PixelFormat::Bc2),
        (dds_with(b"DXT5", 0, [0; 4], 0, 32), PixelFormat::Bc3),
        (
            dds_with(none, 32, [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000], 0, 128),
            PixelFormat::Bgra8,
        ),
        (
            dds_with(none, 16, [0x7C00, 0x3E0, 0x1F, 0x8000], 0, 64),
            PixelFormat::Bgr5A1,
        ),
        (
            dds_with(none, 16, [0xFFFF, 0, 0, 0], 0, 64),
            PixelFormat::L16,
        ),
    ];
    for (file, format) in cases {
        assert_eq!(Dds::parse(&file).unwrap().format, format);
    }
    assert!(Dds::parse(&dds_with(b"DX10", 0, [0; 4], 0, 32)).is_err());
}

#[test]
fn only_single_slice_volumes_are_flat() {
    let with = |depth: u8, caps2: u32| {
        let mut file = dds();
        file[24] = depth;
        file[112..116].copy_from_slice(&caps2.to_le_bytes());
        Dds::parse(&file)
    };
    assert!(with(1, 0x20_0000).is_ok());
    assert!(with(2, 0x20_0000).is_err());
    assert!(with(0, 0x200).is_err());
}

#[test]
fn trailing_bytes_are_an_error_except_in_dds() {
    let with_extra = |mut file: Vec<u8>| {
        file.push(0);
        file
    };
    assert!(Brf::parse(&with_extra(brf())).is_err());
    assert!(Scene::parse(&with_extra(scene(4))).is_err());
    assert!(Dds::parse(&with_extra(dds())).is_ok());
}

#[test]
fn huge_counts_are_rejected_before_allocating() {
    let mut w = Writer::default();
    w.string("rfver ").u32(1).string("mesh").u32(u32::MAX);
    let error = Brf::parse(&w.0).unwrap_err();
    assert!(error.message.contains("does not fit"), "{error}");
    assert!(Scene::parse(&u32::MAX.to_le_bytes()).is_err());
}

#[test]
fn contradictions_are_reported() {
    let mut brf = Brf::parse(&brf()).unwrap();
    brf.meshes[0].triangles[0][0] = 99;
    brf.skeletons[0].bones[0].parent = 1;
    assert_eq!(brf.problems().len(), 2);
}
