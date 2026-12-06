// src/backend/cad3d.rs
// 3D (STL, OBJ, PLY, OFF, GLB/GLTF, Blender, 3MF, DAE, FBX) ve
// CAD (DXF, STEP/STP, IGES/IGS, FCStd, SCAD) dosya çözümleme + normalize geometri çıkarımı

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, Cursor, Read};
use std::process::{Command, Stdio};

const MAX_READ_BYTES: u64 = 64 * 1024 * 1024;
const MAX_VIEW_TRIS: usize = 24000;
const MAX_VIEW_SEGS: usize = 8000;
const MAX_VIEW_PTS: usize = 6000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CadPreviewData {
    pub format_label: String,
    pub is_2d_drawing: bool,
    pub vertex_count: usize,
    pub face_count: usize,
    pub edge_or_entity_count: usize,
    pub object_or_layer_count: usize,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub layers_or_objects: Vec<String>,
    pub details: Vec<(String, String)>,
    /// [-1.0..1.0]^3 uzayına normalize edilmiş üçgen yüzler (interaktif 3D görünüm)
    pub triangles: Vec<[[f32; 3]; 3]>,
    /// [-1.0..1.0]^3 uzayına normalize edilmiş çizgi segmentleri ve katman/parça rengi
    pub segments: Vec<([f32; 3], [f32; 3], [u8; 3])>,
    /// [-1.0..1.0]^3 uzayına normalize edilmiş nokta bulutu örnekleri (STEP/IGES)
    pub points: Vec<[f32; 3]>,
}

pub fn is_cad_or_3d_extension(ext_lower: &str) -> bool {
    matches!(
        ext_lower,
        "stl"
            | "obj"
            | "ply"
            | "off"
            | "glb"
            | "gltf"
            | "3mf"
            | "dae"
            | "fbx"
            | "3ds"
            | "dxf"
            | "step"
            | "stp"
            | "iges"
            | "igs"
            | "blend"
            | "fcstd"
            | "scad"
    )
}

pub fn build_cad_3d_preview(
    path: &str,
    ext_lower: &str,
) -> Option<(CadPreviewData, Option<(Vec<u8>, u32, u32)>)> {
    match ext_lower {
        "stl" => {
            let bytes = read_bounded_bytes(path, MAX_READ_BYTES)?;
            Some((parse_stl(&bytes)?, None))
        }
        "obj" => {
            let bytes = read_bounded_bytes(path, MAX_READ_BYTES)?;
            Some((parse_obj(&bytes)?, None))
        }
        "ply" => {
            let bytes = read_bounded_bytes(path, MAX_READ_BYTES)?;
            Some((parse_ply(&bytes)?, None))
        }
        "off" => {
            let bytes = read_bounded_bytes(path, MAX_READ_BYTES)?;
            Some((parse_off(&bytes)?, None))
        }
        "glb" | "gltf" => {
            let bytes = read_bounded_bytes(path, MAX_READ_BYTES)?;
            Some((parse_glb_or_gltf(&bytes, ext_lower == "glb")?, None))
        }
        "dxf" => {
            let bytes = read_bounded_bytes(path, MAX_READ_BYTES)?;
            Some((parse_dxf(&bytes)?, None))
        }
        "step" | "stp" => {
            let bytes = read_bounded_bytes(path, MAX_READ_BYTES)?;
            Some((parse_step(&bytes)?, None))
        }
        "iges" | "igs" => {
            let bytes = read_bounded_bytes(path, MAX_READ_BYTES)?;
            Some((parse_iges(&bytes)?, None))
        }
        "3mf" => Some(parse_3mf(path)?),
        "fcstd" => Some(parse_fcstd(path)?),
        "blend" => parse_blend(path),
        "dae" => {
            let bytes = read_bounded_bytes(path, MAX_READ_BYTES)?;
            Some((parse_dae(&bytes)?, None))
        }
        "fbx" => {
            let bytes = read_bounded_bytes(path, 8 * 1024 * 1024)?;
            Some((parse_fbx(&bytes)?, None))
        }
        "scad" => {
            let bytes = read_bounded_bytes(path, 4 * 1024 * 1024)?;
            Some((parse_scad(&bytes)?, None))
        }
        "3ds" => {
            let bytes = read_bounded_bytes(path, 8 * 1024 * 1024)?;
            Some((parse_3ds(&bytes)?, None))
        }
        _ => None,
    }
}

fn read_bounded_bytes(path: &str, max_bytes: u64) -> Option<Vec<u8>> {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > max_bytes {
            let mut f = std::fs::File::open(path).ok()?;
            let mut buf = vec![0u8; max_bytes as usize];
            let n = f.read(&mut buf).ok()?;
            buf.truncate(n);
            return Some(buf);
        }
        return std::fs::read(path).ok();
    }
    crate::backend::fs_ops::read_file_bytes_elevated(path).ok()
}

fn subsample_vec<T: Clone>(items: Vec<T>, max_len: usize) -> Vec<T> {
    if items.len() <= max_len || max_len == 0 {
        return items;
    }
    let step = items.len() as f64 / max_len as f64;
    let mut out = Vec::with_capacity(max_len);
    for i in 0..max_len {
        let idx = ((i as f64 * step) as usize).min(items.len() - 1);
        out.push(items[idx].clone());
    }
    out
}

#[inline]
fn is_sane_point(p: [f32; 3]) -> bool {
    p[0].is_finite()
        && p[1].is_finite()
        && p[2].is_finite()
        && p[0].abs() <= 1e12
        && p[1].abs() <= 1e12
        && p[2].abs() <= 1e12
}

#[inline]
fn is_valid_triangle(tri: &[[f32; 3]; 3]) -> bool {
    if !is_sane_point(tri[0]) || !is_sane_point(tri[1]) || !is_sane_point(tri[2]) {
        return false;
    }
    let ux = tri[1][0] - tri[0][0];
    let uy = tri[1][1] - tri[0][1];
    let uz = tri[1][2] - tri[0][2];
    let vx = tri[2][0] - tri[0][0];
    let vy = tri[2][1] - tri[0][1];
    let vz = tri[2][2] - tri[0][2];
    let cx = uy * vz - uz * vy;
    let cy = uz * vx - ux * vz;
    let cz = ux * vy - uy * vx;
    (cx * cx + cy * cy + cz * cz) > 1e-18
}

fn update_bounds(min_b: &mut [f32; 3], max_b: &mut [f32; 3], any: &mut bool, p: [f32; 3]) {
    if !is_sane_point(p) {
        return;
    }
    if !*any {
        *min_b = p;
        *max_b = p;
        *any = true;
    } else {
        for i in 0..3 {
            if p[i] < min_b[i] {
                min_b[i] = p[i];
            }
            if p[i] > max_b[i] {
                max_b[i] = p[i];
            }
        }
    }
}

fn compute_norm_params(min_b: [f32; 3], max_b: [f32; 3], has_bounds: bool) -> ([f32; 3], f32) {
    if !has_bounds {
        return ([0.0, 0.0, 0.0], 1.0);
    }
    let cx = (min_b[0] + max_b[0]) * 0.5;
    let cy = (min_b[1] + max_b[1]) * 0.5;
    let cz = (min_b[2] + max_b[2]) * 0.5;
    let dx = (max_b[0] - min_b[0]).abs();
    let dy = (max_b[1] - min_b[1]).abs();
    let dz = (max_b[2] - min_b[2]).abs();
    let span = dx.max(dy).max(dz);
    let scale = if span > 1e-6 { 1.8 / span } else { 1.0 };
    ([cx, cy, cz], scale)
}

#[inline]
fn norm_pt(p: [f32; 3], center: [f32; 3], scale: f32) -> [f32; 3] {
    [
        (p[0] - center[0]) * scale,
        (p[1] - center[1]) * scale,
        (p[2] - center[2]) * scale,
    ]
}

fn normalize_geometry(
    raw_tris: Vec<[[f32; 3]; 3]>,
    raw_segs: Vec<([f32; 3], [f32; 3], [u8; 3])>,
    raw_pts: Vec<[f32; 3]>,
) -> (
    [f32; 3],
    [f32; 3],
    Vec<[[f32; 3]; 3]>,
    Vec<([f32; 3], [f32; 3], [u8; 3])>,
    Vec<[f32; 3]>,
) {
    let mut min_b = [0.0f32; 3];
    let mut max_b = [0.0f32; 3];
    let mut any = false;

    let clean_tris: Vec<[[f32; 3]; 3]> = raw_tris.into_iter().filter(is_valid_triangle).collect();
    let clean_segs: Vec<([f32; 3], [f32; 3], [u8; 3])> = raw_segs
        .into_iter()
        .filter(|(a, b, _)| is_sane_point(*a) && is_sane_point(*b))
        .collect();
    let clean_pts: Vec<[f32; 3]> = raw_pts.into_iter().filter(|p| is_sane_point(*p)).collect();

    for tri in &clean_tris {
        for v in tri {
            update_bounds(&mut min_b, &mut max_b, &mut any, *v);
        }
    }
    for (a, b, _) in &clean_segs {
        update_bounds(&mut min_b, &mut max_b, &mut any, *a);
        update_bounds(&mut min_b, &mut max_b, &mut any, *b);
    }
    for p in &clean_pts {
        update_bounds(&mut min_b, &mut max_b, &mut any, *p);
    }

    let (center, scale) = compute_norm_params(min_b, max_b, any);

    let tris = subsample_vec(clean_tris, MAX_VIEW_TRIS)
        .into_iter()
        .map(|tri| [norm_pt(tri[0], center, scale), norm_pt(tri[1], center, scale), norm_pt(tri[2], center, scale)])
        .collect();
    let segs = subsample_vec(clean_segs, MAX_VIEW_SEGS)
        .into_iter()
        .map(|(a, b, col)| (norm_pt(a, center, scale), norm_pt(b, center, scale), col))
        .collect();
    let pts = subsample_vec(clean_pts, MAX_VIEW_PTS)
        .into_iter()
        .map(|p| norm_pt(p, center, scale))
        .collect();

    (min_b, max_b, tris, segs, pts)
}

