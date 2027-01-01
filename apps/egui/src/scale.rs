//! Axes and what is drawn along them, without a window.

/// The part of a shift axis on screen. The high shift is on the left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub left: f64,
    pub right: f64,
}

/// Nobody needs to see less than this, and `f32` coordinates would run out.
const NARROWEST_PPM: f64 = 0.002;

impl Span {
    #[must_use]
    pub fn new(a: f64, b: f64) -> Self {
        Self { left: a.max(b), right: a.min(b) }
    }
    #[must_use]
    pub fn width(self) -> f64 {
        (self.left - self.right).max(1e-9)
    }
    /// Shift at a fraction of the way from the left.
    #[must_use]
    pub fn at(self, fraction: f64) -> f64 {
        self.left - fraction * self.width()
    }
    #[must_use]
    pub fn fraction(self, ppm: f64) -> f64 {
        (self.left - ppm) / self.width()
    }
    #[must_use]
    pub fn contains(self, ppm: f64) -> bool {
        ppm <= self.left && ppm >= self.right
    }
    /// Show `factor` times as much, with `about` staying where it is.
    #[must_use]
    pub fn zoomed(self, about: f64, factor: f64, full: Self) -> Self {
        let width = (self.width() * factor).clamp(NARROWEST_PPM, full.width());
        let left = about + self.fraction(about) * width;
        Self { left, right: left - width }.within(full)
    }
    #[must_use]
    pub fn shifted(self, ppm: f64, full: Self) -> Self {
        Self { left: self.left + ppm, right: self.right + ppm }.within(full)
    }
    /// The same width, moved to lie inside `full`.
    #[must_use]
    pub fn within(self, full: Self) -> Self {
        let width = self.width().clamp(NARROWEST_PPM, full.width());
        let left = (self.left).min(full.left).max(full.right + width);
        Self { left, right: left - width }
    }
}

/// Round positions along an axis.
#[derive(Debug, Clone, PartialEq)]
pub struct Ticks {
    pub major: Vec<f64>,
    pub minor: Vec<f64>,
    /// Decimals the labels need.
    pub decimals: usize,
}

/// Round positions between `lo` and `hi`, with about `count` labels.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_sign_loss)]
pub fn ticks(lo: f64, hi: f64, count: f64) -> Ticks {
    let rough = (hi - lo).max(1e-9) / count.max(1.0);
    let power = 10f64.powf(rough.log10().floor());
    let (step, parts) = match rough / power {
        r if r <= 1.0 => (power, 5),
        r if r <= 2.0 => (2.0 * power, 4),
        r if r <= 5.0 => (5.0 * power, 5),
        _ => (10.0 * power, 5),
    };
    let fine = step / f64::from(parts);
    let (first, last) = ((lo / fine).ceil() as i64, (hi / fine).floor() as i64);
    let (mut major, mut minor) = (Vec::new(), Vec::new());
    for i in first..=last {
        if i % i64::from(parts) == 0 { &mut major } else { &mut minor }.push(i as f64 * fine);
    }
    Ticks { major, minor, decimals: (-(step * 1.000_001).log10().floor()).max(0.0) as usize }
}

/// The local maximum of `|real|` that a click at point `k` means: the tallest within `reach`.
#[must_use]
pub fn nearest_peak(real: &[f64], k: usize, reach: usize) -> Option<usize> {
    let (from, to) = (k.saturating_sub(reach).max(1), (k + reach + 1).min(real.len().checked_sub(1)?));
    (from..to)
        .filter(|&i| {
            let (a, b, c) = (real[i - 1].abs(), real[i].abs(), real[i + 1].abs());
            b >= a && b >= c && (b > a || b > c)
        })
        .max_by(|&a, &b| real[a].abs().total_cmp(&real[b].abs()))
}

