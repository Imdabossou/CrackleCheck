//! Turns readings of the card's playback position into an estimate of lost packets.

/// Length of the windows a measurement is split into, in seconds.
pub const WINDOW: f64 = 5.0;

/// Largest error that is still believable as an ordinary difference between two clocks.
const CLOCK_PPM: f64 = 150.0;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Verdict {
    Clean,
    Clock,
    SomeLoss,
    Bad,
    Unclear,
}

pub struct Estimate {
    /// Lost packets per second over the whole measurement.
    pub lost: f64,
    /// How far the measured rate is from the nominal one.
    pub ppm: f64,
    /// Lost packets per second in each window.
    pub windows: Vec<f64>,
}

/// Fits (seconds, samples) readings and compares the rate with the nominal one.
pub fn estimate(points: &[(f64, u64)], rate: f64, samples_per_packet: f64) -> Option<Estimate> {
    let (first, last) = (points.first()?, points.last()?);
    // Full windows only, as short ones are noisier. Readings end just short of the full time.
    let count = ((last.0 - first.0) / WINDOW + 0.05) as usize;
    if count < 3 || points.windows(2).any(|w| w[1].1 < w[0].1) {
        return None;
    }
    let excess = |p: &[(f64, u64)]| Some(slope(p)? - rate);
    let mut windows = Vec::new();
    for i in 0..count {
        let start = first.0 + i as f64 * WINDOW;
        let part: Vec<_> = points.iter().copied().filter(|p| p.0 >= start && p.0 < start + WINDOW).collect();
        // Too few readings means the computer was too busy to measure properly.
        if part.len() < 100 {
            return None;
        }
        windows.push(excess(&part)? / samples_per_packet);
    }
    let total = excess(points)?;
    Some(Estimate { lost: total / samples_per_packet, ppm: total / rate * 1e6, windows })
}

/// Least-squares slope, in samples per second.
fn slope(points: &[(f64, u64)]) -> Option<f64> {
    let (t0, h0) = *points.first()?;
    let n = points.len() as f64;
    let at = |p: &(f64, u64)| (p.0 - t0, (p.1 - h0) as f64);
    let (st, sh) = points.iter().map(at).fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
    let (mt, mh) = (st / n, sh / n);
    let (top, bottom) =
        points.iter().map(at).fold((0.0, 0.0), |s, (t, h)| (s.0 + (t - mt) * (h - mh), s.1 + (t - mt).powi(2)));
    (bottom > 0.0).then_some(top / bottom)
}

impl Estimate {
    /// Whether every window reads about the same. A clock difference does, but
    /// packets lost at random vary by about the square root of their number.
    fn steady(&self) -> bool {
        let n = self.windows.len() as f64;
        let mean = self.windows.iter().sum::<f64>() / n;
        let spread = (self.windows.iter().map(|w| (w - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
        spread < (0.3 * (self.lost.abs() / WINDOW).sqrt()).max(0.15)
    }

    pub fn verdict(&self) -> Verdict {
        let believable_clock = self.ppm.abs() <= CLOCK_PPM;
        match (self.steady(), self.lost) {
            (_, l) if l >= 3.0 && !believable_clock => Verdict::Bad,
            (true, l) if believable_clock && l.abs() < 0.3 => Verdict::Clean,
            (true, _) if believable_clock => Verdict::Clock,
            (_, l) if l >= 0.3 => Verdict::SomeLoss,
            _ => Verdict::Unclear,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 30 s of readings every 4 ms from a high-speed card at 48 kHz, which moves
    /// in 1 ms steps, has a clock error and asks again for each lost packet.
    fn card(ppm: f64, losses: &[f64]) -> Estimate {
        let points: Vec<(f64, u64)> = (0..7500)
            .map(|i| {
                let t = i as f64 * 0.00401;
                let lost = losses.iter().filter(|l| **l <= t).count() as f64;
                let played = 48000.0 * (1.0 + ppm / 1e6) * t + 6.0 * lost;
                (t, (played / 48.0).floor() as u64 * 48)
            })
            .collect();
        estimate(&points, 48000.0, 6.0).unwrap()
    }

    /// Repeatable random moments, `per_second` on average.
    fn random_losses(per_second: f64) -> Vec<f64> {
        let (mut t, mut seed, mut out) = (0.0, 7u64, Vec::new());
        while t < 31.0 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let r = ((seed >> 33) as f64 + 1.0) / (1u64 << 31) as f64;
            t += -r.ln() / per_second;
            out.push(t);
        }
        out
    }

    #[test]
    fn a_good_card_is_clean() {
        assert_eq!(card(0.0, &[]).verdict(), Verdict::Clean);
        assert_eq!(card(-14.0, &[]).verdict(), Verdict::Clean);
    }

    #[test]
    fn a_steady_clock_error_is_not_called_loss() {
        let e = card(100.0, &[]);
        assert!((e.lost - 0.8).abs() < 0.05, "{}", e.lost);
        assert_eq!(e.verdict(), Verdict::Clock);
        assert_eq!(card(-100.0, &[]).verdict(), Verdict::Clock);
    }

    #[test]
    fn random_loss_is_found() {
        let e = card(0.0, &random_losses(10.0));
        assert!((e.lost - 10.0).abs() < 2.5, "{}", e.lost);
        assert_eq!(e.verdict(), Verdict::Bad);
        assert_eq!(card(0.0, &random_losses(1.2)).verdict(), Verdict::SomeLoss);
    }

    #[test]
    fn a_single_burst_is_not_called_clean() {
        let burst: Vec<f64> = (0..8).map(|i| 12.0 + i as f64 * 0.01).collect();
        assert_ne!(card(0.0, &burst).verdict(), Verdict::Clean);
    }

    #[test]
    fn only_full_windows_count() {
        let windows = |s: f64| {
            let p: Vec<(f64, u64)> = (0..(s * 250.0) as u64).map(|i| (i as f64 * 0.004, i * 192)).collect();
            estimate(&p, 48000.0, 6.0).unwrap().windows.len()
        };
        assert_eq!((windows(15.0), windows(18.0), windows(30.0)), (3, 3, 6));
    }

    #[test]
    fn a_restart_or_a_gap_gives_no_result() {
        let mut p: Vec<(f64, u64)> = (0..7500).map(|i| (i as f64 * 0.004, i * 192)).collect();
        p[4000].1 = 0;
        assert!(estimate(&p, 48000.0, 6.0).is_none());
        let gap: Vec<(f64, u64)> =
            (0..7500).filter(|i| !(2500..3700).contains(i)).map(|i| (i as f64 * 0.004, i * 192)).collect();
        assert!(estimate(&gap, 48000.0, 6.0).is_none());
        assert!(estimate(&[], 48000.0, 6.0).is_none());
    }
}
