// preview.rs — Dosya önizleme
// image → base64, text → ilk 100 satır, video/audio → ffprobe, binary → hex dump

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::process::Command;
#[cfg(unix)]
use std::os::unix::fs::FileTypeExt;

const MAX_IMAGE_BYTES: u64 = 100 * 1024 * 1024; // 100 MB (büyük resimler rahatça önizlensin)
const MAX_TEXT_BYTES:  u64 =   2 * 1024 * 1024; //   2 MB
const PREVIEW_LINES:   usize = 100;
const HEX_BYTES:       usize = 512;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArchivePreviewEntry {
    pub inner_path: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FilePreview {
    /// "image" | "text" | "video" | "audio" | "dir" | "cad3d" | "pdf" | "archive" | "binary"
    pub kind:         String,
    pub mime_type:    String,
    pub size:         u64,
    pub image_b64:    Option<String>,
    pub image_rgba:   Option<(Vec<u8>, u32, u32)>, // Pre-decoded (raw RGBA, width, height) in background
    pub text_content: Option<String>,
    pub media_info:   Option<serde_json::Value>,
    pub line_count:   Option<usize>,
    pub is_truncated: bool,
    pub language:     Option<String>, // text highlight hint
    pub dir_entries:  Option<Vec<(String, bool)>>, // Pre-collected first 10 entries in background
    pub cad_data:     Option<crate::backend::cad3d::CadPreviewData>,
    #[serde(default)]
    pub archive_entries: Option<Vec<ArchivePreviewEntry>>,
}

pub fn get_file_preview(path: String) -> Result<FilePreview, String> {
    if path.starts_with("adb://") {
        if let Some((serial, dev_path)) = crate::backend::adb::parse_adb_path(&path) {
            let temp_dir = std::env::temp_dir().join("arch-explorer-adb-prev");
            let _ = std::fs::create_dir_all(&temp_dir);
            let fname = std::path::Path::new(&dev_path)
                .file_name().map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "prev_file".to_string());
            let local_target = temp_dir.join(&fname);
            let local_str = local_target.to_string_lossy().to_string();

            let mut cmd = Command::new("adb");
            cmd.args(["-s", &serial, "pull", &dev_path, &local_str]);
            if let Ok(out) = cmd.output() {
                if out.status.success() {
                    return get_file_preview(local_str);
                }
            }
            return Err("ADB dosyası önizleme için indirilemedi".to_string());
        }
    }

    let p = PathBuf::from(&path);

    let (meta_is_dir, meta_size, _is_special) = if p.exists() {
        if let Ok(meta) = fs::symlink_metadata(&p) {
            #[cfg(unix)]
            {
                let ft = meta.file_type();
                if ft.is_fifo() || ft.is_socket() || ft.is_char_device() || ft.is_block_device() {
                    let desc = if ft.is_fifo() {
                        "FIFO (Adlandırılmış Boru)"
                    } else if ft.is_socket() {
                        "Unix Soketi"
                    } else if ft.is_char_device() {
                        "Karakter Cihazı"
                    } else {
                        "Blok Cihazı"
                    };
                    return Ok(FilePreview {
                        kind: "binary".into(),
                        mime_type: "inode/special".into(),
                        size: 0,
                        image_b64: None,
                        image_rgba: None,
                        text_content: Some(format!("{} önizlenemez.", desc)),
                        media_info: None,
                        line_count: None,
                        is_truncated: false,
                        language: None,
                        dir_entries: None,
                        ..Default::default()
                    });
                }
            }
            let real = fs::metadata(&p).unwrap_or(meta);
            (real.is_dir(), if real.is_dir() { 0 } else { real.len() }, false)
        } else {
            (false, 0, false)
        }
    } else {
        // Normal p.exists() false dönebilir (root klasörlerinin altındaki dosyalar için)
        // Root şifresi varsa stat ile boyut ve tipini hızlıca al
        if let Some(bytes) = crate::backend::fs_ops::run_elevated_command_with_output_for(&path, "stat", &["-c", "%s %F", &path]) {
            let s = String::from_utf8_lossy(&bytes).trim().to_string();
            let mut parts = s.split_whitespace();
            let sz = parts.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
            let kind_str = parts.collect::<Vec<_>>().join(" ").to_lowercase();
            let is_dir = kind_str.contains("directory");
            (is_dir, if is_dir { 0 } else { sz }, false)
        } else {
            return Err(format!("Bulunamadı: {}", path));
        }
    };

    let size = meta_size;
    let mime = if meta_is_dir {
        "inode/directory".to_string()
    } else {
        mime_guess::from_path(&p).first_or_octet_stream().to_string()
    };

    // ── Klasör — güvenli sınırla say ve ilk 10 öğeyi topla ────────────
    if meta_is_dir {
        let mut count = 0;
        let mut is_plus = false;
        let mut entries = Vec::new();

        if let Ok(rd) = fs::read_dir(&p) {
            for entry in rd.flatten() {
                count += 1;
                if entries.len() < 10 {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let is_dir = entry.file_type().map(|f| f.is_dir()).unwrap_or(false);
                    entries.push((name, is_dir));
                }
                if count > 1000 {
                    is_plus = true;
                    break;
                }
            }
        } else if let Some(pw) = crate::backend::fs_ops::get_root_password_for_path(&path) {
            // Sudo ile klasör içeriğini tara (sys.argv[1] ile güvenli yol aktarımı)
            let py_dir = r#"
import os, stat, json, sys
entries = []
count = 0
try:
    with os.scandir(sys.argv[1]) as it:
        for entry in it:
            count += 1
            if len(entries) < 10:
                try:
                    st = entry.stat(follow_symlinks=False)
                    entries.append((entry.name, stat.S_ISDIR(st.st_mode)))
                except Exception:
                    continue
            if count > 1000:
                break
    print(json.dumps({"status": "ok", "count": count, "entries": entries}))
except Exception as e:
    print(json.dumps({"status": "error", "message": str(e)}))
"#;
            let mut child = Command::new("sudo")
                .args(["-S", "-p", "", "python3", "-c", py_dir, &path])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())?;
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                let _ = stdin.write_all(format!("{}\n", pw).as_bytes());
            }
            if let Ok(out) = child.wait_with_output() {
                if out.status.success() {
                    if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                        if val.get("status").and_then(|v| v.as_str()) == Some("ok") {
                            count = val.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                            if let Some(arr) = val.get("entries").and_then(|v| v.as_array()) {
                                for item in arr {
                                    if let (Some(n), Some(d)) = (item.get(0).and_then(|v| v.as_str()), item.get(1).and_then(|v| v.as_bool())) {
                                        entries.push((n.to_string(), d));
                                    }
                                }
                            }
                            if count > 1000 {
                                is_plus = true;
                            }
                        }
                    }
                }
            }
        }

        entries.sort_by(|a, b| a.0.cmp(&b.0));
        return Ok(FilePreview {
            kind: "dir".into(),
            mime_type: mime,
            size: 0,
            image_b64: None,
            image_rgba: None,
            text_content: None,
            media_info: None,
            line_count: Some(count),
            is_truncated: is_plus,
            language: None,
            dir_entries: Some(entries),
            ..Default::default()
        });
    }

    let ext_lower = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    // ── PDF — görsel sayfa önizlemesi + toplam sayfa bilgisi ─────────
    if ext_lower == "pdf" || mime == "application/pdf" {
        let (page_count, pdf_meta) = get_pdf_info(&path);
        let first_page = render_pdf_page_rgba(&path, 1, 130);
        return Ok(FilePreview {
            kind: "pdf".into(),
            mime_type: "application/pdf".into(),
            size,
            image_b64: None,
            image_rgba: first_page,
            text_content: None,
            media_info: pdf_meta,
            line_count: Some(page_count.max(1)),
            is_truncated: page_count > 1,
            language: None,
            dir_entries: None,
            cad_data: None,
            ..Default::default()
        });
    }

    // ── 3D / Blender / CAD (STL, OBJ, PLY, GLB, GLTF, DXF, STEP, IGES, BLEND, 3MF...) ──
    if crate::backend::cad3d::is_cad_or_3d_extension(&ext_lower) {
        if let Some((cad_info, thumb_rgba)) = crate::backend::cad3d::build_cad_3d_preview(&path, &ext_lower) {
            let text_snippet = if ext_lower == "scad" {
                fs::read_to_string(&p).ok().map(|s| {
                    s.lines().take(PREVIEW_LINES).collect::<Vec<_>>().join("\n")
                })
            } else {
                None
            };
            return Ok(FilePreview {
                kind: "cad3d".into(),
                mime_type: mime,
                size,
                image_b64: None,
                image_rgba: thumb_rgba,
                text_content: text_snippet,
                media_info: None,
                line_count: None,
                is_truncated: false,
                language: if ext_lower == "scad" { Some("scad".into()) } else { None },
                dir_entries: None,
                cad_data: Some(cad_info),
                ..Default::default()
            });
        }
    }

    // ── Resim / SVG — arka planda decode / rasterize ve boyutlandır ──
    if mime.starts_with("image/") || ext_lower == "svg" {
        let effective_mime = if ext_lower == "svg" {
            "image/svg+xml".to_string()
        } else {
            mime
        };
        if size > MAX_IMAGE_BYTES {
            return Ok(FilePreview {
                kind: "image".into(),
                mime_type: effective_mime,
                size,
                image_b64: None,
                image_rgba: None,
                text_content: Some(format!("Görsel çok büyük ({:.1} MB > 100 MB)", size as f64 / 1_048_576.0)),
                media_info: None,
                line_count: None,
                is_truncated: false,
                language: None,
                dir_entries: None,
                cad_data: None,
                ..Default::default()
            });
        }
        let bytes = fs::read(&p).or_else(|_| crate::backend::fs_ops::read_file_bytes_elevated(&path))
            .map_err(|e| format!("Resim okunamadı: {}", e))?;

        let mut image_rgba = if ext_lower == "svg" || effective_mime == "image/svg+xml" {
            rasterize_svg_rgba(&bytes)
        } else {
            decode_image_bytes_capped(&bytes, 2560)
        };

        // Eğer Rust `image` kütüphanesi formatı çözemediyse ffmpeg ile dene (normal veya elevated)
        if image_rgba.is_none() && ext_lower != "svg" {
            let ff_bytes = if std::fs::File::open(&path).is_ok() {
                std::process::Command::new("ffmpeg")
                    .args(["-nostdin", "-v", "error", "-i", &path, "-vf", "scale='min(2560,iw)':-1:flags=lanczos", "-vframes", "1", "-f", "image2", "-vcodec", "png", "pipe:1"])
                    .output()
                    .ok()
                    .and_then(|o| if o.status.success() && !o.stdout.is_empty() { Some(o.stdout) } else { None })
            } else {
                crate::backend::fs_ops::run_elevated_command_with_output_for(&path, "ffmpeg", &[
                    "-nostdin", "-v", "error", "-i", &path, "-vf", "scale='min(2560,iw)':-1:flags=lanczos", "-vframes", "1", "-f", "image2", "-vcodec", "png", "pipe:1",
                ])
            };
            if let Some(out_stdout) = ff_bytes {
                image_rgba = decode_image_bytes_capped(&out_stdout, 2560);
            }
        }

        return Ok(FilePreview {
            kind: "image".into(),
            mime_type: effective_mime,
            size,
            image_b64: None,
            image_rgba,
            text_content: None,
            media_info: None,
            line_count: None,
            is_truncated: false,
            language: None,
            dir_entries: None,
            cad_data: None,
            ..Default::default()
        });
    }

    // ── Arşiv (ZIP / RAR / 7z / TAR*) — çıkarmadan içerik listesi ──
    if crate::app::ArchExplorer::is_supported_archive(&path) {
        if let Some((entries, total_count, uncompressed_bytes)) = list_archive_entries(&path) {
            let truncated = total_count > entries.len();
            return Ok(FilePreview {
                kind: "archive".into(),
                mime_type: mime,
                size,
                media_info: Some(serde_json::json!({
                    "entry_count": total_count,
                    "uncompressed_bytes": uncompressed_bytes,
                })),
                line_count: Some(total_count),
                is_truncated: truncated,
                archive_entries: Some(entries),
                ..Default::default()
            });
        }
    }

    // ── Video / Audio — zaman aşımlı ffprobe + thumbnail çıkarma ──────
    if mime.starts_with("video/") || mime.starts_with("audio/") {
        let kind = if mime.starts_with("video/") { "video" } else { "audio" };
        let media_info = try_ffprobe(&path);

        let thumb_bytes = if kind == "video" {
            extract_video_frame(&path)
        } else {
            extract_audio_cover(&path)
        };

        let image_rgba = thumb_bytes.and_then(|bytes| {
            image::load_from_memory(&bytes).ok().map(|img| {
                let img = if img.width() > 1280 || img.height() > 1280 {
                    img.resize(1280, 1280, image::imageops::FilterType::Lanczos3)
                } else {
                    img
                };
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                (rgba.into_raw(), w, h)
            })
        });

        return Ok(FilePreview {
            kind: kind.into(),
            mime_type: mime,
            size,
            image_b64: None,
            image_rgba,
            text_content: None,
            media_info,
            line_count: None,
            is_truncated: false,
            language: None,
            dir_entries: None,
            cad_data: None,
            ..Default::default()
        });
    }

    // ── Metin ────────────────────────────────────────────────────────
    let lang = detect_language(&p);
    let is_text = lang.is_some()
        || mime.starts_with("text/")
        || mime.contains("json")
        || mime.contains("javascript")
        || mime.contains("xml");

    if is_text && size <= MAX_TEXT_BYTES {
        let text_res = fs::read_to_string(&p)
            .or_else(|_| crate::backend::fs_ops::read_file_bytes_elevated(&path).and_then(|b| String::from_utf8(b).map_err(|e| e.to_string())));

        match text_res {
            Ok(content) => {
                let mut lines = Vec::new();
                let mut total = 0;
                for line in content.lines() {
                    total += 1;
                    if lines.len() < PREVIEW_LINES {
                        if line.len() > 300 {
                            let truncated: String = line.chars().take(300).collect();
                            lines.push(format!("{}…", truncated));
                        } else {
                            lines.push(line.to_string());
                        }
                    }
                }
                let truncated = total > PREVIEW_LINES;
                let preview = lines.join("\n");
                return Ok(FilePreview {
                    kind: "text".into(),
                    mime_type: mime,
                    size,
                    image_b64: None,
                    image_rgba: None,
                    text_content: Some(preview),
                    media_info: None,
                    dir_entries: None,
                    line_count: Some(total),
                    is_truncated: truncated,
                    language: lang,
                    cad_data: None,
                    ..Default::default()
                });
            }
            Err(_) => { /* binary'ye düş */ }
        }
    }

    // ── Binary — hex dump ────────────────────────────────────────────
    let buf = match fs::File::open(&p) {
        Ok(mut f) => {
            let mut buf = vec![0u8; HEX_BYTES];
            let n = f.read(&mut buf).unwrap_or(0);
            buf.truncate(n);
            buf
        }
        Err(_) => {
            let mut elevated = crate::backend::fs_ops::read_file_bytes_elevated(&path).map_err(|e| e.to_string())?;
            elevated.truncate(HEX_BYTES);
            elevated
        }
    };

    let hex = buf
        .chunks(16)
        .enumerate()
        .map(|(i, chunk)| {
            let hex_part: String = chunk.iter().map(|b| format!("{:02X} ", b)).collect();
            let ascii: String = chunk
                .iter()
                .map(|b| if b.is_ascii_graphic() || *b == b' ' { *b as char } else { '.' })
                .collect();
            format!("{:08X}  {:48} |{}|", i * 16, hex_part, ascii)
        })
        .collect::<Vec<_>>()
        .join("\n");

    Ok(FilePreview {
        kind: "binary".into(),
        mime_type: mime,
        size,
        image_b64: None,
        image_rgba: None,
        text_content: Some(hex),
        media_info: None,
        dir_entries: None,
        line_count: None,
        is_truncated: size > HEX_BYTES as u64,
        language: Some("hex".into()),
        cad_data: None,
        ..Default::default()
    })
}

