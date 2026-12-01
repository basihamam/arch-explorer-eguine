// src/backend/diff.rs
// İki metin/kod dosyası arasında hızlı satır bazlı LCS karşılaştırma (Diff) motoru

use std::fs::File;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffKind {
    Same,
    Added,
    Removed,
}

#[derive(Debug, Clone)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub left_no: Option<usize>,
    pub right_no: Option<usize>,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct DiffResult {
    pub left_path: String,
    pub right_path: String,
    pub lines: Vec<DiffLine>,
    pub added: usize,
    pub removed: usize,
    pub same: usize,
    pub truncated: bool,
    pub error: Option<String>,
}

const MAX_DIFF_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_LCS_LINES: usize = 1500;

fn read_text_lines(path: &str) -> Result<(Vec<String>, bool), String> {
    let p = Path::new(path);
    let meta = std::fs::metadata(p).map_err(|e| format!("{}: {}", path, e))?;
    if meta.is_dir() {
        return Err(format!("{} bir klasördür, yalnızca dosyalar karşılaştırılabilir", path));
    }

    let truncated_bytes = meta.len() > MAX_DIFF_FILE_BYTES;
    let f = File::open(p).map_err(|e| format!("{}: {}", path, e))?;
    let mut buf = Vec::with_capacity((meta.len().min(MAX_DIFF_FILE_BYTES)) as usize);
    f.take(MAX_DIFF_FILE_BYTES)
        .read_to_end(&mut buf)
        .map_err(|e| format!("{}: {}", path, e))?;

    if buf.iter().take(8192).any(|&b| b == 0) {
        return Err(format!("{} ikili (binary) dosya gibi görünüyor", path));
    }

    let text = String::from_utf8(buf)
        .map_err(|_| format!("{} geçerli UTF-8 metin dosyası değil", path))?;
    let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    let truncated_lines = lines.len() > MAX_LCS_LINES;
    if truncated_lines {
        lines.truncate(MAX_LCS_LINES);
    }
    Ok((lines, truncated_bytes || truncated_lines))
}

pub fn compute_text_diff(left_path: &str, right_path: &str) -> DiffResult {
    let left_res = read_text_lines(left_path);
    let right_res = read_text_lines(right_path);

    let (left_lines, right_lines, truncated) = match (left_res, right_res) {
        (Ok((l, tl)), Ok((r, tr))) => (l, r, tl || tr),
        (Err(e), _) | (_, Err(e)) => {
            return DiffResult {
                left_path: left_path.to_string(),
                right_path: right_path.to_string(),
                lines: Vec::new(),
                added: 0,
                removed: 0,
                same: 0,
                truncated: false,
                error: Some(e),
            };
        }
    };

    diff_line_slices(left_path, right_path, &left_lines, &right_lines, truncated)
}

pub fn diff_line_slices(
    left_path: &str,
    right_path: &str,
    left: &[String],
    right: &[String],
    truncated: bool,
) -> DiffResult {
    let n = left.len();
    let m = right.len();
    let stride = m + 1;
    let mut dp = vec![0u32; (n + 1) * stride];

    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * stride + j] = if left[i] == right[j] {
                dp[(i + 1) * stride + (j + 1)] + 1
            } else {
                dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
            };
        }
    }

    let mut out = Vec::with_capacity(n + m);
    let (mut i, mut j) = (0usize, 0usize);
    let (mut added, mut removed, mut same) = (0usize, 0usize, 0usize);

    while i < n && j < m {
        if left[i] == right[j] {
            out.push(DiffLine {
                kind: DiffKind::Same,
                left_no: Some(i + 1),
                right_no: Some(j + 1),
                text: left[i].clone(),
            });
            same += 1;
            i += 1;
            j += 1;
        } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
            out.push(DiffLine {
                kind: DiffKind::Removed,
                left_no: Some(i + 1),
                right_no: None,
                text: left[i].clone(),
            });
            removed += 1;
            i += 1;
        } else {
            out.push(DiffLine {
                kind: DiffKind::Added,
                left_no: None,
                right_no: Some(j + 1),
                text: right[j].clone(),
            });
            added += 1;
            j += 1;
        }
    }

    while i < n {
        out.push(DiffLine {
            kind: DiffKind::Removed,
            left_no: Some(i + 1),
            right_no: None,
            text: left[i].clone(),
        });
        removed += 1;
        i += 1;
    }

    while j < m {
        out.push(DiffLine {
            kind: DiffKind::Added,
            left_no: None,
            right_no: Some(j + 1),
            text: right[j].clone(),
        });
        added += 1;
        j += 1;
    }

    DiffResult {
        left_path: left_path.to_string(),
        right_path: right_path.to_string(),
        lines: out,
        added,
        removed,
        same,
        truncated,
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_compute_text_diff_add_remove_same() {
        let uniq = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("aex_diff_test_{}", uniq));
        std::fs::create_dir_all(&dir).unwrap();

        let f1 = dir.join("left.txt");
        let f2 = dir.join("right.txt");
        std::fs::write(&f1, "alpha\nbeta\ngamma\n").unwrap();
        std::fs::write(&f2, "alpha\ndelta\ngamma\nepsilon\n").unwrap();

        let res = compute_text_diff(&f1.to_string_lossy(), &f2.to_string_lossy());
        assert!(res.error.is_none());
        assert_eq!(res.same, 2);    // alpha, gamma
        assert_eq!(res.removed, 1); // beta
        assert_eq!(res.added, 2);   // delta, epsilon

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_compute_text_diff_rejects_binary() {
        let uniq = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("aex_diff_bin_test_{}", uniq));
        std::fs::create_dir_all(&dir).unwrap();

        let f1 = dir.join("a.bin");
        let f2 = dir.join("b.txt");
        std::fs::write(&f1, [0u8, 1, 2, 3]).unwrap();
        std::fs::write(&f2, "hello").unwrap();

        let res = compute_text_diff(&f1.to_string_lossy(), &f2.to_string_lossy());
        assert!(res.error.is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
