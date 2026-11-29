// src/backend/thumbnails.rs
// Disk-persistent thumbnail cache (Nemo-style aspect-ratio preserving & Lanczos3 high-fidelity).
// 3 kalite seviyesi: Low(160) / Mid(320) / High(512)
// Aspect ratio bozulmuyor, kırpılmıyor, Lanczos3 anti-aliasing ile aşırı büyük resimlerde kalite kaybı önleniyor.
// Bir kere üretilip ~/.cache/arch-explorer/thumbnails/ altına kaydedilir.
// Kaynak dosya mtime değişirse stale sayılır ve yeniden üretilir.

use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::sync::atomic::{AtomicUsize, Ordering};

static ACTIVE_WORKERS: AtomicUsize = AtomicUsize::new(0);
const MAX_CONCURRENT_WORKERS: usize = 4;

/// Arka plan thumbnail ve resim işleme görevleri için iş parçacığı sınırlayıcı.
/// Çok fazla thread açıp UI döngüsünü dondurmayı (CPU starvation) önler.
pub fn try_spawn_worker<F>(f: F) -> bool
where
    F: FnOnce() + Send + 'static,
{
    if ACTIVE_WORKERS.load(Ordering::Relaxed) >= MAX_CONCURRENT_WORKERS {
        return false;
    }
    ACTIVE_WORKERS.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        struct Guard;
        impl Drop for Guard {
            fn drop(&mut self) {
                ACTIVE_WORKERS.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let _g = Guard;
        f();
    });
    true
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ThumbQuality { Low, Mid, High }

impl ThumbQuality {
    pub fn px(self) -> u32 {
        match self { Self::Low => 160, Self::Mid => 320, Self::High => 512 }
    }
    pub fn jpeg_q(self) -> u8 {
        match self { Self::Low => 85, Self::Mid => 90, Self::High => 95 }
    }
    pub fn suffix(self) -> &'static str {
        // px boyutunu suffix'e dahil et — kalite değişince eskiler karışmaz
        match self { Self::Low => "160", Self::Mid => "320", Self::High => "512" }
    }
}

fn cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("arch-explorer")
        .join("thumbnail")
}

fn thumb_path(src: &Path, quality: ThumbQuality) -> PathBuf {
    // Dosya path'ini hash'le — çakışmayı önle
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    src.hash(&mut h);
    let hash = h.finish();
    cache_dir().join(format!("v2_{:x}_{}.jpg", hash, quality.suffix()))
}

fn src_mtime(path: &Path) -> Option<SystemTime> {
    path.metadata().ok()?.modified().ok()
}

fn thumb_mtime(thumb: &Path) -> Option<SystemTime> {
    thumb.metadata().ok()?.modified().ok()
}

static ELEVATED_THUMB_FILES: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

fn record_elevated_thumb(dst: &Path) {
    if let Ok(mut list) = ELEVATED_THUMB_FILES.lock() {
        list.push(dst.to_path_buf());
    }
}

