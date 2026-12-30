//! Time-domain stereo metering: loudness, peak, VU, correlation, the waveform
//! history and the oscilloscope trigger.

use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, TAU};

use loudness::KWeighting;

use crate::SILENCE_DB;

pub const COLUMNS_PER_SECOND: u32 = 100;
pub const HISTORY: usize = 2_400;
/// The level, in dBFS of a sine's peak, that reads 0 VU.
pub const VU_REFERENCE_DB: f32 = -18.0;

const BLOCKS_PER_SECOND: u32 = 10;
const MOMENTARY_BLOCKS: usize = 4;
const SHORT_BLOCKS: usize = 30;
const PEAK_FALL_DB_PER_SECOND: f32 = 20.0;
const VU_SECONDS: f32 = 0.065;
const CORRELATION_SECONDS: f32 = 0.3;
const LOW_HZ: f32 = 250.0;
const HIGH_HZ: f32 = 2_500.0;
const QUIET: f32 = 1e-4;

/// One slice of the waveform: its extremes and its energy in three bands.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Column {
    pub min: f32,
    pub max: f32,
    pub bands: [f32; 3],
}

#[derive(Default)]
pub struct Meters {
    rate: u32,
    weighting: Option<[KWeighting; 2]>,
    block_energy: f64,
    block_len: u32,
    blocks: VecDeque<f64>,
    peak: [f32; 2],
    vu: [f32; 2],
    products: [f32; 3],
    low: f32,
    below_high: f32,
    column: Column,
    column_len: u32,
    columns: VecDeque<Column>,
}

fn pole(hz: f32, rate: u32) -> f32 {
    1.0 - (-TAU * hz / rate as f32).exp()
}

fn db(amplitude: f32) -> f32 {
    if amplitude > 0.0 {
        (20.0 * amplitude.log10()).max(SILENCE_DB)
    } else {
        SILENCE_DB
    }
}

impl Meters {
    pub fn process(&mut self, rate: u32, left: &[f32], right: &[f32]) {
        if rate == 0 {
            return;
        }
        if rate != self.rate {
            *self = Self {
                rate,
                weighting: Some([KWeighting::new(rate), KWeighting::new(rate)]),
                ..Self::default()
            };
        }
        let vu = 1.0 - (-1.0 / (VU_SECONDS * rate as f32)).exp();
        let correlation = 1.0 - (-1.0 / (CORRELATION_SECONDS * rate as f32)).exp();
        let (low, high) = (pole(LOW_HZ, rate), pole(HIGH_HZ, rate));
        let fall = 10f32.powf(-PEAK_FALL_DB_PER_SECOND / 20.0 / rate as f32);
        let block = (rate / BLOCKS_PER_SECOND).max(1);
        let column = (rate / COLUMNS_PER_SECOND).max(1);

        for (&l, &r) in left.iter().zip(right) {
            if let Some([wl, wr]) = &mut self.weighting {
                let (a, b) = (wl.run(f64::from(l)), wr.run(f64::from(r)));
                self.block_energy += a * a + b * b;
            }
            self.block_len += 1;
            if self.block_len >= block {
                if self.blocks.len() == SHORT_BLOCKS {
                    self.blocks.pop_front();
                }
                self.blocks
                    .push_back(self.block_energy / f64::from(self.block_len));
                (self.block_energy, self.block_len) = (0.0, 0);
            }

            for (channel, sample) in [l, r].into_iter().enumerate() {
                self.peak[channel] = (self.peak[channel] * fall).max(sample.abs());
                self.vu[channel] += (sample.abs() - self.vu[channel]) * vu;
            }
            for (slot, product) in self.products.iter_mut().zip([l * r, l * l, r * r]) {
                *slot += (product - *slot) * correlation;
            }

            let mono = (l + r) / 2.0;
            self.low += (mono - self.low) * low;
            self.below_high += (mono - self.below_high) * high;
            let bands = [self.low, self.below_high - self.low, mono - self.below_high];
            if self.column_len == 0 {
                self.column = Column {
                    min: mono,
                    max: mono,
                    bands: [0.0; 3],
                };
            }
            self.column.min = self.column.min.min(mono);
            self.column.max = self.column.max.max(mono);
            for (energy, band) in self.column.bands.iter_mut().zip(bands) {
                *energy += band * band;
            }
            self.column_len += 1;
            if self.column_len >= column {
                if self.columns.len() == HISTORY {
                    self.columns.pop_front();
                }
                self.columns.push_back(self.column);
                self.column_len = 0;
            }
        }
    }

    /// Lets every meter fall as it would while nothing is playing.
    pub fn silence(&mut self, seconds: f32) {
        const CHUNK: [f32; 512] = [0.0; 512];
        let mut left = (seconds.max(0.0) * self.rate as f32) as usize;
        while left > 0 {
            let len = left.min(CHUNK.len());
            self.process(self.rate, &CHUNK[..len], &CHUNK[..len]);
            left -= len;
        }
    }