/// Dosya uzantısından syntax highlight dili tahmin et
fn detect_language(p: &PathBuf) -> Option<String> {
    let ext = p.extension()?.to_str()?.to_lowercase();
    let lang = match ext.as_str() {
        "rs"                         => "rust",
        "py"                         => "python",
        "js" | "mjs" | "cjs"        => "javascript",
        "ts"                         => "typescript",
        "svelte"                     => "svelte",
        "html" | "htm"               => "html",
        "css" | "scss" | "less"      => "css",
        "json"                       => "json",
        "toml"                       => "toml",
        "yaml" | "yml"               => "yaml",
        "md" | "markdown"            => "markdown",
        "sh" | "bash" | "zsh"        => "bash",
        "lua"                        => "lua",
        "go"                         => "go",
        "c" | "h"                    => "c",
        "cpp" | "cc" | "cxx" | "hpp" => "cpp",
        "java"                       => "java",
        "kt"                         => "kotlin",
        "dart"                       => "dart",
        "sql"                        => "sql",
        "xml"                        => "xml",
        "txt" | "log" | "conf"
        | "cfg" | "ini" | "env"      => "plaintext",
        _                            => return None,
    };
    Some(lang.to_string())
}

fn decode_image_bytes_capped(bytes: &[u8], max_dim: u32) -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    let img = if w > max_dim || h > max_dim {
        img.resize(max_dim, max_dim, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let (nw, nh) = rgba.dimensions();
    Some((rgba.into_raw(), nw, nh))
}

/// SVG içeriğini önce `rsvg-convert` (librsvg), olmazsa yerleşik `resvg` (`egui_extras`) ile RGBA piksellere dönüştürür.
pub fn rasterize_svg_rgba(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    use std::io::Write;
    if let Ok(mut child) = Command::new("rsvg-convert")
        .args(["-a", "-w", "1600", "-h", "1600", "-f", "png"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(bytes);
        }
        if let Ok(out) = child.wait_with_output() {
            if out.status.success() && !out.stdout.is_empty() {
                if let Some(rgba) = decode_image_bytes_capped(&out.stdout, 2048) {
                    return Some(rgba);
                }
            }
        }
    }

    if let Ok(ci) = egui_extras::image::load_svg_bytes_with_size(
        bytes,
        Some(egui::SizeHint::Size(1400, 1400)),
    ) {
        let w = ci.size[0] as u32;
        let h = ci.size[1] as u32;
        if w > 0 && h > 0 {
            let mut raw = Vec::with_capacity(ci.pixels.len() * 4);
            for px in ci.pixels {
                raw.extend_from_slice(&[px.r(), px.g(), px.b(), px.a()]);
            }
            return Some((raw, w, h));
        }
    }
    None
}

fn prepare_readable_pdf_path(path: &str) -> Option<(PathBuf, Option<PathBuf>)> {
    if std::fs::File::open(path).is_ok() {
        return Some((PathBuf::from(path), None));
    }
    let bytes = crate::backend::fs_ops::read_file_bytes_elevated(path).ok()?;
    let uniq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(1);
    let tmp = std::env::temp_dir().join(format!("ae_pdf_prev_{}.pdf", uniq));
    fs::write(&tmp, bytes).ok()?;
    Some((tmp.clone(), Some(tmp)))
}

/// PDF dosyasının sayfa sayısını ve temel metadata alanlarını `pdfinfo` ile okur.
pub fn get_pdf_info(path: &str) -> (usize, Option<serde_json::Value>) {
    let Some((eff_path, tmp_guard)) = prepare_readable_pdf_path(path) else {
        return (1, None);
    };
    let out = Command::new("pdfinfo")
        .arg(&eff_path)
        .output()
        .ok();
    if let Some(ref tmp) = tmp_guard {
        let _ = fs::remove_file(tmp);
    }
    let Some(out) = out.filter(|o| o.status.success()) else {
        return (1, None);
    };
    let txt = String::from_utf8_lossy(&out.stdout);
    let mut pages = 1usize;
    let mut map = serde_json::Map::new();
    for line in txt.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if val.is_empty() {
                continue;
            }
            match key {
                "Pages" => {
                    if let Ok(n) = val.parse::<usize>() {
                        pages = n.max(1);
                    }
                    map.insert("Sayfa".to_string(), serde_json::Value::String(pages.to_string()));
                }
                "Title" => {
                    map.insert("Başlık".to_string(), serde_json::Value::String(val.to_string()));
                }
                "Author" => {
                    map.insert("Yazar".to_string(), serde_json::Value::String(val.to_string()));
                }
                "Page size" => {
                    map.insert("Sayfa Boyutu".to_string(), serde_json::Value::String(val.to_string()));
                }
                _ => {}
            }
        }
    }
    let meta = if map.is_empty() {
        None
    } else {
        Some(serde_json::Value::Object(map))
    };
    (pages, meta)
}