/// Root süresi dolduğunda veya yetki bırakıldığında korumalı dosyalar için üretilmiş thumbnail önbelleklerini temizler.
pub fn clear_elevated_cache_files() {
    if let Ok(mut list) = ELEVATED_THUMB_FILES.lock() {
        for p in list.drain(..) {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Thumbnail'i döner. Önce cache'i kontrol eder, stale ise yeniden üretir.
/// Korumalı (root) dosyalar yalnızca yetki süresi (5 dk) dolmamışken önbellekten veya sudo ile servis edilir.
/// `None` → üretilemedi (desteklenmeyen format vb.)
pub fn get_thumbnail(src_path: &str, quality: ThumbQuality) -> Option<Vec<u8>> {
    let src = Path::new(src_path);
    let dst = thumb_path(src, quality);
    let is_readable = std::fs::File::open(src).is_ok();

    if !is_readable && crate::backend::fs_ops::get_root_password_for_path(src_path).is_none() {
        return None;
    }

    // Cache geçerli mi?
    if dst.exists() {
        if is_readable {
            if let (Some(src_t), Some(dst_t)) = (src_mtime(src), thumb_mtime(&dst)) {
                if dst_t >= src_t {
                    return std::fs::read(&dst).ok();
                }
            }
        } else {
            // Root klasörlerindeki dosyalarda mtime okunamayabilir; yetki aktifken cache'i kullan
            return std::fs::read(&dst).ok();
        }
    }

    // Üret + kaydet
    let out = generate_and_save(src, &dst, quality);
    if out.is_some() && !is_readable {
        record_elevated_thumb(&dst);
    }
    out
}

fn generate_and_save(src: &Path, dst: &Path, quality: ThumbQuality) -> Option<Vec<u8>> {
    let ext = src.extension()?.to_str()?.to_lowercase();

    // GIF — sadece ilk kare
    if ext == "gif" {
        return generate_gif_thumb(src, dst, quality);
    }

    // SVG — rsvg-convert veya inkscape ile rasterize
    if ext == "svg" {
        return generate_svg_thumb(src, dst, quality);
    }

    // Video — ffmpeg ile ilk saniyeden kare yakala
    if matches!(ext.as_str(), "mp4"|"mkv"|"avi"|"mov"|"webm"|"flv"|"wmv"|"m4v"|"ts") {
        return generate_video_thumb(src, dst, quality);
    }

    // Ses — ffmpeg ile gömülü albüm kapağını çıkar
    if matches!(ext.as_str(), "mp3"|"flac"|"ogg"|"wav"|"aac"|"m4a"|"opus"|"wma") {
        return generate_audio_thumb(src, dst, quality);
    }

    // Normal raster formatlar
    let img = image::open(src).ok().or_else(|| {
        let path_str = src.to_string_lossy().to_string();
        let bytes = crate::backend::fs_ops::read_file_bytes_elevated(&path_str).ok()?;
        image::load_from_memory(&bytes).ok()
    })?;
    let px  = quality.px();

    // Nemo-style aspect-ratio preserving Lanczos3 downscaling — aşırı büyük resimlerde kalite kaybını önler
    let resized = resize_preserving_aspect(img, px);

    // JPEG olarak kaydet
    std::fs::create_dir_all(dst.parent()?).ok()?;
    let mut buf: Vec<u8> = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality.jpeg_q());
    enc.encode_image(&resized).ok()?;
    std::fs::write(dst, &buf).ok();
    Some(buf)
}

fn generate_video_thumb(src: &Path, dst: &Path, quality: ThumbQuality) -> Option<Vec<u8>> {
    let px = quality.px();
    let src_str = src.to_str()?;
    let is_readable = std::fs::File::open(src).is_ok();

    if !is_readable && crate::backend::fs_ops::get_root_password_for_path(src_str).is_none() {
        return None;
    }

    for ss in ["00:00:01", "00:00:00"] {
        let out_bytes = if is_readable {
            std::process::Command::new("ffmpeg")
                .args([
                    "-nostdin",
                    "-y",
                    "-ss", ss,
                    "-i", src_str,
                    "-vframes", "1",
                    "-f", "image2",
                    "-vcodec", "mjpeg",
                    "pipe:1",
                ])
                .output()
                .ok()
                .and_then(|o| if o.status.success() && !o.stdout.is_empty() { Some(o.stdout) } else { None })
        } else {
            crate::backend::fs_ops::run_elevated_command_with_output_for(src_str, "ffmpeg", &[
                "-nostdin",
                "-y",
                "-ss", ss,
                "-i", src_str,
                "-vframes", "1",
                "-f", "image2",
                "-vcodec", "mjpeg",
                "pipe:1",
            ])
            .or_else(|| {
                let readable = crate::backend::fs_ops::make_file_readable_for_user(src_str, None).ok()?;
                std::process::Command::new("ffmpeg")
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
            if let Ok(img) = image::load_from_memory(&bytes) {
                let resized = resize_preserving_aspect(img, px);
                std::fs::create_dir_all(dst.parent()?).ok()?;
                let mut buf = Vec::new();
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality.jpeg_q())
                    .encode_image(&resized).ok()?;
                std::fs::write(dst, &buf).ok();
                return Some(buf);
            }
        }
    }
    None
}

fn generate_audio_thumb(src: &Path, dst: &Path, quality: ThumbQuality) -> Option<Vec<u8>> {
    let px = quality.px();
    let src_str = src.to_str()?;
    let is_readable = std::fs::File::open(src).is_ok();

    if !is_readable && crate::backend::fs_ops::get_root_password_for_path(src_str).is_none() {
        return None;
    }

    let out_bytes = if is_readable {
        std::process::Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-y",
                "-i", src_str,
                "-an",
                "-vframes", "1",
                "-f", "image2",
                "-vcodec", "mjpeg",
                "pipe:1",
            ])
            .output()
            .ok()
            .and_then(|o| if o.status.success() && !o.stdout.is_empty() { Some(o.stdout) } else { None })
    } else {
        crate::backend::fs_ops::run_elevated_command_with_output_for(src_str, "ffmpeg", &[
            "-nostdin",
            "-y",
            "-i", src_str,
            "-an",
            "-vframes", "1",
            "-f", "image2",
            "-vcodec", "mjpeg",
            "pipe:1",
        ])
    };

    if let Some(bytes) = out_bytes {
        if let Ok(img) = image::load_from_memory(&bytes) {
            let resized = resize_preserving_aspect(img, px);
            std::fs::create_dir_all(dst.parent()?).ok()?;
            let mut buf = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality.jpeg_q())
                .encode_image(&resized).ok()?;
            std::fs::write(dst, &buf).ok();
            return Some(buf);
        }
    }
    None
}

