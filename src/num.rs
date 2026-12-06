//! Floating-point validation.
//!
//! In price, volume and range calculations the `!(x > 0.0)` form also rejects NaN but hides it.
//! The helpers here state the same behavior by name; [`is_pos`]/[`is_up`] where infinities count
//! as valid, [`is_pos_finite`]/[`is_range`] where they do not.

/// Is `x > 0.0`? Returns `false` for NaN; infinities are accepted.
#[must_use]
pub const fn is_pos(x: f64) -> bool {
    x > 0.0
}

/// Is `x` finite and positive? NaN, infinities and non-positive values are rejected.
#[must_use]
pub const fn is_pos_finite(x: f64) -> bool {
    x.is_finite() && x > 0.0
}

/// Is `lo < hi`? `false` if either is NaN; infinities are accepted.
#[must_use]
pub const fn is_up(lo: f64, hi: f64) -> bool {
    !lo.is_nan() && !hi.is_nan() && lo < hi
}

/// Is `[lo, hi]` a valid range? Both finite and `lo < hi`.
#[must_use]
pub const fn is_range(lo: f64, hi: f64) -> bool {
    lo.is_finite() && hi.is_finite() && lo < hi
}

// The module is private (not part of the public API), so its tests stay here too.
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
            // Same set as the old form: `!(x > 0.0) || !x.is_finite()` rejects, i.e.
            // `x > 0.0 && x.is_finite()` accepts
            assert_eq!(is_pos_finite(x), x > 0.0 && x.is_finite(), "x = {x}");
        }
    }

    #[test]
    fn up_and_range_reject_nan_and_empty_ranges() {
        assert!(is_up(1.0, 2.0) && is_range(1.0, 2.0));
        assert!(is_up(1.0, f64::INFINITY) && !is_range(1.0, f64::INFINITY));
        assert!(!is_up(2.0, 1.0) && !is_up(1.0, 1.0) && !is_range(1.0, 1.0));
        assert!(!is_up(f64::NAN, 1.0) && !is_up(1.0, f64::NAN) && !is_range(f64::NAN, 1.0));
        // Same set as the old form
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