    fn lufs(&self, blocks: usize) -> f32 {
        // Missing blocks count as silence, as at the start of a programme.
        let sum: f64 = self.blocks.iter().rev().take(blocks).sum();
        let mean = sum / blocks as f64;
        if mean > 0.0 {
            ((-0.691 + 10.0 * mean.log10()) as f32).max(SILENCE_DB)
        } else {
            SILENCE_DB
        }
    }

    pub fn momentary_lufs(&self) -> f32 {
        self.lufs(MOMENTARY_BLOCKS)
    }

    pub fn short_term_lufs(&self) -> f32 {
        self.lufs(SHORT_BLOCKS)
    }

    pub fn peak_db(&self) -> [f32; 2] {
        self.peak.map(db)
    }

    /// Each channel in VU, where 0 is a sine at [`VU_REFERENCE_DB`].
    pub fn vu(&self) -> [f32; 2] {
        self.vu.map(|mean| db(mean * FRAC_PI_2) - VU_REFERENCE_DB)
    }

    /// From -1 (out of phase) through 0 (unrelated or silent) to 1 (mono).
    pub fn correlation(&self) -> f32 {
        let [cross, left, right] = self.products;
        let scale = (left * right).sqrt();
        if scale > QUIET * QUIET {
            (cross / scale).clamp(-1.0, 1.0)
        } else {
            0.0
        }
    }

    /// Oldest first.
    pub fn columns(&self) -> impl DoubleEndedIterator<Item = &Column> + ExactSizeIterator {
        self.columns.iter()
    }

    pub fn is_quiet(&self) -> bool {
        self.peak.iter().chain(&self.vu).all(|&v| v < QUIET)
            && self.blocks.iter().all(|&e| e < f64::from(QUIET * QUIET))
            && self.columns.iter().all(|c| c.max < QUIET && c.min > -QUIET)
    }
}

/// Where to start a `span` long view of `samples` so that it opens on the newest
/// rising zero crossing of the low end, which keeps a steady tone standing still.
pub fn trigger(samples: &[f32], rate: u32, span: usize) -> usize {
    let latest = samples.len().saturating_sub(span);
    let coefficient = pole(LOW_HZ.min(rate as f32 / 4.0), rate.max(1));
    let (mut low, mut found) = (0.0f32, None);
    let mut lag_free = 0;
    for (i, &sample) in samples.iter().enumerate() {
        let before = low;
        low += (sample - low) * coefficient;
        // Remember the raw signal's own crossing: the filtered one trails it.
        if i > 0 && samples[i - 1] <= 0.0 && sample > 0.0 {
            lag_free = i;
        }
        if before <= 0.0 && low > 0.0 && lag_free <= latest {
            found = Some(lag_free);
        }
    }
    found.unwrap_or(latest)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn sine(hz: f32, amplitude: f32, seconds: f32) -> Vec<f32> {
        (0..(seconds * RATE as f32) as usize)
            .map(|n| amplitude * (TAU * hz * n as f32 / RATE as f32).sin())
            .collect()
    }

    #[test]
    fn a_full_scale_stereo_sine_reads_0_lufs() {
        // BS.1770: one full scale 997 Hz channel is -3.01 LKFS, two are 0.
        let tone = sine(997.0, 1.0, 4.0);
        let mut meters = Meters::default();
        meters.process(RATE, &tone, &tone);
        assert!(meters.momentary_lufs().abs() < 0.1);
        assert!(meters.short_term_lufs().abs() < 0.1);
        assert!(meters.peak_db()[0].abs() < 0.1);
    }

    #[test]
    fn a_reference_sine_reads_0_vu() {
        let tone = sine(1_000.0, 10f32.powf(VU_REFERENCE_DB / 20.0), 1.0);
        let mut meters = Meters::default();
        meters.process(RATE, &tone, &tone);
        assert!(meters.vu()[0].abs() < 0.3, "{:?}", meters.vu());
    }

    #[test]
    fn correlation_follows_the_phase() {
        let tone = sine(440.0, 0.5, 2.0);
        let inverted: Vec<f32> = tone.iter().map(|s| -s).collect();
        let mut meters = Meters::default();
        meters.process(RATE, &tone, &tone);
        assert!(meters.correlation() > 0.99);
        meters.process(RATE, &tone, &inverted);
        assert!(meters.correlation() < -0.99);
    }

    #[test]
    fn the_waveform_keeps_a_fixed_history_and_falls_quiet() {
        let tone = sine(100.0, 0.5, (HISTORY / 100 + 2) as f32);
        let mut meters = Meters::default();
        meters.process(RATE, &tone, &tone);
        assert_eq!(meters.columns().len(), HISTORY);
        let last = meters.columns().last().unwrap();
        assert!(last.bands[0] > last.bands[2]);
        assert!(!meters.is_quiet());
        meters.silence((HISTORY / 100 + 6) as f32);
        assert!(meters.is_quiet());
    }

    #[test]
    fn the_trigger_opens_on_a_rising_crossing() {
        let tone = sine(100.0, 0.5, 0.1);
        let start = trigger(&tone, RATE, 960);
        assert!(start + 960 <= tone.len());
        assert!(tone[start] > 0.0 && tone[start - 1] <= 0.0);
    }
}