/// Aspect-ratio preserving Lanczos3 downscale (Nemo style) — eliminates quality degradation on large images
pub fn resize_preserving_aspect(img: image::DynamicImage, max_dim: u32) -> image::DynamicImage {
    let (iw, ih) = (img.width(), img.height());
    if iw == 0 || ih == 0 { return img; }

    if iw <= max_dim && ih <= max_dim {
        return img;
    }

    // High quality Lanczos3 filter — prevents aliasing and blurriness on DSLR / 4K / 8K images
    img.resize(max_dim, max_dim, image::imageops::FilterType::Lanczos3)
}

/// Cover resize + center crop
pub fn crop_to_fill(img: image::DynamicImage, tw: u32, th: u32) -> image::DynamicImage {
    let (iw, ih) = (img.width(), img.height());
    if iw == 0 || ih == 0 { return img; }

    // Scale to cover: fit en küçük kenarı hedef boyutuna
    let scale_x = tw as f64 / iw as f64;
    let scale_y = th as f64 / ih as f64;
    let scale   = scale_x.max(scale_y);

    let new_w = (iw as f64 * scale).ceil() as u32;
    let new_h = (ih as f64 * scale).ceil() as u32;

    let resized = img.resize_exact(new_w, new_h, image::imageops::FilterType::Lanczos3);

    // Merkez crop
    let cx = (new_w.saturating_sub(tw)) / 2;
    let cy = (new_h.saturating_sub(th)) / 2;
    resized.crop_imm(cx, cy, tw.min(new_w), th.min(new_h))
}

fn generate_gif_thumb(src: &Path, dst: &Path, quality: ThumbQuality) -> Option<Vec<u8>> {
    let path_str = src.to_str()?;
    let frames = crate::ui::preview_panel::load_gif_frames(path_str);
    let frame = frames.into_iter().next()?;
    let img_buf = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba)?;
    let img = image::DynamicImage::ImageRgba8(img_buf);
    let px = quality.px();
    let resized = resize_preserving_aspect(img, px);

    std::fs::create_dir_all(dst.parent()?).ok()?;
    let mut buf = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality.jpeg_q())
        .encode_image(&resized).ok()?;
    std::fs::write(dst, &buf).ok();
    Some(buf)
}