/// The running integral over points `lo..=hi`, at `steps + 1` places evenly apart.
///
/// Uses the engine's own sloping baseline (`integrate_region_with_bias_slope`), so that the last
/// value divided by the points per ppm is the area the engine reports.
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn running_integral(
    real: &[f64],
    (lo, hi): (usize, usize),
    (bias, slope): (f64, f64),
    largest: f64,
    steps: usize,
) -> Vec<f64> {
    if hi >= real.len() || lo >= hi || steps == 0 {
        return Vec::new();
    }
    let part = &real[lo..=hi];
    let (min, max) = part.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    let unit = (max - min).max(0.05 * largest).max(1e-9);
    let b0 = part[0] - bias * unit * 0.5;
    let b1 = part[part.len() - 1] - part[0] + slope * unit * 0.5;
    let count = (hi - lo) as f64;
    let above = |i: usize| part[i] - (b0 + b1 * i as f64 / count);
    let mut sums = Vec::with_capacity(part.len());
    let mut sum = 0.0;
    sums.push(0.0);
    for i in 1..part.len() {
        sum += 0.5 * (above(i - 1) + above(i));
        sums.push(sum);
    }
    let at = |x: f64| {
        let i = (x as usize).min(sums.len() - 2);
        sums[i] + (x - i as f64) * (sums[i + 1] - sums[i])
    };
    (0..=steps).map(|s| at(s as f64 / steps as f64 * count)).collect()
}

/// Height of one fitted line at `ppm`.
#[must_use]
pub fn line_shape(p: &nmr_dsp::deconv::DeconvPeak, ppm: f64) -> f64 {
    let x = (ppm - p.center_ppm) / p.fwhm_ppm.max(1e-9);
    let lorentz = 1.0 / (1.0 + 4.0 * x * x);
    let gauss = (-4.0 * std::f64::consts::LN_2 * x * x).exp();
    p.amplitude * (p.eta * lorentz + (1.0 - p.eta) * gauss)
}

/// `1H` as it is written.
#[must_use]
pub fn nucleus(raw: &str) -> String {
    let digits = [
        '\u{2070}', '\u{b9}', '\u{b2}', '\u{b3}', '\u{2074}', '\u{2075}', '\u{2076}', '\u{2077}', '\u{2078}',
        '\u{2079}',
    ];
    raw.chars().map(|c| c.to_digit(10).map_or(c, |d| digits[d as usize])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: Span = Span { left: 12.0, right: -1.0 };

    #[test]
    fn zooming_keeps_the_shift_under_the_pointer() {
        let s = FULL.zoomed(7.26, 0.25, FULL);
        assert!((s.width() - 13.0 / 4.0).abs() < 1e-9);
        assert!((s.fraction(7.26) - FULL.fraction(7.26)).abs() < 1e-9);
        assert_eq!(s.zoomed(7.0, 100.0, FULL), FULL);
    }

    #[test]
    fn panning_stops_at_the_end_of_the_spectrum() {
        let s = Span::new(3.0, 2.0);
        assert_eq!(s.shifted(100.0, FULL), Span::new(12.0, 11.0));
        assert_eq!(s.shifted(-100.0, FULL), Span::new(0.0, -1.0));
    }

    #[test]
    fn labels_are_round_numbers() {
        let t = ticks(-0.5, 12.3, 13.0);
        assert_eq!((t.major.first(), t.major.last(), t.decimals), (Some(&0.0), Some(&12.0), 0));
        let t = ticks(7.2, 7.3, 8.0);
        assert_eq!(t.decimals, 2);
        assert!(t.major.iter().any(|v| (v - 7.26).abs() < 1e-9), "{t:?}");
    }

    #[test]
    fn a_click_finds_the_top_beside_it() {
        let real = [0.0, 1.0, 5.0, 1.0, 0.0, 2.0, 0.0, 0.0];
        assert_eq!(nearest_peak(&real, 3, 1), Some(2));
        assert_eq!(nearest_peak(&real, 4, 1), Some(5));
        assert_eq!(nearest_peak(&real, 4, 4), Some(2));
        assert_eq!(nearest_peak(&[], 0, 3), None);
    }

    #[test]
    fn integral_ends_at_the_area_over_the_chord() {
        let real = [1.0, 1.0, 4.0, 1.0, 1.0];
        let sums = running_integral(&real, (0, 4), (0.0, 0.0), 4.0, 4);
        assert_eq!(sums, [0.0, 0.0, 1.5, 3.0, 3.0]);
    }
}