/// Verilen PDF sayfasını `pdftoppm` ile PNG'ye dönüştürüp RGBA piksel tamponuna çözer (sayfalar 1-tabanlıdır).
pub fn render_pdf_page_rgba(path: &str, page: usize, dpi: u32) -> Option<(Vec<u8>, u32, u32)> {
    let page_num = page.max(1);
    let (eff_path, tmp_guard) = prepare_readable_pdf_path(path)?;
    let page_str = page_num.to_string();
    let dpi_str = dpi.clamp(72, 240).to_string();
    let out = Command::new("pdftoppm")
        .args([
            "-png",
            "-r",
            &dpi_str,
            "-f",
            &page_str,
            "-l",
            &page_str,
            "-singlefile",
        ])
        .arg(&eff_path)
        .output()
        .ok();
    if let Some(ref tmp) = tmp_guard {
        let _ = fs::remove_file(tmp);
    }
    let out = out?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    decode_image_bytes_capped(&out.stdout, 2560)
}

/// ffprobe ile media metadata al — max 1.5 saniye zaman aşımı ile
fn try_ffprobe(path: &str) -> Option<serde_json::Value> {
    let is_readable = std::fs::File::open(path).is_ok();
    let root_pw = crate::backend::fs_ops::get_root_password_for_path(path);

    if !is_readable && root_pw.is_none() {
        return None;
    }

    let text_opt = if is_readable {
        let mut child = Command::new("ffprobe")
            .args([
                "-v", "quiet",
                "-print_format", "json",
                "-show_format",
                "-show_streams",
                path,
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;

        let start = std::time::Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    if !status.success() { return None; }
                    let mut stdout = child.stdout.take()?;
                    let mut text = String::new();
                    stdout.read_to_string(&mut text).ok()?;
                    break Some(text);
                }
                Ok(None) => {
                    if start.elapsed() > std::time::Duration::from_millis(1500) {
                        let _ = child.kill();
                        return None;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
                Err(_) => return None,
            }
        }
    } else {
        let bytes = crate::backend::fs_ops::run_elevated_command_with_output_for(path, "ffprobe", &[
            "-v", "quiet",
            "-print_format", "json",
            "-show_format",
            "-show_streams",
            path,
        ])?;
        String::from_utf8(bytes).ok()
    };

    let text = text_opt?;
    let raw: serde_json::Value = serde_json::from_str(&text).ok()?;
                
                // Ham JSON yerine temiz, anlaşılır ve düzenli alanlar çıkar (sorcerer PreviewPanel stili)
                let mut map = serde_json::Map::new();
                if let Some(fmt) = raw.get("format") {
                    if let Some(dur_str) = fmt.get("duration").and_then(|v| v.as_str()) {
                        if let Ok(secs) = dur_str.parse::<f64>() {
                            let total_secs = secs.round() as u64;
                            let h = total_secs / 3600;
                            let m = (total_secs % 3600) / 60;
                            let s = total_secs % 60;
                            let dur_fmt = if h > 0 {
                                format!("{}:{:02}:{:02}", h, m, s)
                            } else {
                                format!("{:02}:{:02}", m, s)
                            };
                            map.insert("Duration".to_string(), serde_json::Value::String(dur_fmt));
                            map.insert("duration_secs".to_string(), serde_json::Value::Number(serde_json::Number::from_f64(secs).unwrap_or(serde_json::Number::from(0))));
                        }
                    }
                    if let Some(sz_str) = fmt.get("size").and_then(|v| v.as_str()) {
                        if let Ok(sz) = sz_str.parse::<u64>() {
                            const K: u64 = 1024;
                            let sz_fmt = if sz < K {
                                format!("{} B", sz)
                            } else if sz < K * K {
                                format!("{:.1} KB", sz as f64 / K as f64)
                            } else if sz < K * K * K {
                                format!("{:.1} MB", sz as f64 / (K * K) as f64)
                            } else {
                                format!("{:.2} GB", sz as f64 / (K * K * K) as f64)
                            };
                            map.insert("Size".to_string(), serde_json::Value::String(sz_fmt));
                        }
                    }
                    if let Some(br_str) = fmt.get("bit_rate").and_then(|v| v.as_str()) {
                        if let Ok(br) = br_str.parse::<u64>() {
                            map.insert("Bitrate".to_string(), serde_json::Value::String(format!("{} kbps", br / 1000)));
                        }
                    }
                    if let Some(format_name) = fmt.get("format_long_name").or_else(|| fmt.get("format_name")).and_then(|v| v.as_str()) {
                        let short_fmt = format_name.split(',').next().unwrap_or(format_name).trim();
                        map.insert("Format".to_string(), serde_json::Value::String(short_fmt.to_string()));
                    }
                }
                if let Some(streams) = raw.get("streams").and_then(|v| v.as_array()) {
                    for s in streams {
                        let ctype = s.get("codec_type").and_then(|v| v.as_str()).unwrap_or("");
                        let cname = s.get("codec_name").and_then(|v| v.as_str()).unwrap_or("");
                        if ctype == "video" && !map.contains_key("Video") {
                            let w = s.get("width").and_then(|v| v.as_u64()).unwrap_or(0);
                            let h = s.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
                            if w > 0 && h > 0 {
                                map.insert("Video".to_string(), serde_json::Value::String(format!("{} {}x{}", cname.to_lowercase(), w, h)));
                            } else {
                                map.insert("Video".to_string(), serde_json::Value::String(cname.to_lowercase()));
                            }
                            if let Some(fps_str) = s.get("r_frame_rate").and_then(|v| v.as_str()) {
                                let parts: Vec<&str> = fps_str.split('/').collect();
                                if parts.len() == 2 {
                                    if let (Ok(num), Ok(den)) = (parts[0].parse::<f64>(), parts[1].parse::<f64>()) {
                                        if den > 0.0 {
                                            map.insert("FPS".to_string(), serde_json::Value::String(format!("{:.2} fps", num / den)));
                                        }
                                    }
                                }
                            }
                        } else if ctype == "audio" && !map.contains_key("Audio") {
                            let channels = s.get("channels").and_then(|v| v.as_u64()).unwrap_or(2);
                            let sr = s.get("sample_rate").and_then(|v| v.as_str()).unwrap_or("44100");
                            map.insert("Audio".to_string(), serde_json::Value::String(format!("{} {}ch {}Hz", cname.to_lowercase(), channels, sr)));
                        }
                    }
                }
                Some(serde_json::Value::Object(map))
}

/// Video'dan ilk saniyeden kare çıkar
fn extract_video_frame(path: &str) -> Option<Vec<u8>> {
    let is_readable = std::fs::File::open(path).is_ok();
    if !is_readable && crate::backend::fs_ops::get_root_password_for_path(path).is_none() {
        return None;
    }

    for ss in ["00:00:01", "00:00:00"] {
        let out_bytes = if is_readable {
            Command::new("ffmpeg")
                .args([
                    "-nostdin",
                    "-y",
                    "-ss", ss,
                    "-i", path,
                    "-vframes", "1",
                    "-f", "image2",
                    "-vcodec", "mjpeg",
                    "pipe:1",
                ])
                .output()
                .ok()
                .and_then(|o| if o.status.success() && !o.stdout.is_empty() { Some(o.stdout) } else { None })
        } else {
            crate::backend::fs_ops::run_elevated_command_with_output_for(path, "ffmpeg", &[
                "-nostdin",
                "-y",
                "-ss", ss,
                "-i", path,
                "-vframes", "1",
                "-f", "image2",
                "-vcodec", "mjpeg",
                "pipe:1",
            ])
            .or_else(|| {
                let readable = crate::backend::fs_ops::make_file_readable_for_user(path, None).ok()?;
                Command::new("ffmpeg")
                    .args([
                        "-nostdin",
                        "-y",
                        "-ss", ss,
                        "-i", &readable,
                        "-vframes", "1",
                        "-f", "image2",
                        "-vcodec", "mjpeg",
                        "pipe:1",
                    ])
                    .output()
                    .ok()
                    .and_then(|o| if o.status.success() && !o.stdout.is_empty() { Some(o.stdout) } else { None })
            })
        };

        if let Some(bytes) = out_bytes {
            return Some(bytes);
        }
    }
    None
}

/// Ses dosyasından gömülü albüm kapağını çıkar
fn extract_audio_cover(path: &str) -> Option<Vec<u8>> {
    let is_readable = std::fs::File::open(path).is_ok();
    if !is_readable && crate::backend::fs_ops::get_root_password_for_path(path).is_none() {
        return None;
    }

    if is_readable {
        let out = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-y",
                "-i", path,
                "-an",
                "-vframes", "1",
                "-f", "image2",
                "-vcodec", "mjpeg",
                "pipe:1",
            ])
            .output();
        if let Ok(o) = out {
            if o.status.success() && !o.stdout.is_empty() {
                return Some(o.stdout);
            }
        }
        None
    } else {
        crate::backend::fs_ops::run_elevated_command_with_output_for(path, "ffmpeg", &[
            "-nostdin",
            "-y",
            "-i", path,
            "-an",
            "-vframes", "1",
            "-f", "image2",
            "-vcodec", "mjpeg",
            "pipe:1",
        ])
    }
}