// ── STL (Binary & ASCII) ─────────────────────────────────────────────────────

pub fn parse_stl(bytes: &[u8]) -> Option<CadPreviewData> {
    if bytes.len() < 15 {
        return None;
    }

    // ASCII STL kontrolü ("solid" ile başlar ve içerisinde "facet normal" / "vertex" geçer)
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]);
    let looks_ascii = head.trim_start().starts_with("solid")
        && (head.contains("facet") || String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).contains("vertex"));

    if looks_ascii {
        if let Some(ascii) = parse_stl_ascii(bytes) {
            return Some(ascii);
        }
    }
    parse_stl_binary(bytes)
}

fn parse_stl_ascii(bytes: &[u8]) -> Option<CadPreviewData> {
    let reader = Cursor::new(bytes);
    let mut tris: Vec<[[f32; 3]; 3]> = Vec::new();
    let mut cur_verts: Vec<[f32; 3]> = Vec::with_capacity(3);
    let mut solid_name = String::new();

    for line_res in reader.lines() {
        let Ok(line) = line_res else { break };
        let tr = line.trim();
        if tr.starts_with("solid ") && solid_name.is_empty() {
            solid_name = tr["solid ".len()..].trim().to_string();
        } else if let Some(rest) = tr.strip_prefix("vertex") {
            let mut nums = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (nums.next(), nums.next(), nums.next()) {
                cur_verts.push([x, y, z]);
                if cur_verts.len() == 3 {
                    tris.push([cur_verts[0], cur_verts[1], cur_verts[2]]);
                    cur_verts.clear();
                }
            }
        }
    }

    if tris.is_empty() {
        return None;
    }
    let total_faces = tris.len();
    let (bmin, bmax, norm_tris, _, _) = normalize_geometry(tris, Vec::new(), Vec::new());
    let mut details = vec![("Kodlama".into(), "ASCII STL".into())];
    if !solid_name.is_empty() {
        details.push(("Katı Adı".into(), solid_name.clone()));
    }
    Some(CadPreviewData {
        format_label: "STL Mesh (ASCII)".into(),
        is_2d_drawing: false,
        vertex_count: total_faces * 3,
        face_count: total_faces,
        edge_or_entity_count: total_faces * 3,
        object_or_layer_count: if solid_name.is_empty() { 1 } else { 1 },
        bounds_min: bmin,
        bounds_max: bmax,
        layers_or_objects: if solid_name.is_empty() { vec![] } else { vec![solid_name] },
        details,
        triangles: norm_tris,
        segments: Vec::new(),
        points: Vec::new(),
    })
}

fn parse_stl_binary(bytes: &[u8]) -> Option<CadPreviewData> {
    if bytes.len() < 84 {
        return None;
    }
    let header_str = String::from_utf8_lossy(&bytes[..80])
        .trim_matches(|c: char| c == '\0' || c.is_whitespace())
        .to_string();
    let tri_count = u32::from_le_bytes(bytes[80..84].try_into().ok()?) as usize;
    let avail_tris = (bytes.len() - 84) / 50;
    let count = tri_count.min(avail_tris);
    if count == 0 {
        return None;
    }

    let read_f32_le = |off: usize| -> f32 {
        f32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
    };

    let mut tris = Vec::with_capacity(count.min(MAX_VIEW_TRIS));
    let mut min_b = [0.0f32; 3];
    let mut max_b = [0.0f32; 3];
    let mut any = false;

    // Büyük STL'lerde (ör. 1M üçgen) tüm dosyanın bounding box'ını tarayıp örneklemeli yükle
    let step = (count / MAX_VIEW_TRIS).max(1);
    for i in 0..count {
        let base = 84 + i * 50;
        let v0 = [read_f32_le(base + 12), read_f32_le(base + 16), read_f32_le(base + 20)];
        let v1 = [read_f32_le(base + 24), read_f32_le(base + 28), read_f32_le(base + 32)];
        let v2 = [read_f32_le(base + 36), read_f32_le(base + 40), read_f32_le(base + 44)];
        update_bounds(&mut min_b, &mut max_b, &mut any, v0);
        update_bounds(&mut min_b, &mut max_b, &mut any, v1);
        update_bounds(&mut min_b, &mut max_b, &mut any, v2);
        if i % step == 0 && tris.len() < MAX_VIEW_TRIS {
            tris.push([v0, v1, v2]);
        }
    }

    let (center, scale) = compute_norm_params(min_b, max_b, any);
    for tri in &mut tris {
        for v in tri {
            *v = norm_pt(*v, center, scale);
        }
    }

    let mut details = vec![("Kodlama".into(), "Binary STL".into())];
    if !header_str.is_empty() {
        details.push(("Başlık".into(), header_str.chars().take(48).collect()));
    }
    Some(CadPreviewData {
        format_label: "STL Mesh (Binary)".into(),
        is_2d_drawing: false,
        vertex_count: count * 3,
        face_count: count,
        edge_or_entity_count: count * 3,
        object_or_layer_count: 1,
        bounds_min: min_b,
        bounds_max: max_b,
        layers_or_objects: Vec::new(),
        details,
        triangles: tris,
        segments: Vec::new(),
        points: Vec::new(),
    })
}

// ── Wavefront OBJ ────────────────────────────────────────────────────────────

pub fn parse_obj(bytes: &[u8]) -> Option<CadPreviewData> {
    let mut verts: Vec<[f32; 3]> = Vec::new();
    let mut tris: Vec<[[f32; 3]; 3]> = Vec::new();
    let mut objects: Vec<String> = Vec::new();
    let mut face_count = 0usize;

    let reader = Cursor::new(bytes);
    for line_res in reader.lines() {
        let Ok(line) = line_res else { break };
        let tr = line.trim();
        if tr.is_empty() || tr.starts_with('#') {
            continue;
        }
        if let Some(rest) = tr.strip_prefix("v ") {
            let mut nums = rest.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            if let (Some(x), Some(y), Some(z)) = (nums.next(), nums.next(), nums.next()) {
                verts.push([x, y, z]);
            }
        } else if let Some(rest) = tr.strip_prefix("f ") {
            let mut idx_list = Vec::with_capacity(4);
            for tok in rest.split_whitespace() {
                let v_str = tok.split('/').next().unwrap_or("");
                if let Ok(raw_i) = v_str.parse::<isize>() {
                    let resolved = if raw_i > 0 {
                        (raw_i - 1) as usize
                    } else if raw_i < 0 {
                        verts.len().saturating_sub((-raw_i) as usize)
                    } else {
                        continue;
                    };
                    if resolved < verts.len() {
                        idx_list.push(resolved);
                    }
                }
            }
            if idx_list.len() >= 3 {
                face_count += 1;
                for i in 1..(idx_list.len() - 1) {
                    tris.push([verts[idx_list[0]], verts[idx_list[i]], verts[idx_list[i + 1]]]);
                }
            }
        } else if let Some(rest) = tr.strip_prefix("o ").or_else(|| tr.strip_prefix("g ")) {
            let name = rest.trim().to_string();
            if !name.is_empty() && !objects.contains(&name) && objects.len() < 32 {
                objects.push(name);
            }
        }
    }

    if verts.is_empty() && tris.is_empty() {
        return None;
    }

    let v_count = verts.len();
    let raw_pts = if tris.is_empty() { verts } else { Vec::new() };
    let (bmin, bmax, norm_tris, _, norm_pts) = normalize_geometry(tris, Vec::new(), raw_pts);

    Some(CadPreviewData {
        format_label: "Wavefront OBJ".into(),
        is_2d_drawing: false,
        vertex_count: v_count,
        face_count,
        edge_or_entity_count: face_count * 3,
        object_or_layer_count: objects.len().max(1),
        bounds_min: bmin,
        bounds_max: bmax,
        layers_or_objects: objects,
        details: vec![("Format".into(), "Wavefront 3D OBJ".into())],
        triangles: norm_tris,
        segments: Vec::new(),
        points: norm_pts,
    })
}

// ── Stanford PLY & OFF ───────────────────────────────────────────────────────

pub fn parse_ply(bytes: &[u8]) -> Option<CadPreviewData> {
    let text_prefix = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
    if !text_prefix.trim_start().starts_with("ply") {
        return None;
    }
    let mut is_ascii = false;
    let mut v_target = 0usize;
    let mut f_target = 0usize;
    let mut hdr_end = None;

    for (pos, line) in split_lines_with_offsets(bytes) {
        let tr = line.trim();
        if tr.starts_with("format ascii") {
            is_ascii = true;
        } else if let Some(rest) = tr.strip_prefix("element vertex ") {
            v_target = rest.trim().parse().unwrap_or(0);
        } else if let Some(rest) = tr.strip_prefix("element face ") {
            f_target = rest.trim().parse().unwrap_or(0);
        } else if tr == "end_header" {
            hdr_end = Some(pos);
            break;
        }
    }

    if !is_ascii {
        return Some(CadPreviewData {
            format_label: "Stanford PLY (Binary)".into(),
            is_2d_drawing: false,
            vertex_count: v_target,
            face_count: f_target,
            edge_or_entity_count: f_target * 3,
            object_or_layer_count: 1,
            bounds_min: [0.0; 3],
            bounds_max: [0.0; 3],
            layers_or_objects: Vec::new(),
            details: vec![("Kodlama".into(), "Binary PLY".into())],
            triangles: Vec::new(),
            segments: Vec::new(),
            points: Vec::new(),
        });
    }

    let body = &bytes[hdr_end? ..];
    let reader = Cursor::new(body);
    let mut verts = Vec::with_capacity(v_target.min(200_000));
    let mut tris = Vec::new();
    let mut lines_iter = reader.lines().flatten();

    for _ in 0..v_target {
        let Some(line) = lines_iter.next() else { break };
        let mut nums = line.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
        if let (Some(x), Some(y), Some(z)) = (nums.next(), nums.next(), nums.next()) {
            verts.push([x, y, z]);
        }
    }
    for _ in 0..f_target {
        let Some(line) = lines_iter.next() else { break };
        let mut nums = line.split_whitespace().filter_map(|s| s.parse::<usize>().ok());
        let Some(n) = nums.next() else { continue };
        let idxs: Vec<usize> = nums.take(n).collect();
        if idxs.len() >= 3 && idxs.iter().all(|&i| i < verts.len()) {
            for k in 1..(idxs.len() - 1) {
                tris.push([verts[idxs[0]], verts[idxs[k]], verts[idxs[k + 1]]]);
            }
        }
    }

    let raw_pts = if tris.is_empty() { verts } else { Vec::new() };
    let (bmin, bmax, norm_tris, _, norm_pts) = normalize_geometry(tris, Vec::new(), raw_pts);

    Some(CadPreviewData {
        format_label: "Stanford PLY (ASCII)".into(),
        is_2d_drawing: false,
        vertex_count: v_target,
        face_count: f_target,
        edge_or_entity_count: f_target * 3,
        object_or_layer_count: 1,
        bounds_min: bmin,
        bounds_max: bmax,
        layers_or_objects: Vec::new(),
        details: vec![("Kodlama".into(), "ASCII PLY".into())],
        triangles: norm_tris,
        segments: Vec::new(),
        points: norm_pts,
    })
}

