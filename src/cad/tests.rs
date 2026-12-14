use crate::cad::camera::{Camera3D, Ray3D};
use crate::cad::document::CadDocument;
use crate::cad::export::{export_dxf, export_obj, export_stl, load_ndesk, save_ndesk};
use crate::cad::mesh::{BodyShape, MaterialPreset, Transform3D, build_body_mesh};
use crate::cad::sketch::{Sketch2D, SketchEntity, SketchPlane};
use glam::{Vec2, Vec3};

#[test]
fn box_volume_area_and_brep_edges_are_exact() {
    let mesh = build_body_mesh(
        &BodyShape::Box {
            width: 20.0,
            depth: 30.0,
            height: 40.0,
            chamfer: 0.0,
        },
        &Transform3D::default(),
        &[],
    );
    assert!((mesh.volume_mm3 - 24_000.0).abs() < 1.0);
    // Surface area = 2*(20*30 + 20*40 + 30*40) = 2*(600 + 800 + 1200) = 5200 mm^2
    assert!((mesh.area_mm2 - 5200.0).abs() < 1.0);
    // Analytic box has 12 sharp B-Rep edges (not 18 triangulated diagonals!)
    assert_eq!(mesh.feature_edges.len(), 12);
}

#[test]
fn hollow_cylinder_volume_and_ray_pick() {
    let mesh = build_body_mesh(
        &BodyShape::Cylinder {
            radius: 20.0,
            inner_radius: 10.0,
            height: 50.0,
            segments: 96,
        },
        &Transform3D::default(),
        &[],
    );
    let expected = std::f64::consts::PI * (400.0 - 100.0) * 50.0;
    assert!((mesh.volume_mm3 - expected).abs() / expected < 0.005);

    // Ray down central bore (0, 0, 100 -> -Z) misses because of inner Ø20 hole!
    let center_ray = Ray3D {
        origin: Vec3::new(0.0, 0.0, 100.0),
        dir: Vec3::NEG_Z,
    };
    assert!(mesh.ray_intersect(&center_ray).is_none());

    // Ray onto annular wall (15, 0, 100 -> -Z) hits top cap at Z = 50 -> t = 50
    let wall_ray = Ray3D {
        origin: Vec3::new(15.0, 0.0, 100.0),
        dir: Vec3::NEG_Z,
    };
    let hit_t = mesh.ray_intersect(&wall_ray).expect("should hit annular cap");
    assert!((hit_t - 50.0).abs() < 0.05);
}

#[test]
fn sketch_extrude_and_chained_lines_work() {
    let mut sk = Sketch2D::new(1, "Test Sketch", SketchPlane::XY);
    // 4 chained lines forming a 30x20 rectangle
    sk.entities.push(SketchEntity::Line { start: [0.0, 0.0], end: [30.0, 0.0], construction: false });
    sk.entities.push(SketchEntity::Line { start: [30.0, 0.0], end: [30.0, 20.0], construction: false });
    sk.entities.push(SketchEntity::Line { start: [30.0, 20.0], end: [0.0, 20.0], construction: false });
    sk.entities.push(SketchEntity::Line { start: [0.0, 20.0], end: [0.0, 0.0], construction: false });

    let loops = sk.extract_closed_loops(32);
    assert_eq!(loops.len(), 1);

    let mesh = build_body_mesh(
        &BodyShape::Extrude {
            sketch_id: 1,
            depth: 10.0,
            symmetric: false,
        },
        &Transform3D::default(),
        &[sk],
    );
    // 30 * 20 * 10 = 6000 mm^3
    assert!((mesh.volume_mm3 - 6000.0).abs() < 1.0);
}

#[test]
fn demo_flange_projections_and_exporters_work() {
    let doc = CadDocument::demo_flange();
    let meshes = doc.build_active_meshes();
    assert_eq!(meshes.len(), 7);
    assert!(doc.total_mass_grams(&meshes) > 500.0);
    assert_eq!(MaterialPreset::Steel45.density_g_cm3(), 7.85);

    let refs: Vec<&_> = meshes.iter().map(|(_, m)| m).collect();
    let views = doc.drawing.build_associative_views(&refs);
    assert_eq!(views.len(), 4); // Главный вид, Вид сверху, Вид слева, Изометрия

    // Test camera screen ray & projection consistency
    let cam = Camera3D::default();
    let sp = cam
        .project_point(Vec3::new(10.0, 5.0, 12.0), Vec2::ZERO, Vec2::new(1200.0, 800.0))
        .expect("visible point");
    let ray = cam.screen_ray(sp, Vec2::ZERO, Vec2::new(1200.0, 800.0));
    let dir_expected = (Vec3::new(10.0, 5.0, 12.0) - cam.eye()).normalize();
    assert!(ray.dir.dot(dir_expected) > 0.9999);

    // Export roundtrip in temp dir
    let tmp = std::env::temp_dir().join("neurodesk_test_exports");
    let _ = std::fs::create_dir_all(&tmp);
    let ndesk_p = tmp.join("test.ndesk");
    let dxf_p = tmp.join("test.dxf");
    let stl_p = tmp.join("test.stl");
    let obj_p = tmp.join("test.obj");

    save_ndesk(&doc, &ndesk_p).unwrap();
    let loaded = load_ndesk(&ndesk_p).unwrap();
    assert_eq!(loaded.bodies.len(), doc.bodies.len());

    export_dxf(&doc, &meshes, &dxf_p).unwrap();
    export_stl(&meshes, &stl_p).unwrap();
    export_obj(&doc, &meshes, &obj_p).unwrap();

    let dxf_str = std::fs::read_to_string(&dxf_p).unwrap();
    assert!(dxf_str.contains("GOST_STAMP"));
    assert!(dxf_str.contains("VISIBLE_EDGES"));
    let _ = std::fs::remove_dir_all(&tmp);
}
