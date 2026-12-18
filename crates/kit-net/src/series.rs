//! Deret per detik dan statistik jendela (rata-rata, simpangan baku, ambang mu - 2 sigma).

/// Batas jumlah detik yang disimpan (sekitar 24 hari); sisanya dihitung di `overflow`.
const MAX_BINS: usize = 1 << 21;

#[derive(Default, Clone, Debug)]
pub struct Bin {
    pub pkts: u64,
    pub bytes: u64,
    pub rx: u64,
    pub tx: u64,
}

#[derive(Default, Debug)]
pub struct Bins {
    pub v: Vec<Bin>,
    pub overflow: u64,
}

impl Bins {
    pub fn at(&mut self, sec: u64) -> Option<&mut Bin> {
        let s = usize::try_from(sec).ok().filter(|s| *s < MAX_BINS);
        let Some(s) = s else {
            self.overflow += 1;
            return None;
        };
        if self.v.len() <= s {
            self.v.resize(s + 1, Bin::default());
        }
        Some(&mut self.v[s])
    }
}

pub fn mbps(b: &Bin) -> f64 {
    b.bytes as f64 * 8.0 / 1e6
}

#[derive(Debug, Clone)]
pub struct Window {
    pub a: usize,
    pub b: usize,
    pub n: usize,
    pub mean: f64,
    pub sd: f64,
    pub cv: f64,
    pub thr: f64,
    pub flagged: Vec<usize>,
    pub min: (usize, f64),
    pub max: (usize, f64),
}

/// Statistik laju (Mbps) pada detik a..=b (b dipotong ke panjang deret).
/// Simpangan baku populasi; ambang = mean - 2 sd.
pub fn window(bins: &[Bin], a: usize, b: usize) -> Option<Window> {
    if bins.is_empty() || a >= bins.len() || a > b {
        return None;
    }
    let b = b.min(bins.len() - 1);
    let rates: Vec<f64> = bins[a..=b].iter().map(mbps).collect();
    let n = rates.len();
    let mean = rates.iter().sum::<f64>() / n as f64;
    let var = rates.iter().map(|r| (r - mean) * (r - mean)).sum::<f64>() / n as f64;
    let sd = var.sqrt();
    let thr = mean - 2.0 * sd;
    let flagged = rates
        .iter()
        .enumerate()
        .filter(|(_, r)| **r < thr)
        .map(|(i, _)| a + i)
        .collect();
    let mut min = (a, rates[0]);
    let mut max = (a, rates[0]);
    for (i, r) in rates.iter().enumerate() {
        if *r < min.1 {
            min = (a + i, *r);
        }
        if *r > max.1 {
            max = (a + i, *r);
        }
    }
    Some(Window {
        a,
        b,
        n,
        mean,
        sd,
        cv: if mean > 0.0 { sd / mean * 100.0 } else { 0.0 },
        thr,
        flagged,
        min,
        max,
    })
}

/// Detik pertama dan terakhir dengan laju >= `min_mbps`.
pub fn active_span(bins: &[Bin], min_mbps: f64) -> Option<(usize, usize)> {
    let first = bins.iter().position(|b| mbps(b) >= min_mbps)?;
    let last = bins.iter().rposition(|b| mbps(b) >= min_mbps)?;
    Some((first, last))
}

/// Ringkasan per menit: (indeks menit, Mbps, paket/detik, byte). Menit terakhir memakai
/// lama sebenarnya (`dur_s`), bukan 60 detik penuh.
pub fn minutes(bins: &[Bin], dur_s: f64) -> Vec<(usize, f64, f64, u64)> {
    let mut out = Vec::new();
    for (m, chunk) in bins.chunks(60).enumerate() {
        let bytes: u64 = chunk.iter().map(|b| b.bytes).sum();
        let pkts: u64 = chunk.iter().map(|b| b.pkts).sum();
        let span = (dur_s - (m * 60) as f64).clamp(1e-9, 60.0);
        out.push((
            m,
            bytes as f64 * 8.0 / 1e6 / span,
            pkts as f64 / span,
            bytes,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bins(rates_mbps: &[f64]) -> Vec<Bin> {
        rates_mbps
            .iter()
            .map(|r| Bin {
                bytes: (r * 1e6 / 8.0) as u64,
                pkts: 10,
                ..Bin::default()
            })
            .collect()
    }

    #[test]
    fn window_stats_match_hand_calculation() {
        // 9 detik 100 Mbps dan 1 detik 0 Mbps: mean 90, var = (9*100+8100)/10 = 900, sd 30
        let mut r = vec![100.0; 9];
        r.push(0.0);
        let w = window(&bins(&r), 0, 9).unwrap();
        assert!((w.mean - 90.0).abs() < 1e-6);
        assert!((w.sd - 30.0).abs() < 1e-6);
        assert!((w.thr - 30.0).abs() < 1e-6);
        assert_eq!(w.flagged, vec![9]);
        assert_eq!(w.min.0, 9);
        assert!((w.cv - 33.3333).abs() < 1e-3);
    }

    #[test]
    fn window_is_clamped_and_empty_safe() {
        assert!(window(&[], 0, 5).is_none());
        let b = bins(&[1.0, 2.0, 3.0]);
        assert!(window(&b, 5, 9).is_none());
        let w = window(&b, 1, 99).unwrap();
        assert_eq!((w.a, w.b, w.n), (1, 2, 2));
    }

    #[test]
    fn active_span_finds_edges() {
        let b = bins(&[0.0, 5.0, 20.0, 30.0, 4.0, 15.0, 0.0]);
        assert_eq!(active_span(&b, 10.0), Some((2, 5)));
        assert_eq!(active_span(&b, 99.0), None);
    }

    #[test]
    fn last_minute_uses_real_span() {
        let b = bins(&vec![8.0; 70]);
        let m = minutes(&b, 69.5);
        assert_eq!(m.len(), 2);
        assert!((m[0].1 - 8.0).abs() < 1e-6);
        assert!((m[1].1 - 8.0 * 10.0 / 9.5).abs() < 1e-3);
    }

    #[test]
    fn bins_cap_counts_overflow() {
        let mut b = Bins::default();
        assert!(b.at(3).is_some());
        assert_eq!(b.v.len(), 4);
        assert!(b.at(u64::MAX).is_none());
        assert_eq!(b.overflow, 1);
    }
}