// ── Arşiv İçerik Listeleme & Tek Dosya Çıkarma (Çıkarmadan Hızlı Önizleme) ─

const MAX_ARCHIVE_PREVIEW_ENTRIES: usize = 2000;

fn parse_7z_slt_entries(output: &str) -> Vec<ArchivePreviewEntry> {
    let mut entries = Vec::new();
    let Some((_, body)) = output.split_once("----------") else {
        return entries;
    };
    let mut cur_path = String::new();
    let mut cur_size: u64 = 0;
    let mut cur_dir = false;
    let flush = |cur_path: &mut String, cur_size: &mut u64, cur_dir: &mut bool, out: &mut Vec<ArchivePreviewEntry>| {
        let p = cur_path.trim().trim_start_matches("./").trim_end_matches('/').to_string();
        if !p.is_empty() && p != "." {
            out.push(ArchivePreviewEntry {
                inner_path: p,
                is_dir: *cur_dir,
                size: *cur_size,
            });
        }
        cur_path.clear();
        *cur_size = 0;
        *cur_dir = false;
    };

    for raw_line in body.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            flush(&mut cur_path, &mut cur_size, &mut cur_dir, &mut entries);
            continue;
        }
        if let Some(val) = line.strip_prefix("Path = ") {
            cur_path = val.to_string();
        } else if let Some(val) = line.strip_prefix("Size = ") {
            cur_size = val.trim().parse::<u64>().unwrap_or(0);
        } else if let Some(val) = line.strip_prefix("Folder = ") {
            cur_dir = val.trim() == "+";
        } else if let Some(val) = line.strip_prefix("Attributes = ") {
            if val.trim_start().starts_with('D') {
                cur_dir = true;
            }
        }
    }
    flush(&mut cur_path, &mut cur_size, &mut cur_dir, &mut entries);
    entries
}

