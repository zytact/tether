use std::fmt::Write;

use crate::health_history::HealthSample;

pub const HEIGHT: f32 = 132.0;
pub const TOP: f32 = 10.0;
pub const RIGHT: f32 = 6.0;
pub const BOTTOM: f32 = 24.0;
pub const LEFT: f32 = 34.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tick {
    pub health: u8,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub along: f32,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HealthPlot {
    pub ticks: Vec<Tick>,
    pub points: Vec<Point>,
}

impl HealthPlot {
    pub fn new(samples: &[HealthSample], width: f32) -> Option<Self> {
        let (first, last) = (samples.first()?, samples.last()?);
        let span = (last.day - first.day).num_days().max(1) as f32;
        let ticks = health_ticks(samples.iter().map(|sample| sample.health.get()).min()?);
        let low = f32::from(*ticks.first()?);
        let y = |health: u8| TOP + (100.0 - f32::from(health)) / (100.0 - low) * (HEIGHT - TOP - BOTTOM);
        let points = samples
            .iter()
            .map(|sample| {
                let along = (sample.day - first.day).num_days() as f32 / span;
                Point {
                    along,
                    x: LEFT + along * (width - LEFT - RIGHT),
                    y: y(sample.health.get()),
                }
            })
            .collect();
        Some(Self {
            ticks: ticks.into_iter().map(|health| Tick { health, y: y(health) }).collect(),
            points,
        })
    }

    pub fn line(&self) -> String {
        let mut line = String::new();
        for (index, point) in self.points.iter().enumerate() {
            let command = if index == 0 { 'M' } else { 'L' };
            write!(line, "{command} {} {} ", point.x, point.y).expect("writing to a string succeeds");
        }
        line
    }

    pub fn nearest(&self, x: f32) -> Option<usize> {
        let distance = |point: &Point| (point.x - x).abs();
        (0..self.points.len()).min_by(|a, b| distance(&self.points[*a]).total_cmp(&distance(&self.points[*b])))
    }
}

fn health_ticks(lowest: u8) -> Vec<u8> {
    let step = match 100 - lowest {
        0..15 => 5,
        15..40 => 10,
        _ => 25,
    };
    let low = lowest.saturating_sub(1) / step * step;
    (low..=100).step_by(step.into()).collect()
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::battery::WholePercent;

    const WIDTH: f32 = LEFT + RIGHT + 100.0;

    fn plot(samples: &[(u32, u8)]) -> HealthPlot {
        let samples: Vec<_> = samples
            .iter()
            .map(|(day, health)| HealthSample {
                day: NaiveDate::from_ymd_opt(2026, 9, *day).unwrap(),
                health: WholePercent::try_from(*health).unwrap(),
            })
            .collect();
        HealthPlot::new(&samples, WIDTH).unwrap()
    }

    #[test]
    fn steps_the_gridlines_so_a_small_drop_still_shows() {
        for (lowest, ticks) in [
            (91, vec![90, 95, 100]),
            (90, vec![85, 90, 95, 100]),
            (72, vec![70, 80, 90, 100]),
            (30, vec![25, 50, 75, 100]),
            (0, vec![0, 25, 50, 75, 100]),
        ] {
            assert_eq!(health_ticks(lowest), ticks);
        }
    }

    #[test]
    fn spaces_the_days_by_calendar_time_and_picks_the_nearest() {
        let plot = plot(&[(1, 100), (2, 95), (5, 90)]);
        let along: Vec<_> = plot.points.iter().map(|point| (point.along, point.x - LEFT)).collect();
        assert_eq!(along, [(0.0, 0.0), (0.25, 25.0), (1.0, 100.0)]);
        assert_eq!(plot.points[0].y, TOP);
        assert_eq!(plot.nearest(LEFT + 10.0), Some(0));
        assert_eq!(plot.nearest(LEFT + 70.0), Some(2));
    }

    #[test]
    fn has_nothing_to_draw_without_samples() {
        assert_eq!(HealthPlot::new(&[], WIDTH), None);
    }
}
