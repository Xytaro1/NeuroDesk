use crate::cad::document::CadDocument;
use crate::cad::drawing::DrawingEntity2D;
use crate::cad::mesh::GeneratedMesh;
use glam::{Vec2, Vec3};
use std::fmt::Write as _;
use std::path::Path;

pub fn save_ndesk(doc: &CadDocument, path: &Path) -> Result<(), String> {
    let json = serde_json::to_string_pretty(doc).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

pub fn load_ndesk(path: &Path) -> Result<CadDocument, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Export active 3D solids to ASCII STL (compatible with slicers, Fusion 360, KOMPAS-3D, FreeCAD).
pub fn export_stl(meshes: &[(u64, GeneratedMesh)], path: &Path) -> Result<(), String> {
    let mut out = String::with_capacity(65_536);
    writeln!(out, "solid neurodesk_model").unwrap();
    for (_, mesh) in meshes {
        for tri in mesh.indices.chunks_exact(3) {
            let v0 = Vec3::from_array(mesh.vertices[tri[0] as usize].pos);
            let v1 = Vec3::from_array(mesh.vertices[tri[1] as usize].pos);
            let v2 = Vec3::from_array(mesh.vertices[tri[2] as usize].pos);
            let n = (v1 - v0).cross(v2 - v0).normalize_or_zero();
            writeln!(out, "  facet normal {:.6} {:.6} {:.6}", n.x, n.y, n.z).unwrap();
            writeln!(out, "    outer loop").unwrap();
            writeln!(out, "      vertex {:.6} {:.6} {:.6}", v0.x, v0.y, v0.z).unwrap();
            writeln!(out, "      vertex {:.6} {:.6} {:.6}", v1.x, v1.y, v1.z).unwrap();
            writeln!(out, "      vertex {:.6} {:.6} {:.6}", v2.x, v2.y, v2.z).unwrap();
            writeln!(out, "    endloop").unwrap();
            writeln!(out, "  endfacet").unwrap();
        }
    }
    writeln!(out, "endsolid neurodesk_model").unwrap();
    std::fs::write(path, out).map_err(|e| e.to_string())
}

/// Export active 3D solids to Wavefront OBJ.
pub fn export_obj(doc: &CadDocument, meshes: &[(u64, GeneratedMesh)], path: &Path) -> Result<(), String> {
    let mut out = String::with_capacity(65_536);
    writeln!(
        out,
        "# NeuroDesk CAD v{} Wavefront OBJ Export",
        env!("CARGO_PKG_VERSION")
    )
    .unwrap();
    writeln!(out, "# Units: millimeters").unwrap();
    let mut v_offset = 1_u32;
    for (bid, mesh) in meshes {
        let name = doc
            .bodies
            .iter()
            .find(|b| b.id == *bid)
            .map(|b| b.name.as_str())
            .unwrap_or("body");
        writeln!(out, "\no {}", name.replace(' ', "_")).unwrap();
        for v in &mesh.vertices {
            writeln!(out, "v {:.5} {:.5} {:.5}", v.pos[0], v.pos[1], v.pos[2]).unwrap();
        }
        for v in &mesh.vertices {
            writeln!(out, "vn {:.5} {:.5} {:.5}", v.normal[0], v.normal[1], v.normal[2]).unwrap();
        }
        for tri in mesh.indices.chunks_exact(3) {
            let a = v_offset + tri[0];
            let b = v_offset + tri[1];
            let c = v_offset + tri[2];
            writeln!(out, "f {a}//{a} {b}//{b} {c}//{c}").unwrap();
        }
        v_offset += mesh.vertices.len() as u32;
    }
    std::fs::write(path, out).map_err(|e| e.to_string())
}

/// Export 2D GOST ESKD drawing sheet (frame, GOST 2.104 title block, projected 3D views, centerlines,
/// and 2D annotations) to industry-standard AutoCAD R12 ASCII `.dxf`!
pub fn export_dxf(doc: &CadDocument, meshes: &[(u64, GeneratedMesh)], path: &Path) -> Result<(), String> {
    let mut out = String::with_capacity(65_536);
    // Minimal clean AutoCAD R12 DXF header + ENTITIES section so AutoCAD, KOMPAS-3D, LibreCAD, QCAD open it directly
    out.push_str("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n");
    out.push_str("0\nSECTION\n2\nENTITIES\n");

    let push_line = |buf: &mut String, layer: &str, color: i32, a: Vec2, b: Vec2| {
        writeln!(
            buf,
            "0\nLINE\n8\n{layer}\n62\n{color}\n10\n{:.4}\n20\n{:.4}\n30\n0.0\n11\n{:.4}\n21\n{:.4}\n31\n0.0",
            a.x, a.y, b.x, b.y
        )
        .unwrap();
    };

    let push_circle = |buf: &mut String, layer: &str, color: i32, c: Vec2, r: f32| {
        writeln!(
            buf,
            "0\nCIRCLE\n8\n{layer}\n62\n{color}\n10\n{:.4}\n20\n{:.4}\n30\n0.0\n40\n{:.4}",
            c.x, c.y, r
        )
        .unwrap();
    };

    let push_rect = |buf: &mut String, layer: &str, color: i32, mn: Vec2, mx: Vec2| {
        let p0 = Vec2::new(mn.x, mn.y);
        let p1 = Vec2::new(mx.x, mn.y);
        let p2 = Vec2::new(mx.x, mx.y);
        let p3 = Vec2::new(mn.x, mx.y);
        push_line(buf, layer, color, p0, p1);
        push_line(buf, layer, color, p1, p2);
        push_line(buf, layer, color, p2, p3);
        push_line(buf, layer, color, p3, p0);
    };

    let sheet_sz = doc.drawing.format.size_mm();
    // Outer sheet edge + GOST inner frame (20mm left, 5mm top/right/bottom)
    push_rect(&mut out, "GOST_SHEET", 8, Vec2::ZERO, sheet_sz);
    let frame_min = Vec2::new(20.0, 5.0);
    let frame_max = Vec2::new(sheet_sz.x - 5.0, sheet_sz.y - 5.0);
    push_rect(&mut out, "GOST_FRAME", 7, frame_min, frame_max);

    // GOST 2.104-2006 Title block outer rectangle (185x55 at bottom-right of inner frame)
    let tb_min = Vec2::new((frame_max.x - 185.0).max(frame_min.x), frame_min.y);
    let tb_max = Vec2::new(frame_max.x, frame_min.y + 55.0);
    push_rect(&mut out, "GOST_STAMP", 7, tb_min, tb_max);

    // Associative 3D projected views
    let mesh_refs: Vec<&GeneratedMesh> = meshes.iter().map(|(_, m)| m).collect();
    for view in doc.drawing.build_associative_views(&mesh_refs) {
        for seg in &view.segments {
            push_line(&mut out, "VISIBLE_EDGES", 7, seg[0], seg[1]);
        }
        for cl in &view.centerlines {
            push_line(&mut out, "CENTERLINES", 1, cl[0], cl[1]);
        }
    }

    // User 2D drafting entities
    for ent in &doc.drawing.entities {
        match ent {
            DrawingEntity2D::Line {
                start,
                end,
                centerline,
            } => {
                let (layer, col) = if *centerline {
                    ("CENTERLINES", 1)
                } else {
                    ("DRAFT_2D", 7)
                };
                push_line(
                    &mut out,
                    layer,
                    col,
                    Vec2::from_array(*start),
                    Vec2::from_array(*end),
                );
            }
            DrawingEntity2D::Circle { center, radius } => {
                push_circle(&mut out, "DRAFT_2D", 7, Vec2::from_array(*center), *radius);
            }
            DrawingEntity2D::Rectangle { min, max } => {
                push_rect(
                    &mut out,
                    "DRAFT_2D",
                    7,
                    Vec2::from_array(*min),
                    Vec2::from_array(*max),
                );
            }
            DrawingEntity2D::LinearDimension { p1, p2, offset, .. } => {
                let a = Vec2::from_array(*p1);
                let b = Vec2::from_array(*p2);
                let dir = (b - a).normalize_or_zero();
                let n = Vec2::new(-dir.y, dir.x);
                let da = a + n * (*offset);
                let db = b + n * (*offset);
                push_line(&mut out, "DIMENSIONS", 3, a, da);
                push_line(&mut out, "DIMENSIONS", 3, b, db);
                push_line(&mut out, "DIMENSIONS", 3, da, db);
            }
            DrawingEntity2D::Note { .. } => {}
        }
    }

    out.push_str("0\nENDSEC\n0\nEOF\n");
    std::fs::write(path, out).map_err(|e| e.to_string())
}
