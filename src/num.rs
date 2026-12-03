//! Kayan nokta doğrulaması.
//!
//! Fiyat, hacim ve aralık hesaplarında `!(x > 0.0)` yazımı NaN'ı da reddeder ama bunu gizler.
//! Buradaki yardımcılar aynı davranışı adıyla söyler; sonsuz değerlerin geçerli sayıldığı
//! yerler için [`is_pos`]/[`is_up`], sayılmadığı yerler için [`is_pos_finite`]/[`is_range`].

/// `x > 0.0` mı? NaN'a `false` döner; sonsuz değerler kabul edilir.
#[must_use]
pub const fn is_pos(x: f64) -> bool {
    x > 0.0
}

/// `x` sonlu ve pozitif mi? NaN, sonsuz ve pozitif olmayan değerler reddedilir.
#[must_use]
pub const fn is_pos_finite(x: f64) -> bool {
    x.is_finite() && x > 0.0
}

/// `lo < hi` mı? Herhangi biri NaN'sa `false`; sonsuz değerler kabul edilir.
#[must_use]
pub const fn is_up(lo: f64, hi: f64) -> bool {
    !lo.is_nan() && !hi.is_nan() && lo < hi
}

/// `[lo, hi]` geçerli bir aralık mı? Her ikisi de sonlu ve `lo < hi`.
#[must_use]
pub const fn is_range(lo: f64, hi: f64) -> bool {
    lo.is_finite() && hi.is_finite() && lo < hi
}

// Modül genel API'nin parçası olmadığından (özel) testleri de burada kalır.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_pos_matches_not_negated_comparison() {
        for x in [
            1.0,
            1e-12,
            f64::INFINITY,
            f64::NEG_INFINITY,
            0.0,
            -0.0,
            -1.0,
            f64::NAN,
        ] {
            assert_eq!(is_pos(x), x > 0.0, "x = {x}");
        }
        assert!(is_pos(f64::INFINITY));
        assert!(!is_pos(0.0) && !is_pos(-0.0) && !is_pos(f64::NAN));
    }

    #[test]
    fn is_pos_finite_also_rejects_infinity() {
        assert!(is_pos_finite(0.5));
        assert!(!is_pos_finite(f64::INFINITY));
        assert!(!is_pos_finite(f64::NAN));
        for x in [1.0, 0.0, -1.0, f64::NAN, f64::INFINITY] {
            // Eski yazımla aynı küme: `!(x > 0.0) || !x.is_finite()` reddi, yani `x > 0.0 && x.is_finite()` kabul
            assert_eq!(is_pos_finite(x), x > 0.0 && x.is_finite(), "x = {x}");
        }
    }

    #[test]
    fn up_and_range_reject_nan_and_empty_ranges() {
        assert!(is_up(1.0, 2.0) && is_range(1.0, 2.0));
        assert!(is_up(1.0, f64::INFINITY) && !is_range(1.0, f64::INFINITY));
        assert!(!is_up(2.0, 1.0) && !is_up(1.0, 1.0) && !is_range(1.0, 1.0));
        assert!(!is_up(f64::NAN, 1.0) && !is_up(1.0, f64::NAN) && !is_range(f64::NAN, 1.0));
        // Eski yazımla aynı küme
        for (lo, hi) in [
            (1.0, 2.0),
            (2.0, 1.0),
            (1.0, 1.0),
            (f64::NAN, 1.0),
            (1.0, f64::NAN),
        ] {
            assert_eq!(is_up(lo, hi), hi > lo, "lo = {lo}, hi = {hi}");
            assert_eq!(
                is_range(lo, hi),
                (hi > lo) && hi.is_finite() && lo.is_finite(),
                "lo = {lo}, hi = {hi}"
            );
        }
    }
}