fn generate_svg_thumb(src: &Path, dst: &Path, quality: ThumbQuality) -> Option<Vec<u8>> {
    let px = quality.px();
    let src_str = src.to_str()?;
    let mut temp_svg: Option<PathBuf> = None;
    let effective_src: PathBuf = if std::fs::File::open(src).is_ok() {
        src.to_path_buf()
    } else {
        let bytes = crate::backend::fs_ops::read_file_bytes_elevated(src_str).ok()?;
        let t_svg = dst.with_extension("_tmp_elevated.svg");
        std::fs::create_dir_all(dst.parent()?).ok()?;
        std::fs::write(&t_svg, &bytes).ok()?;
        temp_svg = Some(t_svg.clone());
        t_svg
    };
    let eff_str = effective_src.to_str()?;

    // rsvg-convert dene (librsvg) — -a flag preserves aspect ratio
    let tmp = dst.with_extension("_tmp.png");
    let ok = std::process::Command::new("rsvg-convert")
        .args(["-a", "-w", &px.to_string(), "-h", &px.to_string(),
               "-o", tmp.to_str()?, eff_str])
        .status().map(|s| s.success()).unwrap_or(false);

    if ok && tmp.exists() {
        let img = image::open(&tmp).ok();
        let _ = std::fs::remove_file(&tmp);
        if let Some(ref ts) = temp_svg { let _ = std::fs::remove_file(ts); }
        let img = img?;
        let resized = resize_preserving_aspect(img, px);
        std::fs::create_dir_all(dst.parent()?).ok()?;
        let mut buf = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality.jpeg_q())
            .encode_image(&resized).ok()?;
        std::fs::write(dst, &buf).ok();
        return Some(buf);
    }

    // inkscape fallback
    let ok2 = std::process::Command::new("inkscape")
        .args(["--export-type=png",
               &format!("--export-width={}", px),
               &format!("--export-filename={}", dst.with_extension("_tmp2.png").display()),
               eff_str])
        .status().map(|s| s.success()).unwrap_or(false);
    if let Some(ref ts) = temp_svg { let _ = std::fs::remove_file(ts); }
    let tmp2 = dst.with_extension("_tmp2.png");
    if ok2 && tmp2.exists() {
        let img = image::open(&tmp2).ok()?;
        let _ = std::fs::remove_file(&tmp2);
        let resized = resize_preserving_aspect(img, px);
        std::fs::create_dir_all(dst.parent()?).ok()?;
        let mut buf = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality.jpeg_q())
            .encode_image(&resized).ok()?;
        std::fs::write(dst, &buf).ok();
        return Some(buf);
    }

    None
}

/// JPEG bytes'ı egui ColorImage'a çevir
pub fn jpeg_to_color_image(jpeg: &[u8]) -> Option<egui::ColorImage> {
    let img  = image::load_from_memory(jpeg).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize], rgba.as_raw()))
}

/// Tüm cache'i temizle
pub fn clear_cache() {
    let _ = std::fs::remove_dir_all(cache_dir());
}

pub fn cache_entry_count() -> usize {
    std::fs::read_dir(cache_dir())
        .map(|d| d.count()).unwrap_or(0)
}

/// Önceden önbelleğe alınmış veya <=2MB küçük görselden hızlıca thumbnail okur (UI thread'ini bloklamaz).
pub fn load_cached_or_small_thumb(path: &Path, tw: u32, th: u32) -> Option<image::RgbaImage> {
    let is_readable = std::fs::File::open(path).is_ok();
    if !is_readable && crate::backend::fs_ops::get_root_password_for_path(&path.to_string_lossy()).is_none() {
        return None;
    }
    let cached_dst = thumb_path(path, ThumbQuality::Low);
    if cached_dst.exists() {
        if let Ok(jpeg) = std::fs::read(&cached_dst) {
            if let Ok(dyn_img) = image::load_from_memory(&jpeg) {
                return Some(
                    dyn_img
                        .resize_to_fill(tw, th, image::imageops::FilterType::Triangle)
                        .to_rgba8(),
                );
            }
        }
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let file_len = path.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
    if file_len <= 2 * 1024 * 1024
        && matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "ico")
    {
        if let Ok(dyn_img) = image::open(path) {
            return Some(
                dyn_img
                    .resize_to_fill(tw, th, image::imageops::FilterType::Triangle)
                    .to_rgba8(),
            );
        }
    }
    None
}