fn split_lines_with_offsets(bytes: &[u8]) -> Vec<(usize, String)> {
    let mut res = Vec::new();
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            res.push((i + 1, String::from_utf8_lossy(&bytes[start..i]).to_string()));
            start = i + 1;
            if res.len() > 200 {
                break;
            }
        }
    }
    res
}

pub fn parse_off(bytes: &[u8]) -> Option<CadPreviewData> {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty());

    let first = lines.next()?;
    let counts_line = if first.starts_with("OFF") {
        let rest = first.trim_start_matches("OFF").trim();
        if rest.is_empty() { lines.next()? } else { rest }
    } else {
        return None;
    };

    let mut cnt_iter = counts_line.split_whitespace().filter_map(|s| s.parse::<usize>().ok());
    let (v_cnt, f_cnt) = (cnt_iter.next()?, cnt_iter.next()?);

    let mut verts = Vec::with_capacity(v_cnt.min(100_000));
    for _ in 0..v_cnt {
        let Some(l) = lines.next() else { break };
        let mut nums = l.split_whitespace().filter_map(|s| s.parse::<f32>().ok());
        if let (Some(x), Some(y), Some(z)) = (nums.next(), nums.next(), nums.next()) {
            verts.push([x, y, z]);
        }
    }

    let mut tris = Vec::new();
    for _ in 0..f_cnt {
        let Some(l) = lines.next() else { break };
        let mut nums = l.split_whitespace().filter_map(|s| s.parse::<usize>().ok());
        let Some(n) = nums.next() else { continue };
        let idxs: Vec<usize> = nums.take(n).collect();
        if idxs.len() >= 3 && idxs.iter().all(|&i| i < verts.len()) {
            for k in 1..(idxs.len() - 1) {
                tris.push([verts[idxs[0]], verts[idxs[k]], verts[idxs[k + 1]]]);
            }
        }
    }

    let (bmin, bmax, norm_tris, _, _) = normalize_geometry(tris, Vec::new(), Vec::new());
    Some(CadPreviewData {
        format_label: "Geomview OFF Mesh".into(),
        is_2d_drawing: false,
        vertex_count: v_cnt,
        face_count: f_cnt,
        edge_or_entity_count: f_cnt * 3,
        object_or_layer_count: 1,
        bounds_min: bmin,
        bounds_max: bmax,
        layers_or_objects: Vec::new(),
        details: vec![],
        triangles: norm_tris,
        segments: Vec::new(),
        points: Vec::new(),
    })
}

// ── glTF / GLB 2.0 ───────────────────────────────────────────────────────────

