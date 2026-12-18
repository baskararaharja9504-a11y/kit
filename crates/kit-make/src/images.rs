//! Muat gambar yang dirujuk dokumen. Hanya PNG dan JPEG dari dalam folder sumber.

use crate::model::*;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub const MAX_IMAGE: u64 = 20 << 20;
pub const MAX_TOTAL: u64 = 100 << 20;

#[derive(Debug, Clone)]
pub struct Img {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    pub w_px: u32,
    pub h_px: u32,
}

pub type ImageMap = HashMap<String, Img>;

/// Ukuran piksel dan tipe dari header berkas. `None` bila bukan PNG atau JPEG yang utuh.
pub fn probe(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    if b.len() > 24 && b.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        if &b[12..16] != b"IHDR" {
            return None;
        }
        let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]);
        let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]);
        return Some(("png", w, h)).filter(|&(_, w, h)| w > 0 && h > 0);
    }
    if b.len() > 4 && b.starts_with(&[0xff, 0xd8, 0xff]) {
        let mut i = 2usize;
        while i + 9 < b.len() {
            if b[i] != 0xff {
                i += 1;
                continue;
            }
            let m = b[i + 1];
            if m == 0xff {
                i += 1;
                continue;
            }
            if (0xd0..=0xd9).contains(&m) || m == 0x01 {
                i += 2;
                continue;
            }
            let len = usize::from(u16::from_be_bytes([b[i + 2], b[i + 3]]));
            let sof = matches!(m, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf);
            if sof {
                let h = u32::from(u16::from_be_bytes([b[i + 5], b[i + 6]]));
                let w = u32::from(u16::from_be_bytes([b[i + 7], b[i + 8]]));
                return Some(("jpeg", w, h)).filter(|&(_, w, h)| w > 0 && h > 0);
            }
            if len < 2 {
                return None;
            }
            i += 2 + len;
        }
    }
    None
}

/// Muat satu gambar dengan semua pemeriksaan keamanan. `base` adalah folder acuan
/// (folder sumber, atau folder profil untuk logo); berkas harus berada di dalamnya.
pub fn load_one(path: &str, base: &Path) -> Result<Img, String> {
    if path.contains("://") || path.starts_with("data:") {
        return Err(format!("remote or inline image not supported: {path}"));
    }
    let full = base.join(path);
    let canon = fs::canonicalize(&full).map_err(|_| format!("image not found: {path}"))?;
    let root = fs::canonicalize(base).map_err(|_| "source folder not readable".to_string())?;
    if !canon.starts_with(&root) {
        return Err(format!("image outside the source folder: {path}"));
    }
    let meta = fs::metadata(&canon).map_err(|_| format!("image not readable: {path}"))?;
    if !meta.is_file() || meta.len() > MAX_IMAGE {
        return Err(format!("image is not a regular file under 20 MB: {path}"));
    }
    let bytes = fs::read(&canon).map_err(|_| format!("image not readable: {path}"))?;
    let (ext, w, h) =
        probe(&bytes).ok_or_else(|| format!("image must be PNG or JPEG (valid header): {path}"))?;
    if w > 100_000 || h > 100_000 {
        return Err(format!("image dimensions too large: {path}"));
    }
    Ok(Img {
        bytes,
        ext,
        w_px: w,
        h_px: h,
    })
}

/// Muat semua gambar dokumen; masalah menjadi diagnosis fatal M1.
pub fn load(doc: &Doc, base: &Path) -> (ImageMap, Vec<Diag>) {
    let mut map = ImageMap::new();
    let mut diags = Vec::new();
    let mut total = 0u64;
    fn visit(
        nodes: &[Node],
        base: &Path,
        map: &mut ImageMap,
        diags: &mut Vec<Diag>,
        total: &mut u64,
    ) {
        for n in nodes {
            match &n.block {
                Block::Figure(f) if !map.contains_key(&f.path) => match load_one(&f.path, base) {
                    Ok(img) => {
                        *total += img.bytes.len() as u64;
                        if *total > MAX_TOTAL {
                            diags.push(Diag::fatal("M1", n.line, "images exceed 100 MB in total"));
                            return;
                        }
                        map.insert(f.path.clone(), img);
                    }
                    Err(m) => diags.push(Diag::fatal("M1", n.line, m)),
                },
                Block::List { items, .. } => {
                    for it in items {
                        visit(it, base, map, diags, total);
                    }
                }
                Block::Quote(inner) => visit(inner, base, map, diags, total),
                _ => {}
            }
        }
    }
    visit(&doc.blocks, base, &mut map, &mut diags, &mut total);
    (map, diags)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut v = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&w.to_be_bytes());
        v.extend_from_slice(&h.to_be_bytes());
        v.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
        v
    }

    #[test]
    fn probes_png_and_jpeg() {
        assert_eq!(probe(&png(120, 80)), Some(("png", 120, 80)));
        let jpeg = [
            0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 11, 8, 0, 50, 0, 70, 3, 1, 0x22, 0,
        ];
        assert_eq!(probe(&jpeg), Some(("jpeg", 70, 50)));
        assert_eq!(probe(b"GIF89a....................."), None);
        assert_eq!(probe(&png(0, 5)), None);
        assert_eq!(probe(&[0xff, 0xd8, 0xff]), None);
    }

    #[test]
    fn rejects_remote_missing_and_escaping_paths() {
        let dir = std::env::temp_dir().join(format!("kit-img-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("sub/a.png"), png(10, 10)).unwrap();
        fs::write(dir.join("../kit-img-outside.png"), png(10, 10)).unwrap();
        fs::write(dir.join("sub/t.txt"), b"hello").unwrap();
        assert!(load_one("sub/a.png", &dir).is_ok());
        assert!(load_one("https://x.id/a.png", &dir)
            .unwrap_err()
            .contains("remote"));
        assert!(load_one("nope.png", &dir)
            .unwrap_err()
            .contains("not found"));
        assert!(load_one("../kit-img-outside.png", &dir)
            .unwrap_err()
            .contains("outside"));
        assert!(load_one("sub/t.txt", &dir)
            .unwrap_err()
            .contains("PNG or JPEG"));
        let _ = fs::remove_file(dir.join("../kit-img-outside.png"));
        let _ = fs::remove_dir_all(&dir);
    }
}