fn parse_tar_tvf_entries(output: &str) -> Vec<ArchivePreviewEntry> {
    let mut entries = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let is_dir = trimmed.starts_with('d');
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        if tokens.len() < 6 {
            continue;
        }
        let size = tokens[2].parse::<u64>().unwrap_or(0);
        let mut path_start = None;
        for idx in 3..tokens.len().saturating_sub(1) {
            if tokens[idx].contains(':') && tokens[idx].len() <= 8 {
                if let Some(byte_idx) = trimmed.find(tokens[idx]) {
                    let after = &trimmed[byte_idx + tokens[idx].len()..];
                    path_start = Some(after.trim_start());
                    break;
                }
            }
        }
        let Some(raw_name) = path_start else { continue };
        let clean = raw_name
            .split(" -> ")
            .next()
            .unwrap_or(raw_name)
            .trim_start_matches("./")
            .trim_end_matches('/')
            .to_string();
        if clean.is_empty() || clean == "." {
            continue;
        }
        entries.push(ArchivePreviewEntry {
            inner_path: clean,
            is_dir,
            size,
        });
    }
    entries
}

/// Arşiv öğelerini ağaç hiyerarşisine (DFS ön-sıralı: her klasörün altında kendi alt klasörleri
/// ve dosyaları gelecek biçimde) sıralar; böylece üst dizin dosyaları iç içe klasör öğelerinin üstüne karışmaz.
pub fn sort_archive_entries_tree(list: &mut [ArchivePreviewEntry]) {
    list.sort_by(|a, b| {
        let a_trim = a.inner_path.trim_end_matches('/');
        let b_trim = b.inner_path.trim_end_matches('/');
        let ac: Vec<&str> = if a_trim.is_empty() { Vec::new() } else { a_trim.split('/').collect() };
        let bc: Vec<&str> = if b_trim.is_empty() { Vec::new() } else { b_trim.split('/').collect() };
        let common = ac.len().min(bc.len());
        for k in 0..common {
            let a_is_dir_seg = (k + 1 < ac.len()) || a.is_dir;
            let b_is_dir_seg = (k + 1 < bc.len()) || b.is_dir;
            if a_is_dir_seg != b_is_dir_seg {
                return b_is_dir_seg.cmp(&a_is_dir_seg);
            }
            let ord = ac[k].to_lowercase().cmp(&bc[k].to_lowercase());
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
            let raw_ord = ac[k].cmp(bc[k]);
            if raw_ord != std::cmp::Ordering::Equal {
                return raw_ord;
            }
        }
        ac.len().cmp(&bc.len())
    });
}