pub fn parse_glb_or_gltf(bytes: &[u8], is_glb: bool) -> Option<CadPreviewData> {
    let (json_val, bin_slice): (serde_json::Value, Option<&[u8]>) = if is_glb {
        if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
            return None;
        }
        let mut offset = 12usize;
        let mut json_chunk: Option<&[u8]> = None;
        let mut bin_chunk: Option<&[u8]> = None;
        while offset + 8 <= bytes.len() {
            let chunk_len = u32::from_le_bytes(bytes[offset..offset + 4].try_into().ok()?) as usize;
            let chunk_type = &bytes[offset + 4..offset + 8];
            let data_start = offset + 8;
            let data_end = (data_start + chunk_len).min(bytes.len());
            if chunk_type == b"JSON" && json_chunk.is_none() {
                json_chunk = Some(&bytes[data_start..data_end]);
            } else if chunk_type == b"BIN\0" && bin_chunk.is_none() {
                bin_chunk = Some(&bytes[data_start..data_end]);
            }
            offset = data_end;
        }
        let jbytes = json_chunk?;
        (serde_json::from_slice(jbytes).ok()?, bin_chunk)
    } else {
        (serde_json::from_slice(bytes).ok()?, None)
    };

    let meshes = json_val.get("meshes").and_then(|v| v.as_array());
    let accessors = json_val.get("accessors").and_then(|v| v.as_array());
    let buffer_views = json_val.get("bufferViews").and_then(|v| v.as_array());
    let nodes = json_val.get("nodes").and_then(|v| v.as_array());

    let mesh_names: Vec<String> = meshes
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
                .take(24)
                .collect()
        })
        .unwrap_or_default();

    let mut total_verts = 0usize;
    let mut total_faces = 0usize;
    let mut tris: Vec<[[f32; 3]; 3]> = Vec::new();
    let mut fallback_segs: Vec<([f32; 3], [f32; 3], [u8; 3])> = Vec::new();
    let mut pts_out: Vec<[f32; 3]> = Vec::new();

    // Node dünya dönüşümlerini hesapla (çok parçalı GLB/glTF modellerin merkezde üst üste binmesini önler)
    let mut mesh_instances: Vec<(usize, [f32; 16])> = Vec::new();
    if let Some(node_arr) = nodes {
        let mut roots: Vec<usize> = Vec::new();
        if let Some(scenes) = json_val.get("scenes").and_then(|v| v.as_array()) {
            let def_scene = json_val.get("scene").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            if let Some(sc) = scenes.get(def_scene) {
                if let Some(rn) = sc.get("nodes").and_then(|v| v.as_array()) {
                    for v in rn {
                        if let Some(idx) = v.as_u64() {
                            roots.push(idx as usize);
                        }
                    }
                }
            }
        }
        if roots.is_empty() && !node_arr.is_empty() {
            let mut has_parent = vec![false; node_arr.len()];
            for n in node_arr {
                if let Some(ch) = n.get("children").and_then(|v| v.as_array()) {
                    for c in ch {
                        if let Some(ci) = c.as_u64() {
                            if (ci as usize) < has_parent.len() {
                                has_parent[ci as usize] = true;
                            }
                        }
                    }
                }
            }
            for (idx, hp) in has_parent.into_iter().enumerate() {
                if !hp {
                    roots.push(idx);
                }
            }
        }
        for r_idx in roots {
            collect_gltf_node_instances(node_arr, r_idx, mat4_identity(), &mut mesh_instances, 0);
        }
    }
    if mesh_instances.is_empty() {
        if let Some(mesh_arr) = meshes {
            for idx in 0..mesh_arr.len() {
                mesh_instances.push((idx, mat4_identity()));
            }
        }
    }

    if let Some(mesh_arr) = meshes {
        for (mesh_idx, world_mat) in mesh_instances {
            let Some(m) = mesh_arr.get(mesh_idx) else { continue };
            if let Some(prims) = m.get("primitives").and_then(|v| v.as_array()) {
                for prim in prims {
                    let mode = prim.get("mode").and_then(|v| v.as_u64()).unwrap_or(4);
                    let pos_idx = prim.get("attributes").and_then(|a| a.get("POSITION")).and_then(|v| v.as_u64()).map(|u| u as usize);
                    let idx_acc = prim.get("indices").and_then(|v| v.as_u64()).map(|u| u as usize);

                    if let (Some(pi), Some(accs)) = (pos_idx, accessors) {
                        if let Some(pos_acc) = accs.get(pi) {
                            let v_cnt = pos_acc.get("count").and_then(|c| c.as_u64()).unwrap_or(0) as usize;
                            total_verts += v_cnt;

                            let i_cnt = idx_acc
                                .and_then(|ii| accs.get(ii))
                                .and_then(|a| a.get("count"))
                                .and_then(|c| c.as_u64())
                                .unwrap_or(0) as usize;
                            let count_src = if i_cnt > 0 { i_cnt } else { v_cnt };
                            let face_est = match mode {
                                4 => count_src / 3,
                                5 | 6 => count_src.saturating_sub(2),
                                _ => 0,
                            };
                            total_faces += face_est;

                            // GLB binary buffer içinden VEC3 f32 pozisyonları ve gerçek primitive modunu oku
                            let mut extracted_mesh = false;
                            if let (Some(bin), Some(bvs)) = (bin_slice, buffer_views) {
                                if let Some(mut positions) = read_gltf_vec3_positions(pos_acc, bvs, bin) {
                                    for p in &mut positions {
                                        *p = mat4_transform_point(&world_mat, *p);
                                    }
                                    let seq: Vec<usize> = if let Some(ii) = idx_acc {
                                        if let Some(ind_acc) = accs.get(ii) {
                                            read_gltf_indices(ind_acc, bvs, bin).unwrap_or_default()
                                        } else {
                                            Vec::new()
                                        }
                                    } else {
                                        (0..positions.len()).collect()
                                    };

                                    if !seq.is_empty() {
                                        match mode {
                                            4 => {
                                                // TRIANGLES
                                                for ch in seq.chunks_exact(3) {
                                                    if ch[0] < positions.len() && ch[1] < positions.len() && ch[2] < positions.len() {
                                                        tris.push([positions[ch[0]], positions[ch[1]], positions[ch[2]]]);
                                                    }
                                                }
                                            }
                                            5 => {
                                                // TRIANGLE_STRIP
                                                for w_idx in 0..seq.len().saturating_sub(2) {
                                                    let (a, b, c) = if w_idx % 2 == 0 {
                                                        (seq[w_idx], seq[w_idx + 1], seq[w_idx + 2])
                                                    } else {
                                                        (seq[w_idx + 1], seq[w_idx], seq[w_idx + 2])
                                                    };
                                                    if a < positions.len() && b < positions.len() && c < positions.len() && a != b && b != c && a != c {
                                                        tris.push([positions[a], positions[b], positions[c]]);
                                                    }
                                                }
                                            }
                                            6 => {
                                                // TRIANGLE_FAN
                                                let a = seq[0];
                                                if a < positions.len() {
                                                    for i in 1..seq.len().saturating_sub(1) {
                                                        let (b, c) = (seq[i], seq[i + 1]);
                                                        if b < positions.len() && c < positions.len() {
                                                            tris.push([positions[a], positions[b], positions[c]]);
                                                        }
                                                    }
                                                }
                                            }
                                            1 => {
                                                // LINES
                                                for ch in seq.chunks_exact(2) {
                                                    if ch[0] < positions.len() && ch[1] < positions.len() {
                                                        fallback_segs.push((positions[ch[0]], positions[ch[1]], [137, 180, 250]));
                                                    }
                                                }
                                            }
                                            2 | 3 => {
                                                // LINE_LOOP / LINE_STRIP
                                                for w in seq.windows(2) {
                                                    if w[0] < positions.len() && w[1] < positions.len() {
                                                        fallback_segs.push((positions[w[0]], positions[w[1]], [137, 180, 250]));
                                                    }
                                                }
                                                if mode == 2 && seq.len() >= 3 {
                                                    let (last, first) = (seq[seq.len() - 1], seq[0]);
                                                    if last < positions.len() && first < positions.len() {
                                                        fallback_segs.push((positions[last], positions[first], [137, 180, 250]));
                                                    }
                                                }
                                            }
                                            0 => {
                                                // POINTS
                                                for idx in seq {
                                                    if idx < positions.len() {
                                                        pts_out.push(positions[idx]);
                                                    }
                                                }
                                            }
                                            _ => {}
                                        }
                                        extracted_mesh = true;
                                    }
                                }
                            }

                            // Binary yoksa accessor min/max sınır kutusunu tel kafes çiz
                            if !extracted_mesh {
                                if let (Some(min_a), Some(max_a)) = (
                                    pos_acc.get("min").and_then(|v| v.as_array()),
                                    pos_acc.get("max").and_then(|v| v.as_array()),
                                ) {
                                    if min_a.len() >= 3 && max_a.len() >= 3 {
                                        let lo = mat4_transform_point(&world_mat, [
                                            min_a[0].as_f64().unwrap_or(0.0) as f32,
                                            min_a[1].as_f64().unwrap_or(0.0) as f32,
                                            min_a[2].as_f64().unwrap_or(0.0) as f32,
                                        ]);
                                        let hi = mat4_transform_point(&world_mat, [
                                            max_a[0].as_f64().unwrap_or(0.0) as f32,
                                            max_a[1].as_f64().unwrap_or(0.0) as f32,
                                            max_a[2].as_f64().unwrap_or(0.0) as f32,
                                        ]);
                                        let real_lo = [lo[0].min(hi[0]), lo[1].min(hi[1]), lo[2].min(hi[2])];
                                        let real_hi = [lo[0].max(hi[0]), lo[1].max(hi[1]), lo[2].max(hi[2])];
                                        push_aabb_wireframe(&mut fallback_segs, real_lo, real_hi, [137, 180, 250]);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let generator = json_val
        .get("asset")
        .and_then(|a| a.get("generator"))
        .and_then(|g| g.as_str())
        .unwrap_or("")
        .to_string();
    let version = json_val
        .get("asset")
        .and_then(|a| a.get("version"))
        .and_then(|v| v.as_str())
        .unwrap_or("2.0")
        .to_string();

    let (bmin, bmax, norm_tris, norm_segs, norm_pts) = normalize_geometry(tris, fallback_segs, pts_out);
    let mut details = vec![("glTF Sürümü".into(), version)];
    if !generator.is_empty() {
        details.push(("Üretici".into(), generator));
    }
    if let Some(n_arr) = nodes {
        details.push(("Düğüm (Node)".into(), n_arr.len().to_string()));
    }

    Some(CadPreviewData {
        format_label: if is_glb { "glTF Binary (GLB)" } else { "glTF 3D Scene" }.into(),
        is_2d_drawing: false,
        vertex_count: total_verts,
        face_count: total_faces,
        edge_or_entity_count: total_faces * 3,
        object_or_layer_count: meshes.map(|m| m.len()).unwrap_or(1),
        bounds_min: bmin,
        bounds_max: bmax,
        layers_or_objects: mesh_names,
        details,
        triangles: norm_tris,
        segments: norm_segs,
        points: norm_pts,
    })
}

fn mat4_identity() -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0,
        0.0, 1.0, 0.0, 0.0,
        0.0, 0.0, 1.0, 0.0,
        0.0, 0.0, 0.0, 1.0,
    ]
}

fn mat4_mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for col in 0..4 {
        for row in 0..4 {
            out[col * 4 + row] =
                a[row] * b[col * 4]
                + a[4 + row] * b[col * 4 + 1]
                + a[8 + row] * b[col * 4 + 2]
                + a[12 + row] * b[col * 4 + 3];
        }
    }
    out
}

fn mat4_transform_point(m: &[f32; 16], p: [f32; 3]) -> [f32; 3] {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

fn mat4_from_gltf_node(node: &serde_json::Value) -> [f32; 16] {
    if let Some(m_arr) = node.get("matrix").and_then(|v| v.as_array()) {
        if m_arr.len() == 16 {
            let mut m = [0.0f32; 16];
            for i in 0..16 {
                m[i] = m_arr[i].as_f64().unwrap_or(0.0) as f32;
            }
            return m;
        }
    }
    let t = node.get("translation").and_then(|v| v.as_array()).map(|a| [
        a.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
    ]).unwrap_or([0.0, 0.0, 0.0]);
    let s = node.get("scale").and_then(|v| v.as_array()).map(|a| [
        a.first().and_then(|x| x.as_f64()).unwrap_or(1.0) as f32,
        a.get(1).and_then(|x| x.as_f64()).unwrap_or(1.0) as f32,
        a.get(2).and_then(|x| x.as_f64()).unwrap_or(1.0) as f32,
    ]).unwrap_or([1.0, 1.0, 1.0]);
    let q = node.get("rotation").and_then(|v| v.as_array()).map(|a| [
        a.first().and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        a.get(1).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        a.get(2).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
        a.get(3).and_then(|x| x.as_f64()).unwrap_or(1.0) as f32,
    ]).unwrap_or([0.0, 0.0, 0.0, 1.0]);

    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let xx = x * x;
    let yy = y * y;
    let zz = z * z;
    let xy = x * y;
    let xz = x * z;
    let yz = y * z;
    let wx = w * x;
    let wy = w * y;
    let wz = w * z;

    [
        (1.0 - 2.0 * (yy + zz)) * s[0],
        (2.0 * (xy + wz)) * s[0],
        (2.0 * (xz - wy)) * s[0],
        0.0,
        (2.0 * (xy - wz)) * s[1],
        (1.0 - 2.0 * (xx + zz)) * s[1],
        (2.0 * (yz + wx)) * s[1],
        0.0,
        (2.0 * (xz + wy)) * s[2],
        (2.0 * (yz - wx)) * s[2],
        (1.0 - 2.0 * (xx + yy)) * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

fn collect_gltf_node_instances(
    nodes: &[serde_json::Value],
    node_idx: usize,
    parent_mat: [f32; 16],
    out: &mut Vec<(usize, [f32; 16])>,
    depth: usize,
) {
    if depth > 48 {
        return;
    }
    let Some(node) = nodes.get(node_idx) else { return };
    let local = mat4_from_gltf_node(node);
    let world = mat4_mul(&parent_mat, &local);
    if let Some(m_idx) = node.get("mesh").and_then(|v| v.as_u64()) {
        out.push((m_idx as usize, world));
    }
    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
        for c in children {
            if let Some(ci) = c.as_u64() {
                collect_gltf_node_instances(nodes, ci as usize, world, out, depth + 1);
            }
        }
    }
}

fn read_gltf_vec3_positions(
    acc: &serde_json::Value,
    bvs: &[serde_json::Value],
    bin: &[u8],
) -> Option<Vec<[f32; 3]>> {
    if acc.get("type").and_then(|v| v.as_str()) != Some("VEC3")
        || acc.get("componentType").and_then(|v| v.as_u64()) != Some(5126)
    {
        return None;
    }
    let bv_idx = acc.get("bufferView").and_then(|v| v.as_u64())? as usize;
    let bv = bvs.get(bv_idx)?;
    if bv.get("buffer").and_then(|v| v.as_u64()).unwrap_or(0) != 0 {
        return None;
    }
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let stride = bv.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(12) as usize;
    if stride < 12 {
        return None;
    }
    let count = acc.get("count").and_then(|v| v.as_u64())? as usize;
    let base = bv_off + acc_off;
    let mut out = Vec::with_capacity(count.min(200_000));
    for i in 0..count {
        let off = base + i * stride;
        if off + 12 > bin.len() {
            break;
        }
        let x = f32::from_le_bytes(bin[off..off + 4].try_into().ok()?);
        let y = f32::from_le_bytes(bin[off + 4..off + 8].try_into().ok()?);
        let z = f32::from_le_bytes(bin[off + 8..off + 12].try_into().ok()?);
        out.push([x, y, z]);
    }
    Some(out)
}

fn read_gltf_indices(
    acc: &serde_json::Value,
    bvs: &[serde_json::Value],
    bin: &[u8],
) -> Option<Vec<usize>> {
    let comp = acc.get("componentType").and_then(|v| v.as_u64())?;
    let elem_sz = match comp {
        5121 => 1usize, // u8
        5123 => 2usize, // u16
        5125 => 4usize, // u32
        _ => return None,
    };
    let bv_idx = acc.get("bufferView").and_then(|v| v.as_u64())? as usize;
    let bv = bvs.get(bv_idx)?;
    if bv.get("buffer").and_then(|v| v.as_u64()).unwrap_or(0) != 0 {
        return None;
    }
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let stride = bv.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(elem_sz as u64) as usize;
    let count = acc.get("count").and_then(|v| v.as_u64())? as usize;
    let base = bv_off + acc_off;
    let mut out = Vec::with_capacity(count.min(600_000));
    for i in 0..count {
        let off = base + i * stride;
        if off + elem_sz > bin.len() {
            break;
        }
        let val = match comp {
            5121 => bin[off] as usize,
            5123 => u16::from_le_bytes(bin[off..off + 2].try_into().ok()?) as usize,
            5125 => u32::from_le_bytes(bin[off..off + 4].try_into().ok()?) as usize,
            _ => unreachable!(),
        };
        out.push(val);
    }
    Some(out)
}

fn push_aabb_wireframe(
    segs: &mut Vec<([f32; 3], [f32; 3], [u8; 3])>,
    lo: [f32; 3],
    hi: [f32; 3],
    col: [u8; 3],
) {
    let c = [
        [lo[0], lo[1], lo[2]],
        [hi[0], lo[1], lo[2]],
        [hi[0], hi[1], lo[2]],
        [lo[0], hi[1], lo[2]],
        [lo[0], lo[1], hi[2]],
        [hi[0], lo[1], hi[2]],
        [hi[0], hi[1], hi[2]],
        [lo[0], hi[1], hi[2]],
    ];
    let edges = [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    for (a, b) in edges {
        segs.push((c[a], c[b], col));
    }
}

// ── AutoCAD DXF (2D & 3D Vektör Çizim) ───────────────────────────────────────

fn aci_color_to_rgb(aci: i32) -> [u8; 3] {
    match aci.abs() {
        1 => [243, 139, 168], // Red
        2 => [249, 226, 175], // Yellow
        3 => [166, 227, 161], // Green
        4 => [137, 220, 235], // Cyan
        5 => [137, 180, 250], // Blue
        6 => [203, 166, 247], // Magenta
        8 | 9 => [166, 173, 200],
        30..=39 => [250, 179, 135], // Orange
        _ => [205, 214, 244],       // Default bright drafting line
    }
}

pub fn parse_dxf(bytes: &[u8]) -> Option<CadPreviewData> {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.lines();

    let mut section = String::new();
    let mut acad_ver = String::new();
    let mut insunits = 0i32;
    let mut header_var = String::new();

    let mut layer_colors: HashMap<String, [u8; 3]> = HashMap::new();
    let mut cur_layer_name = String::new();

    let mut segs: Vec<([f32; 3], [f32; 3], [u8; 3])> = Vec::new();
    let mut tris: Vec<[[f32; 3]; 3]> = Vec::new();
    let mut pts: Vec<[f32; 3]> = Vec::new();
    let mut entity_count = 0usize;

    // Entity akümülasyon durumu
    #[derive(Default)]
    struct DxfEnt {
        kind: String,
        layer: String,
        aci: Option<i32>,
        x1: f32, y1: f32, z1: f32,
        x2: f32, y2: f32, z2: f32,
        x3: f32, y3: f32, z3: f32,
        x4: f32, y4: f32, z4: f32,
        r: f32,
        a1: f32,
        a2: f32,
        flags: i32,
        verts: Vec<[f32; 3]>,
        cur_vx: Option<f32>,
        cur_vy: Option<f32>,
        in_polyline: bool,
    }

    let mut ent = DxfEnt::default();

    let flush_ent = |e: &mut DxfEnt,
                     layer_colors: &HashMap<String, [u8; 3]>,
                     segs: &mut Vec<([f32; 3], [f32; 3], [u8; 3])>,
                     tris: &mut Vec<[[f32; 3]; 3]>,
                     pts: &mut Vec<[f32; 3]>,
                     entity_count: &mut usize| {
        if e.kind.is_empty() {
            return;
        }
        let col = e
            .aci
            .filter(|&c| c > 0 && c != 256)
            .map(aci_color_to_rgb)
            .or_else(|| layer_colors.get(&e.layer).copied())
            .unwrap_or([180, 210, 255]);

        match e.kind.as_str() {
            "LINE" => {
                *entity_count += 1;
                segs.push(([e.x1, e.y1, e.z1], [e.x2, e.y2, e.z2], col));
            }
            "LWPOLYLINE" | "SPLINE" => {
                if let (Some(x), Some(y)) = (e.cur_vx.take(), e.cur_vy.take()) {
                    e.verts.push([x, y, e.z1]);
                }
                if e.verts.len() >= 2 {
                    *entity_count += 1;
                    for w in e.verts.windows(2) {
                        segs.push((w[0], w[1], col));
                    }
                    if (e.flags & 1) != 0 && e.verts.len() >= 3 {
                        segs.push((*e.verts.last().unwrap(), e.verts[0], col));
                    }
                }
            }
            "CIRCLE" if e.r > 0.0 => {
                *entity_count += 1;
                let n = 32;
                let mut prev = [e.x1 + e.r, e.y1, e.z1];
                for i in 1..=n {
                    let ang = (i as f32 / n as f32) * std::f32::consts::TAU;
                    let cur = [e.x1 + e.r * ang.cos(), e.y1 + e.r * ang.sin(), e.z1];
                    segs.push((prev, cur, col));
                    prev = cur;
                }
            }
            "ARC" if e.r > 0.0 => {
                *entity_count += 1;
                let mut start = e.a1.to_radians();
                let mut end = e.a2.to_radians();
                if end <= start {
                    end += std::f32::consts::TAU;
                }
                let steps = 20;
                let mut prev = [e.x1 + e.r * start.cos(), e.y1 + e.r * start.sin(), e.z1];
                for i in 1..=steps {
                    let t = i as f32 / steps as f32;
                    let ang = start + (end - start) * t;
                    let cur = [e.x1 + e.r * ang.cos(), e.y1 + e.r * ang.sin(), e.z1];
                    segs.push((prev, cur, col));
                    prev = cur;
                }
                start = start;
                let _ = start;
            }
            "ELLIPSE" => {
                *entity_count += 1;
                let ratio = if e.r > 0.0 { e.r } else { 0.5 };
                let rx = e.x2;
                let ry = e.y2;
                let px = -ry * ratio;
                let py = rx * ratio;
                let a_start = e.a1;
                let a_end = if e.a2 > e.a1 { e.a2 } else { std::f32::consts::TAU };
                let steps = 28;
                let mut prev = [
                    e.x1 + rx * a_start.cos() + px * a_start.sin(),
                    e.y1 + ry * a_start.cos() + py * a_start.sin(),
                    e.z1,
                ];
                for i in 1..=steps {
                    let t = i as f32 / steps as f32;
                    let ang = a_start + (a_end - a_start) * t;
                    let cur = [
                        e.x1 + rx * ang.cos() + px * ang.sin(),
                        e.y1 + ry * ang.cos() + py * ang.sin(),
                        e.z1,
                    ];
                    segs.push((prev, cur, col));
                    prev = cur;
                }
            }
            "3DFACE" => {
                *entity_count += 1;
                let p1 = [e.x1, e.y1, e.z1];
                let p2 = [e.x2, e.y2, e.z2];
                let p3 = [e.x3, e.y3, e.z3];
                let p4 = [e.x4, e.y4, e.z4];
                segs.push((p1, p2, col));
                segs.push((p2, p3, col));
                tris.push([p1, p2, p3]);
                if p4 != p3 {
                    segs.push((p3, p4, col));
                    segs.push((p4, p1, col));
                    tris.push([p1, p3, p4]);
                } else {
                    segs.push((p3, p1, col));
                }
            }
            "POINT" => {
                *entity_count += 1;
                pts.push([e.x1, e.y1, e.z1]);
            }
            _ => {}
        }
        *e = DxfEnt::default();
    };

    let mut poly_verts: Vec<[f32; 3]> = Vec::new();
    let mut poly_closed = false;
    let mut poly_col = [180u8, 210, 255];
    let mut in_poly_seq = false;

    loop {
        let Some(code_line) = lines.next() else { break };
        let Some(val_line) = lines.next() else { break };
        let Ok(code) = code_line.trim().parse::<i32>() else { continue };
        let val = val_line.trim();

        if code == 0 && val == "SECTION" {
            if let (Some(c2), Some(v2)) = (lines.next(), lines.next()) {
                if c2.trim() == "2" {
                    section = v2.trim().to_uppercase();
                }
            }
            continue;
        }
        if code == 0 && val == "ENDSEC" {
            flush_ent(&mut ent, &layer_colors, &mut segs, &mut tris, &mut pts, &mut entity_count);
            section.clear();
            continue;
        }

        match section.as_str() {
            "HEADER" => {
                if code == 9 {
                    header_var = val.to_string();
                } else if header_var == "$ACADVER" && code == 1 {
                    acad_ver = val.to_string();
                } else if header_var == "$INSUNITS" && (code == 70 || code == 90) {
                    insunits = val.parse().unwrap_or(0);
                }
            }
            "TABLES" => {
                if code == 2 && !val.is_empty() {
                    cur_layer_name = val.to_string();
                } else if code == 62 && !cur_layer_name.is_empty() {
                    if let Ok(aci) = val.parse::<i32>() {
                        layer_colors.insert(cur_layer_name.clone(), aci_color_to_rgb(aci));
                    }
                }
            }
            "ENTITIES" => {
                if code == 0 {
                    if in_poly_seq {
                        if val == "VERTEX" {
                            ent = DxfEnt { kind: "VERTEX".into(), ..Default::default() };
                            continue;
                        } else if val == "SEQEND" {
                            if poly_verts.len() >= 2 {
                                entity_count += 1;
                                for w in poly_verts.windows(2) {
                                    segs.push((w[0], w[1], poly_col));
                                }
                                if poly_closed && poly_verts.len() >= 3 {
                                    segs.push((*poly_verts.last().unwrap(), poly_verts[0], poly_col));
                                }
                            }
                            poly_verts.clear();
                            in_poly_seq = false;
                            ent = DxfEnt::default();
                            continue;
                        }
                    }

                    flush_ent(&mut ent, &layer_colors, &mut segs, &mut tris, &mut pts, &mut entity_count);
                    if val == "POLYLINE" {
                        in_poly_seq = true;
                        poly_verts.clear();
                        poly_closed = false;
                        poly_col = [180, 210, 255];
                        ent.kind = "POLYLINE".into();
                        ent.in_polyline = true;
                    } else {
                        ent.kind = val.to_string();
                    }
                } else {
                    if ent.kind == "VERTEX" {
                        match code {
                            10 => ent.x1 = val.parse().unwrap_or(0.0),
                            20 => ent.y1 = val.parse().unwrap_or(0.0),
                            30 => ent.z1 = val.parse().unwrap_or(0.0),
                            _ => {}
                        }
                        // VERTEX koordinatı geldikçe poly_verts güncellenir (z en son gelirse üstüne yazar)
                        if code == 10 {
                            poly_verts.push([ent.x1, 0.0, 0.0]);
                        } else if code == 20 {
                            if let Some(last) = poly_verts.last_mut() {
                                last[1] = ent.y1;
                            }
                        } else if code == 30 {
                            if let Some(last) = poly_verts.last_mut() {
                                last[2] = ent.z1;
                            }
                        }
                        continue;
                    }
                    if ent.in_polyline {
                        match code {
                            70 => poly_closed = (val.parse::<i32>().unwrap_or(0) & 1) != 0,
                            8 => {
                                if let Some(&col) = layer_colors.get(val) {
                                    poly_col = col;
                                }
                            }
                            62 => {
                                if let Ok(c) = val.parse::<i32>() {
                                    if c > 0 && c != 256 {
                                        poly_col = aci_color_to_rgb(c);
                                    }
                                }
                            }
                            _ => {}
                        }
                        continue;
                    }
                    match code {
                        8 => ent.layer = val.to_string(),
                        62 => ent.aci = val.parse::<i32>().ok(),
                        70 => ent.flags = val.parse().unwrap_or(0),
                        10 => {
                            let x: f32 = val.parse().unwrap_or(0.0);
                            if ent.kind == "LWPOLYLINE" || ent.kind == "SPLINE" {
                                if let (Some(px), Some(py)) = (ent.cur_vx.take(), ent.cur_vy.take()) {
                                    ent.verts.push([px, py, ent.z1]);
                                }
                                ent.cur_vx = Some(x);
                            } else {
                                ent.x1 = x;
                            }
                        }
                        20 => {
                            let y: f32 = val.parse().unwrap_or(0.0);
                            if ent.kind == "LWPOLYLINE" || ent.kind == "SPLINE" {
                                ent.cur_vy = Some(y);
                            } else {
                                ent.y1 = y;
                            }
                        }
                        30 => ent.z1 = val.parse().unwrap_or(0.0),
                        11 => ent.x2 = val.parse().unwrap_or(0.0),
                        21 => ent.y2 = val.parse().unwrap_or(0.0),
                        31 => ent.z2 = val.parse().unwrap_or(0.0),
                        12 => ent.x3 = val.parse().unwrap_or(0.0),
                        22 => ent.y3 = val.parse().unwrap_or(0.0),
                        32 => ent.z3 = val.parse().unwrap_or(0.0),
                        13 => ent.x4 = val.parse().unwrap_or(0.0),
                        23 => ent.y4 = val.parse().unwrap_or(0.0),
                        33 => ent.z4 = val.parse().unwrap_or(0.0),
                        40 => ent.r = val.parse().unwrap_or(0.0),
                        41 if ent.kind == "ELLIPSE" => ent.a1 = val.parse().unwrap_or(0.0),
                        42 if ent.kind == "ELLIPSE" => ent.a2 = val.parse().unwrap_or(std::f32::consts::TAU),
                        50 => ent.a1 = val.parse().unwrap_or(0.0),
                        51 => ent.a2 = val.parse().unwrap_or(360.0),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    if segs.is_empty() && tris.is_empty() && pts.is_empty() {
        return None;
    }

    let total_tris = tris.len();
    let total_segs = segs.len();
    let (bmin, bmax, norm_tris, norm_segs, norm_pts) = normalize_geometry(tris, segs, pts);
    let z_span = (bmax[2] - bmin[2]).abs();
    let is_2d = z_span < 1e-4 && norm_tris.is_empty();

    let mut details = Vec::new();
    if !acad_ver.is_empty() {
        details.push(("AutoCAD Sürüm".into(), acad_ver));
    }
    let unit_str = match insunits {
        1 => "İnç (in)",
        2 => "Feet (ft)",
        4 => "Milimetre (mm)",
        5 => "Santimetre (cm)",
        6 => "Metre (m)",
        _ => "Birim Yok / Özel",
    };
    details.push(("Ölçü Birimi".into(), unit_str.into()));

    let mut layer_names: Vec<String> = layer_colors.keys().cloned().take(20).collect();
    layer_names.sort();

    Some(CadPreviewData {
        format_label: if is_2d { "AutoCAD DXF (2D CAD)".into() } else { "AutoCAD DXF (3D CAD)".into() },
        is_2d_drawing: is_2d,
        vertex_count: total_segs * 2 + norm_pts.len(),
        face_count: total_tris,
        edge_or_entity_count: entity_count.max(total_segs),
        object_or_layer_count: layer_colors.len().max(1),
        bounds_min: bmin,
        bounds_max: bmax,
        layers_or_objects: layer_names,
        details,
        triangles: norm_tris,
        segments: norm_segs,
        points: norm_pts,
    })
}

// ── STEP (.step / .stp) & IGES (.iges / .igs) ────────────────────────────────

pub fn parse_step(bytes: &[u8]) -> Option<CadPreviewData> {
    let text = String::from_utf8_lossy(bytes);
    if !text.contains("ISO-10303-21") && !text.contains("CARTESIAN_POINT") {
        return None;
    }
    let mut schema = String::new();
    let mut product_names = Vec::new();
    let mut pts = Vec::new();
    let mut solid_cnt = 0usize;
    let mut face_cnt = 0usize;
    let mut entity_cnt = 0usize;

    for line in text.lines() {
        let tr = line.trim();
        if tr.starts_with('#') {
            entity_cnt += 1;
        }
        if tr.contains("FILE_SCHEMA") {
            if let Some(q1) = tr.find('\'') {
                if let Some(q2) = tr[q1 + 1..].find('\'') {
                    schema = tr[q1 + 1..q1 + 1 + q2].to_string();
                }
            }
        } else if tr.contains("PRODUCT(") && product_names.len() < 16 {
            if let Some(q1) = tr.find('\'') {
                if let Some(q2) = tr[q1 + 1..].find('\'') {
                    let pname = tr[q1 + 1..q1 + 1 + q2].trim().to_string();
                    if !pname.is_empty() && !product_names.contains(&pname) {
                        product_names.push(pname);
                    }
                }
            }
        }
        if tr.contains("MANIFOLD_SOLID_BREP") {
            solid_cnt += 1;
        }
        if tr.contains("ADVANCED_FACE") {
            face_cnt += 1;
        }
        if let Some(pos) = tr.find("CARTESIAN_POINT") {
            if let Some(open_p) = tr[pos..].find(",(") {
                let sub = &tr[pos + open_p + 2..];
                if let Some(close_p) = sub.find(')') {
                    let coords: Vec<f32> = sub[..close_p]
                        .split(',')
                        .filter_map(|s| s.trim().parse::<f32>().ok())
                        .collect();
                    if coords.len() >= 3 {
                        pts.push([coords[0], coords[1], coords[2]]);
                    }
                }
            }
        }
    }

    let raw_pt_cnt = pts.len();
    let (bmin, bmax, _, _, norm_pts) = normalize_geometry(Vec::new(), Vec::new(), pts);

    let mut details = vec![("Standart".into(), "ISO-10303-21 STEP".into())];
    if !schema.is_empty() {
        details.push(("Şema".into(), schema));
    }
    if solid_cnt > 0 {
        details.push(("Katı Gövde (BREP)".into(), solid_cnt.to_string()));
    }
    Some(CadPreviewData {
        format_label: "STEP CAD Modeli".into(),
        is_2d_drawing: false,
        vertex_count: raw_pt_cnt,
        face_count: face_cnt,
        edge_or_entity_count: entity_cnt,
        object_or_layer_count: product_names.len().max(solid_cnt).max(1),
        bounds_min: bmin,
        bounds_max: bmax,
        layers_or_objects: product_names,
        details,
        triangles: Vec::new(),
        segments: Vec::new(),
        points: norm_pts,
    })
}

pub fn parse_iges(bytes: &[u8]) -> Option<CadPreviewData> {
    let text = String::from_utf8_lossy(bytes);
    let mut segs = Vec::new();
    let mut pts = Vec::new();
    let mut entity_cnt = 0usize;

    for line in text.lines() {
        if line.len() >= 73 && matches!(line.as_bytes().get(72), Some(b'D')) {
            entity_cnt += 1;
        } else if line.len() >= 73 && matches!(line.as_bytes().get(72), Some(b'P')) {
            let body = line[..64.min(line.len())].trim();
            if body.starts_with("110,") {
                let nums: Vec<f32> = body
                    .split(',')
                    .skip(1)
                    .filter_map(|s| s.trim().trim_end_matches(';').parse::<f32>().ok())
                    .collect();
                if nums.len() >= 6 {
                    segs.push(([nums[0], nums[1], nums[2]], [nums[3], nums[4], nums[5]], [137, 220, 235]));
                }
            } else if body.starts_with("116,") {
                let nums: Vec<f32> = body
                    .split(',')
                    .skip(1)
                    .filter_map(|s| s.trim().trim_end_matches(';').parse::<f32>().ok())
                    .collect();
                if nums.len() >= 3 {
                    pts.push([nums[0], nums[1], nums[2]]);
                }
            }
        }
    }

    if entity_cnt == 0 && segs.is_empty() && pts.is_empty() {
        return None;
    }

    let (bmin, bmax, _, norm_segs, norm_pts) = normalize_geometry(Vec::new(), segs, pts);
    Some(CadPreviewData {
        format_label: "IGES CAD Dosyası".into(),
        is_2d_drawing: false,
        vertex_count: norm_pts.len() + norm_segs.len() * 2,
        face_count: 0,
        edge_or_entity_count: (entity_cnt / 2).max(norm_segs.len()),
        object_or_layer_count: 1,
        bounds_min: bmin,
        bounds_max: bmax,
        layers_or_objects: Vec::new(),
        details: vec![("Standart".into(), "IGES (ANSI Y14.26M)".into())],
        triangles: Vec::new(),
        segments: norm_segs,
        points: norm_pts,
    })
}

// ── 3MF (ZIP: Thumbnail + 3D/3dmodel.model XML) ───────────────────────────────

fn parse_3mf(path: &str) -> Option<(CadPreviewData, Option<(Vec<u8>, u32, u32)>)> {
    let thumb = extract_zip_png(path, &["Metadata/thumbnail.png", "Metadata/Thumbnail.png"]);
    let model_out = Command::new("unzip")
        .args(["-p", path, "3D/3dmodel.model"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success() && !o.stdout.is_empty())?;

    let xml = String::from_utf8_lossy(&model_out.stdout);
    let mut verts: Vec<[f32; 3]> = Vec::new();
    let mut tris: Vec<[[f32; 3]; 3]> = Vec::new();
    let mut objects = Vec::new();

    for line in xml.lines() {
        let tr = line.trim();
        if tr.contains("<object") {
            if let Some(n) = extract_xml_attr(tr, "name") {
                if !n.is_empty() && objects.len() < 16 {
                    objects.push(n);
                }
            }
        } else if tr.contains("<vertex ") {
            if let (Some(x), Some(y), Some(z)) = (
                extract_xml_attr(tr, "x").and_then(|v| v.parse::<f32>().ok()),
                extract_xml_attr(tr, "y").and_then(|v| v.parse::<f32>().ok()),
                extract_xml_attr(tr, "z").and_then(|v| v.parse::<f32>().ok()),
            ) {
                verts.push([x, y, z]);
            }
        } else if tr.contains("<triangle ") {
            if let (Some(v1), Some(v2), Some(v3)) = (
                extract_xml_attr(tr, "v1").and_then(|v| v.parse::<usize>().ok()),
                extract_xml_attr(tr, "v2").and_then(|v| v.parse::<usize>().ok()),
                extract_xml_attr(tr, "v3").and_then(|v| v.parse::<usize>().ok()),
            ) {
                if v1 < verts.len() && v2 < verts.len() && v3 < verts.len() {
                    tris.push([verts[v1], verts[v2], verts[v3]]);
                }
            }
        }
    }

    let v_cnt = verts.len();
    let f_cnt = tris.len();
    let (bmin, bmax, norm_tris, _, _) = normalize_geometry(tris, Vec::new(), Vec::new());

    Some((
        CadPreviewData {
            format_label: "3MF 3D Baskı Modeli".into(),
            is_2d_drawing: false,
            vertex_count: v_cnt,
            face_count: f_cnt,
            edge_or_entity_count: f_cnt * 3,
            object_or_layer_count: objects.len().max(1),
            bounds_min: bmin,
            bounds_max: bmax,
            layers_or_objects: objects,
            details: vec![("Format".into(), "3D Manufacturing Format".into())],
            triangles: norm_tris,
            segments: Vec::new(),
            points: Vec::new(),
        },
        thumb,
    ))
}

fn parse_fcstd(path: &str) -> Option<(CadPreviewData, Option<(Vec<u8>, u32, u32)>)> {
    let thumb = extract_zip_png(path, &["thumbnails/Thumbnail.png"]);
    let doc_out = Command::new("unzip")
        .args(["-p", path, "Document.xml"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success() && !o.stdout.is_empty());

    let mut objs = Vec::new();
    let mut fc_ver = String::new();
    if let Some(out) = doc_out {
        let xml = String::from_utf8_lossy(&out.stdout);
        for line in xml.lines() {
            let tr = line.trim();
            if fc_ver.is_empty() && tr.contains("<Document ") {
                if let Some(v) = extract_xml_attr(tr, "ProgramVersion") {
                    fc_ver = v;
                }
            }
            if tr.contains("<Object ") {
                if let Some(n) = extract_xml_attr(tr, "name") {
                    if !n.is_empty() && objs.len() < 24 {
                        objs.push(n);
                    }
                }
            }
        }
    }
    let mut details = vec![("Uygulama".into(), "FreeCAD".into())];
    if !fc_ver.is_empty() {
        details.push(("Sürüm".into(), fc_ver));
    }
    Some((
        CadPreviewData {
            format_label: "FreeCAD Projesi (.FCStd)".into(),
            is_2d_drawing: false,
            vertex_count: 0,
            face_count: 0,
            edge_or_entity_count: objs.len(),
            object_or_layer_count: objs.len().max(1),
            bounds_min: [0.0; 3],
            bounds_max: [0.0; 3],
            layers_or_objects: objs,
            details,
            triangles: Vec::new(),
            segments: Vec::new(),
            points: Vec::new(),
        },
        thumb,
    ))
}

fn extract_zip_png(zip_path: &str, entries: &[&str]) -> Option<(Vec<u8>, u32, u32)> {
    for entry in entries {
        let out = Command::new("unzip")
            .args(["-p", zip_path, entry])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if out.status.success() && !out.stdout.is_empty() {
            if let Ok(img) = image::load_from_memory(&out.stdout) {
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                return Some((rgba.into_raw(), w, h));
            }
        }
    }
    None
}

fn extract_xml_attr(line: &str, key: &str) -> Option<String> {
    let pat = format!("{}=\"", key);
    let idx = line.find(&pat)?;
    let rest = &line[idx + pat.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

// ── Blender (.blend) ─────────────────────────────────────────────────────────

pub fn parse_blend(path: &str) -> Option<(CadPreviewData, Option<(Vec<u8>, u32, u32)>)> {
    let raw_bytes = read_bounded_bytes(path, 2 * 1024 * 1024)?;
    let mut header_bytes = raw_bytes.clone();

    // Zstd veya Gzip sıkıştırılmış .blend ise ilk 2 MB'ı aç
    if raw_bytes.len() >= 4 && raw_bytes[0..4] == [0x28, 0xB5, 0x2F, 0xFD] {
        if let Ok(mut child) = Command::new("zstdcat")
            .arg(path)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdout) = child.stdout.take() {
                let mut buf = vec![0u8; 1024 * 1024];
                let n = stdout.read(&mut buf).unwrap_or(0);
                buf.truncate(n);
                let _ = child.kill();
                let _ = child.wait();
                if buf.starts_with(b"BLENDER") {
                    header_bytes = buf;
                }
            }
        }
    } else if raw_bytes.len() >= 2 && raw_bytes[0..2] == [0x1F, 0x8B] {
        if let Ok(mut child) = Command::new("gzip")
            .args(["-dc", path])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdout) = child.stdout.take() {
                let mut buf = vec![0u8; 1024 * 1024];
                let n = stdout.read(&mut buf).unwrap_or(0);
                buf.truncate(n);
                let _ = child.kill();
                let _ = child.wait();
                if buf.starts_with(b"BLENDER") {
                    header_bytes = buf;
                }
            }
        }
    }

    let mut blend_ver = String::from("Bilinmiyor");
    let mut ptr_bits = "64-bit";
    let mut thumb_rgba: Option<(Vec<u8>, u32, u32)> = None;

    if header_bytes.len() >= 12 && header_bytes.starts_with(b"BLENDER") {
        let ptr_sz = if header_bytes[7] == b'_' { 4 } else { 8 };
        ptr_bits = if ptr_sz == 4 { "32-bit" } else { "64-bit" };
        let little = header_bytes[8] == b'v';
        let ver_raw = String::from_utf8_lossy(&header_bytes[9..12]);
        blend_ver = if ver_raw.len() == 3 && ver_raw.chars().all(|c| c.is_ascii_digit()) {
            format!("{}.{}", &ver_raw[..1], &ver_raw[1..])
        } else {
            ver_raw.to_string()
        };
        thumb_rgba = extract_blend_test_thumbnail(&header_bytes, ptr_sz, little);
    }

    // Sistemde /usr/bin/blender varsa ve dosya makul boyuttaysa arka planda gerçek geometri + sahne bilgisi çek (max 4s)
    let file_len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if file_len > 0 && file_len <= 80 * 1024 * 1024 {
        if let Some(bpy_data) = inspect_blend_with_blender_cli(path, &blend_ver, ptr_bits) {
            return Some((bpy_data, thumb_rgba));
        }
    }

    Some((
        CadPreviewData {
            format_label: format!("Blender Sahnesi (v{})", blend_ver),
            is_2d_drawing: false,
            vertex_count: 0,
            face_count: 0,
            edge_or_entity_count: 0,
            object_or_layer_count: 0,
            bounds_min: [0.0; 3],
            bounds_max: [0.0; 3],
            layers_or_objects: Vec::new(),
            details: vec![
                ("Blender Sürümü".into(), blend_ver),
                ("Mimari".into(), ptr_bits.into()),
            ],
            triangles: Vec::new(),
            segments: Vec::new(),
            points: Vec::new(),
        },
        thumb_rgba,
    ))
}

fn extract_blend_test_thumbnail(bytes: &[u8], ptr_sz: usize, little: bool) -> Option<(Vec<u8>, u32, u32)> {
    let read_i32 = |off: usize| -> i32 {
        let s: [u8; 4] = bytes[off..off + 4].try_into().unwrap_or([0; 4]);
        if little { i32::from_le_bytes(s) } else { i32::from_be_bytes(s) }
    };
    let bhead_len = 16 + ptr_sz;
    let mut off = 12usize;
    let mut steps = 0usize;
    while off + bhead_len <= bytes.len() && steps < 64 {
        steps += 1;
        let code = &bytes[off..off + 4];
        let sz = read_i32(off + 4).max(0) as usize;
        let data_off = off + bhead_len;
        if data_off + sz > bytes.len() {
            break;
        }
        if code == b"TEST" && sz >= 8 {
            let w = read_i32(data_off);
            let h = read_i32(data_off + 4);
            if w > 0 && h > 0 && w <= 512 && h <= 512 {
                let expect = (w as usize) * (h as usize) * 4;
                if data_off + 8 + expect <= bytes.len() {
                    // Blender TEST bitmap tabanı alt-üsttür (bottom-up), üstten aşağıya çevir
                    let src = &bytes[data_off + 8..data_off + 8 + expect];
                    let row_bytes = (w as usize) * 4;
                    let mut flipped = Vec::with_capacity(expect);
                    for y in (0..h as usize).rev() {
                        flipped.extend_from_slice(&src[y * row_bytes..(y + 1) * row_bytes]);
                    }
                    return Some((flipped, w as u32, h as u32));
                }
            }
            break;
        }
        if code == b"ENDB" {
            break;
        }
        off = data_off + sz;
    }
    None
}

fn inspect_blend_with_blender_cli(path: &str, blend_ver: &str, ptr_bits: &str) -> Option<CadPreviewData> {
    let py = r#"
import bpy, json
objs = []
total_v = 0
total_f = 0
tris = []
limit = 16000
depsgraph = bpy.context.evaluated_depsgraph_get()
vis_meshes = [
    o for o in bpy.context.view_layer.objects
    if o.type == 'MESH' and not o.hide_viewport and o.display_type not in ('WIRE', 'BOUNDS')
]
for obj in bpy.context.view_layer.objects:
    if len(objs) < 24:
        objs.append(f"{obj.name} ({obj.type})")
mesh_quota_div = max(1, len(vis_meshes))
for obj in vis_meshes:
    eval_obj = obj.evaluated_get(depsgraph)
    me = None
    try:
        me = eval_obj.to_mesh()
        if me is None:
            continue
        total_v += len(me.vertices)
        total_f += len(me.polygons)
        if len(tris) < limit and len(me.polygons) > 0:
            me.calc_loop_triangles()
            lt = me.loop_triangles
            budget = max(64, (limit - len(tris)) // max(1, mesh_quota_div))
            step = max(1, len(lt) // budget)
            mat = obj.matrix_world
            verts = me.vertices
            for i in range(0, len(lt), step):
                if len(tris) >= limit:
                    break
                t = lt[i]
                p0 = mat @ verts[t.vertices[0]].co
                p1 = mat @ verts[t.vertices[1]].co
                p2 = mat @ verts[t.vertices[2]].co
                tris.append([[p0.x, p0.y, p0.z], [p1.x, p1.y, p1.z], [p2.x, p2.y, p2.z]])
    finally:
        if me is not None:
            eval_obj.to_mesh_clear()
print("AEX_BLEND_JSON:" + json.dumps({
    "objs": objs,
    "obj_count": len(bpy.context.view_layer.objects),
    "verts": total_v,
    "faces": total_f,
    "tris": tris,
    "ver": bpy.app.version_string,
    "engine": bpy.context.scene.render.engine if bpy.context.scene else ""
}))
"#;
    let mut child = Command::new("blender")
        .args(["-b", "--factory-startup", path, "--python-expr", py])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(4000);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            Err(_) => return None,
        }
    }

    let out = child.wait_with_output().ok()?;
    let txt = String::from_utf8_lossy(&out.stdout);
    let json_line = txt
        .lines()
        .find_map(|l| l.strip_prefix("AEX_BLEND_JSON:"))?;
    let val: serde_json::Value = serde_json::from_str(json_line).ok()?;

    let mut raw_tris = Vec::new();
    if let Some(arr) = val.get("tris").and_then(|v| v.as_array()) {
        for tri_v in arr {
            if let Some(pts) = tri_v.as_array() {
                if pts.len() == 3 {
                    let parse_p = |pv: &serde_json::Value| -> Option<[f32; 3]> {
                        let a = pv.as_array()?;
                        Some([
                            a.first()?.as_f64()? as f32,
                            a.get(1)?.as_f64()? as f32,
                            a.get(2)?.as_f64()? as f32,
                        ])
                    };
                    if let (Some(a), Some(b), Some(c)) = (parse_p(&pts[0]), parse_p(&pts[1]), parse_p(&pts[2])) {
                        raw_tris.push([a, b, c]);
                    }
                }
            }
        }
    }

    let objs: Vec<String> = val
        .get("objs")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|s| s.as_str().map(|x| x.to_string())).collect())
        .unwrap_or_default();
    let obj_count = val.get("obj_count").and_then(|v| v.as_u64()).unwrap_or(objs.len() as u64) as usize;
    let total_v = val.get("verts").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let total_f = val.get("faces").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let eng = val.get("engine").and_then(|v| v.as_str()).unwrap_or("").to_string();

    let (bmin, bmax, norm_tris, _, _) = normalize_geometry(raw_tris, Vec::new(), Vec::new());
    let mut details = vec![
        ("Dosya Sürümü".into(), blend_ver.to_string()),
        ("Mimari".into(), ptr_bits.to_string()),
    ];
    if !eng.is_empty() {
        details.push(("Render Motoru".into(), eng));
    }

    Some(CadPreviewData {
        format_label: format!("Blender 3D Sahnesi (v{})", blend_ver),
        is_2d_drawing: false,
        vertex_count: total_v,
        face_count: total_f,
        edge_or_entity_count: obj_count,
        object_or_layer_count: obj_count,
        bounds_min: bmin,
        bounds_max: bmax,
        layers_or_objects: objs,
        details,
        triangles: norm_tris,
        segments: Vec::new(),
        points: Vec::new(),
    })
}

// ── Collada (.dae), FBX, OpenSCAD (.scad), 3DS ──────────────────────────────

fn parse_dae(bytes: &[u8]) -> Option<CadPreviewData> {
    let text = String::from_utf8_lossy(bytes);
    if !text.contains("<COLLADA") && !text.contains("<collada") {
        return None;
    }
    let mut tris = Vec::new();
    let mut geom_names = Vec::new();
    for line in text.lines() {
        let tr = line.trim();
        if tr.contains("<geometry ") {
            if let Some(n) = extract_xml_attr(tr, "name").or_else(|| extract_xml_attr(tr, "id")) {
                if !n.is_empty() && geom_names.len() < 16 {
                    geom_names.push(n);
                }
            }
        }
    }
    // İlk <mesh> pozisyon dizisini yakalamayı dene
    if let Some(pos) = text.find("positions-array") {
        if let Some(gt) = text[pos..].find('>') {
            let after = &text[pos + gt + 1..];
            if let Some(end) = after.find('<') {
                let coords: Vec<f32> = after[..end]
                    .split_whitespace()
                    .filter_map(|s| s.parse::<f32>().ok())
                    .collect();
                let mut pts = Vec::new();
                for ch in coords.chunks_exact(3) {
                    pts.push([ch[0], ch[1], ch[2]]);
                }
                for ch in pts.chunks_exact(3) {
                    tris.push([ch[0], ch[1], ch[2]]);
                }
            }
        }
    }
    let (bmin, bmax, norm_tris, _, _) = normalize_geometry(tris, Vec::new(), Vec::new());
    Some(CadPreviewData {
        format_label: "COLLADA 3D (.dae)".into(),
        is_2d_drawing: false,
        vertex_count: norm_tris.len() * 3,
        face_count: norm_tris.len(),
        edge_or_entity_count: geom_names.len(),
        object_or_layer_count: geom_names.len().max(1),
        bounds_min: bmin,
        bounds_max: bmax,
        layers_or_objects: geom_names,
        details: vec![("Format".into(), "COLLADA XML".into())],
        triangles: norm_tris,
        segments: Vec::new(),
        points: Vec::new(),
    })
}

fn parse_fbx(bytes: &[u8]) -> Option<CadPreviewData> {
    let is_bin = bytes.starts_with(b"Kaydara FBX Binary");
    let mut details = vec![(
        "Kodlama".into(),
        if is_bin { "Binary FBX" } else { "ASCII FBX" }.into(),
    )];
    if is_bin && bytes.len() >= 27 {
        let ver = u32::from_le_bytes(bytes[23..27].try_into().ok()?);
        details.push(("FBX Sürümü".into(), format!("{:.1}", ver as f32 / 1000.0)));
    }
    Some(CadPreviewData {
        format_label: "Autodesk FBX 3D".into(),
        is_2d_drawing: false,
        vertex_count: 0,
        face_count: 0,
        edge_or_entity_count: 0,
        object_or_layer_count: 1,
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        layers_or_objects: Vec::new(),
        details,
        triangles: Vec::new(),
        segments: Vec::new(),
        points: Vec::new(),
    })
}

fn parse_scad(bytes: &[u8]) -> Option<CadPreviewData> {
    let text = String::from_utf8_lossy(bytes);
    let mut modules = Vec::new();
    for l in text.lines() {
        let tr = l.trim();
        if let Some(rest) = tr.strip_prefix("module ") {
            if let Some(name) = rest.split('(').next() {
                let n = name.trim().to_string();
                if !n.is_empty() && modules.len() < 16 {
                    modules.push(n);
                }
            }
        }
    }
    Some(CadPreviewData {
        format_label: "OpenSCAD Betiği (.scad)".into(),
        is_2d_drawing: false,
        vertex_count: 0,
        face_count: 0,
        edge_or_entity_count: text.lines().count(),
        object_or_layer_count: modules.len().max(1),
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        layers_or_objects: modules,
        details: vec![("Satır".into(), text.lines().count().to_string())],
        triangles: Vec::new(),
        segments: Vec::new(),
        points: Vec::new(),
    })
}

fn parse_3ds(bytes: &[u8]) -> Option<CadPreviewData> {
    if bytes.len() < 6 || bytes[0] != 0x4D || bytes[1] != 0x4D {
        return None;
    }
    Some(CadPreviewData {
        format_label: "3D Studio Mesh (.3ds)".into(),
        is_2d_drawing: false,
        vertex_count: 0,
        face_count: 0,
        edge_or_entity_count: 0,
        object_or_layer_count: 1,
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        layers_or_objects: Vec::new(),
        details: vec![("Başlık".into(), "0x4D4D 3DS".into())],
        triangles: Vec::new(),
        segments: Vec::new(),
        points: Vec::new(),
    })
}
