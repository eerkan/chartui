//! Statistics: Pearson correlation.

/// Pearson correlation of the log returns of two price series (`-1.0..=1.0`).
#[must_use]
pub fn correlation(a: &[f64], b: &[f64]) -> Option<f64> {
    let n = a.len().min(b.len());
    if n < 6 {
        return None;
    }
    let a = &a[a.len() - n..];
    let b = &b[b.len() - n..];
    let mut ra = Vec::with_capacity(n - 1);
    let mut rb = Vec::with_capacity(n - 1);
    for i in 1..n {
        if a[i - 1] > 0.0 && a[i] > 0.0 && b[i - 1] > 0.0 && b[i] > 0.0 {
            ra.push((a[i] / a[i - 1]).ln());
            rb.push((b[i] / b[i - 1]).ln());
        }
    }
    let m = ra.len();
    if m < 5 {
        return None;
    }
    let ma = ra.iter().sum::<f64>() / m as f64;
    let mb = rb.iter().sum::<f64>() / m as f64;
    let mut num = 0.0;
    let mut da = 0.0;
    let mut db = 0.0;
    for i in 0..m {
        let xa = ra[i] - ma;
        let xb = rb[i] - mb;
        num += xa * xb;
        da += xa * xa;
        db += xb * xb;
    }
    let denom = (da * db).sqrt();
    (denom > 1e-12).then_some((num / denom).clamp(-1.0, 1.0))
}