pub fn list_archive_entries(archive_path: &str) -> Option<(Vec<ArchivePreviewEntry>, usize, u64)> {
    let lower = archive_path.to_lowercase();
    let is_tar_family = [
        ".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst",
        ".tgz", ".tbz2", ".txz", ".tzst", ".tar",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext));

    let raw_entries: Option<Vec<ArchivePreviewEntry>> = if is_tar_family {
        Command::new("tar")
            .args(["-tvf", archive_path])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| parse_tar_tvf_entries(&String::from_utf8_lossy(&o.stdout)))
            .filter(|v| !v.is_empty())
            .or_else(|| {
                Command::new("bsdtar")
                    .args(["-tvf", archive_path])
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| parse_tar_tvf_entries(&String::from_utf8_lossy(&o.stdout)))
                    .filter(|v| !v.is_empty())
            })
    } else {
        Command::new("7z")
            .args(["l", "-slt", "-p", archive_path])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| parse_7z_slt_entries(&String::from_utf8_lossy(&o.stdout)))
            .filter(|v| !v.is_empty())
            .or_else(|| {
                Command::new("bsdtar")
                    .args(["-tvf", archive_path])
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| parse_tar_tvf_entries(&String::from_utf8_lossy(&o.stdout)))
                    .filter(|v| !v.is_empty())
            })
            .or_else(|| {
                if lower.ends_with(".rar") {
                    Command::new("unrar")
                        .args(["lb", "-p-", archive_path])
                        .output()
                        .ok()
                        .filter(|o| o.status.success())
                        .map(|o| {
                            String::from_utf8_lossy(&o.stdout)
                                .lines()
                                .map(|l| l.trim().trim_end_matches('/').to_string())
                                .filter(|s| !s.is_empty())
                                .map(|s| ArchivePreviewEntry {
                                    is_dir: false,
                                    size: 0,
                                    inner_path: s,
                                })
                                .collect::<Vec<_>>()
                        })
                        .filter(|v| !v.is_empty())
                } else {
                    None
                }
            })
    };

    let mut list = raw_entries?;
    let total_count = list.len();
    let total_bytes: u64 = list.iter().map(|e| e.size).sum();
    sort_archive_entries_tree(&mut list);
    if list.len() > MAX_ARCHIVE_PREVIEW_ENTRIES {
        list.truncate(MAX_ARCHIVE_PREVIEW_ENTRIES);
    }
    Some((list, total_count, total_bytes))
}