/// Premultiplied BGRA8888 tamponuna tek piksel alfa harmanlar (Wayland Argb8888 uyumlu).
#[inline]
pub fn blend_bgra_pixel(buf: &mut [u8], w: usize, h: usize, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
    if a == 0 || x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
        return;
    }
    let idx = (y as usize * w + x as usize) * 4;
    if idx + 3 >= buf.len() {
        return;
    }
    let sa = a as f32 / 255.0;
    let inv = 1.0 - sa;
    let db = buf[idx] as f32;
    let dg = buf[idx + 1] as f32;
    let dr = buf[idx + 2] as f32;
    let da = buf[idx + 3] as f32;
    buf[idx] = (b as f32 * sa + db * inv).round().clamp(0.0, 255.0) as u8;
    buf[idx + 1] = (g as f32 * sa + dg * inv).round().clamp(0.0, 255.0) as u8;
    buf[idx + 2] = (r as f32 * sa + dr * inv).round().clamp(0.0, 255.0) as u8;
    buf[idx + 3] = (255.0 * sa + da * inv).round().clamp(0.0, 255.0) as u8;
}

/// Premultiplied BGRA8888 tamponuna yumuşatılmış kenarlı (anti-aliased) yuvarlatılmış dikdörtgen çizer.
pub fn draw_rounded_rect_bgra(
    buf: &mut [u8],
    w: usize,
    h: usize,
    x0: f32,
    y0: f32,
    rw: f32,
    rh: f32,
    radius: f32,
    fill: [u8; 4],
    border: Option<([u8; 4], f32)>,
) {
    let min_x = (x0.floor() as i32).max(0);
    let max_x = ((x0 + rw).ceil() as i32).min(w as i32);
    let min_y = (y0.floor() as i32).max(0);
    let max_y = ((y0 + rh).ceil() as i32).min(h as i32);
    let half_w = rw * 0.5;
    let half_h = rh * 0.5;
    let cx = x0 + half_w;
    let cy = y0 + half_h;
    let r = radius.min(half_w).min(half_h);

    for py in min_y..max_y {
        for px in min_x..max_x {
            let pxf = px as f32 + 0.5;
            let pyf = py as f32 + 0.5;
            let qx = (pxf - cx).abs() - (half_w - r);
            let qy = (pyf - cy).abs() - (half_h - r);
            let dx = qx.max(0.0);
            let dy = qy.max(0.0);
            let dist = (dx * dx + dy * dy).sqrt() + qx.max(qy).min(0.0) - r;
            let outer_cov = (0.5 - dist).clamp(0.0, 1.0);
            if outer_cov <= 0.0 {
                continue;
            }
            if fill[3] > 0 {
                let fa = (fill[3] as f32 * outer_cov).round() as u8;
                blend_bgra_pixel(buf, w, h, px, py, fill[0], fill[1], fill[2], fa);
            }
            if let Some((bcol, bw)) = border {
                if dist > -bw {
                    let inner_cov = (dist + bw + 0.5).clamp(0.0, 1.0);
                    let ba = (bcol[3] as f32 * outer_cov * inner_cov).round() as u8;
                    blend_bgra_pixel(buf, w, h, px, py, bcol[0], bcol[1], bcol[2], ba);
                }
            }
        }
    }
}

