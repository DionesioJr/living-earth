const ZOOM_WEIGHT: f64 = 1.4;

#[derive(Clone)]
pub struct ZoomPath {
    distance: f64,
    start_width: f64,
    end_width: f64,
    start_angle: f64,
    pub length: f64,
}

impl ZoomPath {
    pub fn new(distance: f64, start_width: f64, end_width: f64) -> Self {
        let pan = ZOOM_WEIGHT * ZOOM_WEIGHT * distance;
        if pan < start_width.min(end_width) * 1.0e-6 {
            return Self {
                distance: 0.0,
                start_width,
                end_width,
                start_angle: 0.0,
                length: (end_width / start_width).ln().abs() / ZOOM_WEIGHT,
            };
        }
        let growth = end_width * end_width - start_width * start_width;
        let start_angle = -((growth + pan * pan) / (2.0 * start_width * pan)).asinh();
        let end_angle = -((growth - pan * pan) / (2.0 * end_width * pan)).asinh();
        Self {
            distance,
            start_width,
            end_width,
            start_angle,
            length: (end_angle - start_angle) / ZOOM_WEIGHT,
        }
    }

    pub fn at(&self, progress: f64) -> (f64, f64) {
        if self.distance == 0.0 {
            let ratio = self.end_width / self.start_width;
            return (progress, self.start_width * ratio.powf(progress));
        }
        if progress >= 1.0 {
            return (1.0, self.end_width);
        }
        let travelled = ZOOM_WEIGHT * self.length * progress;
        let spread = (travelled + self.start_angle).cosh();
        let moved = self.start_width * travelled.sinh() / (ZOOM_WEIGHT * ZOOM_WEIGHT * spread);
        (
            (moved / self.distance).clamp(0.0, 1.0),
            self.start_width * self.start_angle.cosh() / spread,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connects_both_ends_without_jumps() {
        for (distance, start, end) in [
            (4.5e12, 2.0e7, 7.0e7),
            (3.8e8, 2.0e4, 5.0e6),
            (1.0e6, 1.0e5, 1.0e5),
            (1.5e11, 1.1e13, 2.0e7),
        ] {
            let path = ZoomPath::new(distance, start, end);
            let (first, width) = path.at(0.0);
            assert!(first.abs() < 1e-9 && (width / start - 1.0).abs() < 1e-6);
            let (last, width) = path.at(1.0 - 1e-9);
            assert!((last - 1.0).abs() < 1e-4, "{last}");
            assert!((width / end - 1.0).abs() < 1e-4, "{width}");
            let mut previous = path.at(0.0);
            for step in 1..=1000 {
                let current = path.at(f64::from(step) / 1000.0);
                let pan = (current.0 - previous.0) * distance;
                assert!(pan >= -1e-3 * distance && pan < previous.1.max(current.1) * 0.1);
                previous = current;
            }
        }
    }

    #[test]
    fn pure_zoom_is_geometric() {
        let path = ZoomPath::new(0.0, 100.0, 10_000.0);
        assert!((path.at(0.5).1 - 1000.0).abs() < 1e-6);
    }
}