fn is_safe_archive_inner_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches("./").trim_start_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    for comp in std::path::Path::new(trimmed).components() {
        if matches!(comp, std::path::Component::ParentDir | std::path::Component::RootDir) {
            return None;
        }
    }
    Some(trimmed.to_string())
}

pub fn extract_single_archive_entry(
    archive_path: &str,
    inner_path: &str,
    dest_dir: &str,
) -> Result<PathBuf, String> {
    let safe_inner = is_safe_archive_inner_path(inner_path)
        .ok_or_else(|| "Geçersiz arşiv dosya yolu".to_string())?;
    let leaf_name = std::path::Path::new(&safe_inner)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Hedef dosya adı bulunamadı".to_string())?;

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staging = std::env::temp_dir().join(format!("ae_single_ext_{}_{}", std::process::id(), nonce));
    fs::create_dir_all(&staging).map_err(|e| format!("Geçici dizin oluşturulamadı: {}", e))?;
    let staging_str = staging.to_string_lossy().to_string();

    let lower = archive_path.to_lowercase();
    let is_tar_family = [
        ".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst",
        ".tgz", ".tbz2", ".txz", ".tzst", ".tar",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext));

    let ok = if lower.ends_with(".rar") {
        Command::new("unrar")
            .args(["x", "-y", "-o+", archive_path, &safe_inner, &format!("{}/", staging_str)])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
            || Command::new("7z")
                .args(["x", "-y", "-p", &format!("-o{}", staging_str), archive_path, &safe_inner])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
    } else if lower.ends_with(".zip") {
        Command::new("unzip")
            .args(["-o", "-qq", archive_path, &safe_inner, "-d", &staging_str])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
            || Command::new("7z")
                .args(["x", "-y", "-p", &format!("-o{}", staging_str), archive_path, &safe_inner])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
    } else if is_tar_family {
        Command::new("tar")
            .args(["-xf", archive_path, "-C", &staging_str, &safe_inner])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
            || Command::new("tar")
                .args(["-xf", archive_path, "-C", &staging_str, &format!("./{}", safe_inner)])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
    } else {
        Command::new("7z")
            .args(["x", "-y", "-p", &format!("-o{}", staging_str), archive_path, &safe_inner])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } || Command::new("bsdtar")
        .args(["-xf", archive_path, "-C", &staging_str, &safe_inner])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    if !ok {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("Arşivden çıkarılamadı: {}", safe_inner));
    }

    let extracted = walkdir::WalkDir::new(&staging)
        .into_iter()
        .flatten()
        .find(|e| e.file_type().is_file())
        .map(|e| e.into_path());

    let Some(src_file) = extracted else {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("Çıkarılan dosya bulunamadı: {}", safe_inner));
    };

    let dest_root = PathBuf::from(dest_dir);
    fs::create_dir_all(&dest_root).map_err(|e| format!("Hedef klasör oluşturulamadı: {}", e))?;
    let target_path = crate::backend::clipboard::resolve_conflict(&dest_root, &leaf_name);

    let move_res = fs::rename(&src_file, &target_path).or_else(|_| {
        fs::copy(&src_file, &target_path)?;
        Ok::<(), std::io::Error>(())
    });
    let _ = fs::remove_dir_all(&staging);
    move_res.map_err(|e| format!("Dosya hedefe yazılamadı: {}", e))?;
    Ok(target_path)
}