/// Wayland Drag & Drop için dosyanın gerçek thumbnail'ini veya şık simgesini 64x64 BGRA olarak üretir
pub fn generate_drag_preview_bgra(paths: &[String]) -> Option<(u32, u32, Vec<u8>)> {
    if paths.is_empty() { return None; }
    let first = &paths[0];
    let path = Path::new(first);
    let count = paths.len();
    const W: usize = 64;
    const H: usize = 64;

    let loaded_img = load_cached_or_small_thumb(path, W as u32, H as u32);

    let is_dir = path.is_dir();
    let mut bgra = vec![0u8; W * H * 4];

    if let Some(rgba) = loaded_img {
        for y in 0..H {
            for x in 0..W {
                let idx = (y * W + x) * 4;
                // Yuvarlatılmış köşeler (radius = 7)
                let rx = if x < 7 { 7 - x } else if x >= W - 7 { x - (W - 8) } else { 0 };
                let ry = if y < 7 { 7 - y } else if y >= H - 7 { y - (H - 8) } else { 0 };
                if rx * rx + ry * ry > 49 {
                    continue; // Şeffaf dış alan
                }

                // Kenarlık vurgusu
                let is_border = x == 0 || x == W - 1 || y == 0 || y == H - 1
                    || (rx * rx + ry * ry >= 36);

                if is_border {
                    bgra[idx] = 255;     // B
                    bgra[idx + 1] = 140; // G
                    bgra[idx + 2] = 160; // R
                    bgra[idx + 3] = 255; // A
                    continue;
                }

                let p = rgba.get_pixel(x as u32, y as u32);
                let a = p[3] as f32 / 255.0;
                bgra[idx] = (p[2] as f32 * a) as u8;     // B (premultiplied)
                bgra[idx + 1] = (p[1] as f32 * a) as u8; // G
                bgra[idx + 2] = (p[0] as f32 * a) as u8; // R
                bgra[idx + 3] = p[3];                    // A
            }
        }
    } else {
        // Görsel olmayan dosyalar için net, premultiplied koyu temalı dosya/klasör kartı
        let (base_b, base_g, base_r) = if is_dir {
            (40u8, 180u8, 240u8) // Amber klasör sarısı
        } else {
            (240u8, 140u8, 120u8) // Canlı mavi-gökyüzü belge tonu
        };

        for y in 0..H {
            for x in 0..W {
                let idx = (y * W + x) * 4;
                let rx = if x < 8 { 8 - x } else if x >= W - 8 { x - (W - 9) } else { 0 };
                let ry = if y < 8 { 8 - y } else if y >= H - 8 { y - (H - 9) } else { 0 };
                if rx * rx + ry * ry > 64 {
                    continue;
                }

                let is_border = x <= 1 || x >= W - 2 || y <= 1 || y >= H - 2 || (rx * rx + ry * ry >= 45);
                if is_border {
                    bgra[idx] = base_b;
                    bgra[idx + 1] = base_g;
                    bgra[idx + 2] = base_r;
                    bgra[idx + 3] = 255;
                } else {
                    // Belirgin opak koyu kart gövdesi (alpha=246)
                    let a = 246u8;
                    let r = 18u8;
                    let g = 22u8;
                    let b = 34u8;
                    let fa = a as f32 / 255.0;
                    bgra[idx] = (b as f32 * fa) as u8;
                    bgra[idx + 1] = (g as f32 * fa) as u8;
                    bgra[idx + 2] = (r as f32 * fa) as u8;
                    bgra[idx + 3] = a;
                }
            }
        }
        // Ortada belirgin vektör klasör veya belge simgesi
        if is_dir {
            draw_rounded_rect_bgra(&mut bgra, W, H, 14.0, 17.0, 16.0, 8.0, 2.5, [240, 180, 40, 255], None);
            draw_rounded_rect_bgra(&mut bgra, W, H, 14.0, 21.0, 36.0, 25.0, 4.0, [240, 180, 40, 255], None);
        } else {
            draw_rounded_rect_bgra(&mut bgra, W, H, 18.0, 13.0, 28.0, 36.0, 3.5, [235, 240, 250, 255], Some(([base_r, base_g, base_b, 255], 1.5)));
            draw_rounded_rect_bgra(&mut bgra, W, H, 23.0, 23.0, 18.0, 2.5, 1.0, [base_r, base_g, base_b, 255], None);
            draw_rounded_rect_bgra(&mut bgra, W, H, 23.0, 30.0, 14.0, 2.5, 1.0, [130, 145, 175, 255], None);
            draw_rounded_rect_bgra(&mut bgra, W, H, 23.0, 37.0, 16.0, 2.5, 1.0, [130, 145, 175, 255], None);
        }
    }

    if count > 1 {
        let cx: i32 = 50;
        let cy: i32 = 50;
        let cr: i32 = 11;
        for y in (cy - cr)..(cy + cr) {
            for x in (cx - cr)..(cx + cr) {
                if x >= 0 && x < W as i32 && y >= 0 && y < H as i32 {
                    let dx = x - cx;
                    let dy = y - cy;
                    let dist_sq = dx * dx + dy * dy;
                    if dist_sq <= cr * cr {
                        let idx = (y as usize * W + x as usize) * 4;
                        if dist_sq >= (cr - 2) * (cr - 2) {
                            bgra[idx] = 255; bgra[idx + 1] = 255; bgra[idx + 2] = 255; bgra[idx + 3] = 255;
                        } else {
                            bgra[idx] = 100; bgra[idx + 1] = 50; bgra[idx + 2] = 255; bgra[idx + 3] = 245;
                        }
                    }
                }
            }
        }
    }

    Some((W as u32, H as u32, bgra))
}
