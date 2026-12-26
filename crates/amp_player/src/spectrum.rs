//! Turns the played samples into small frames for the visualizer.

use std::{
    f32::consts::TAU,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, PoisonError, Weak,
    },
    time::{Duration, Instant},
};

use realfft::{RealFftPlanner, RealToComplex};
use rtrb::{Consumer, Producer, RingBuffer};

pub const BANDS: usize = 64;
/// The levels of the left and the right channel, then the bands of both. Each is 0 to 255.
pub const FRAME_BYTES: usize = 2 + 2 * BANDS;

const FFT_SIZE: usize = 2048;
const MIN_HZ: f32 = 40.0;
const MAX_HZ: f32 = 16_000.0;
const FLOOR_DB: f32 = -70.0;
const INTERVAL: Duration = Duration::from_micros(1_000_000 / 60);
/// How often it is checked whether somebody has started to watch.
const IDLE_INTERVAL: Duration = Duration::from_millis(100);
/// The samples are decoded about this many seconds before they are heard.
const OUTPUT_DELAY: f64 = 0.06;
/// How much a bar falls in a second.
const FALL: f32 = 1.5;

pub(crate) type Stereo = [f32; 2];
type Listener = Box<dyn FnMut(Vec<u8>) + Send>;

/// Sends about 60 frames in a second to the listener while something is playing.
#[derive(Clone, Default)]
pub struct Spectrum(Arc<Shared>);

#[derive(Default)]
struct Shared {
    /// The samples of the current file with their rate.
    input: Mutex<Option<(Consumer<Stereo>, u32)>>,
    playing: AtomicBool,
    watched: Arc<AtomicBool>,
    listener: Mutex<Option<Listener>>,
}

impl Spectrum {
    /// Starts a thread, which stops when the last copy of this is dropped.
    pub(crate) fn start() -> Self {
        let spectrum = Self::default();
        let shared = Arc::downgrade(&spectrum.0);
        std::thread::Builder::new()
            .name("spectrum".into())
            .spawn(move || run(&shared))
            .expect("the system can't start a thread");
        spectrum
    }

    /// Replaces the previous listener.
    pub fn watch(&self, listener: impl FnMut(Vec<u8>) + Send + 'static) {
        *lock(&self.0.listener) = Some(Box::new(listener));
        self.0.watched.store(true, Ordering::Relaxed);
    }

    pub fn unwatch(&self) {
        self.0.watched.store(false, Ordering::Relaxed);
        *lock(&self.0.listener) = None;
    }

    pub(crate) fn set_playing(&self, playing: bool) {
        self.0.playing.store(playing, Ordering::Relaxed);
    }

    /// Prepares for the samples of a new file.
    pub(crate) fn tap(&self, rate: u32) -> Tap {
        // Room for half a second, so a delayed spectrum thread doesn't lose samples.
        let (samples, consumer) = RingBuffer::new(rate as usize / 2);
        *lock(&self.0.input) = Some((consumer, rate));
        Tap {
            samples,
            watched: self.0.watched.clone(),
            channel: 0,
            frame: [0.0; 2],
        }
    }
}

/// A panic of a listener must not stop the playback.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Copies samples to the spectrum thread. This is used in the audio callback, so it must not wait
/// or allocate.
pub(crate) struct Tap {
    samples: Producer<Stereo>,
    watched: Arc<AtomicBool>,
    channel: u16,
    frame: Stereo,
}

impl Tap {
    pub(crate) fn push(&mut self, sample: f32, channels: u16) {
        match self.channel {
            0 => self.frame = [sample; 2],
            1 => self.frame[1] = sample,
            _ => {}
        }
        self.channel += 1;
        if self.channel >= channels {
            self.channel = 0;
            if self.watched.load(Ordering::Relaxed) {
                // If the buffer is full, the sample is lost only for the visualizer.
                let _ = self.samples.push(self.frame);
            }
        }
    }
}

fn run(shared: &Weak<Shared>) {
    let mut frames = Frames::default();
    let mut previous = Instant::now();
    let mut next = previous;
    loop {
        let Some(shared) = shared.upgrade() else {
            return;
        };
        if !shared.watched.load(Ordering::Relaxed) {
            frames = Frames::default();
            drop(shared);
            std::thread::sleep(IDLE_INTERVAL);
            (previous, next) = (Instant::now(), Instant::now());
            continue;
        }
        if let Some((input, rate)) = lock(&shared.input).as_mut() {
            frames.set_rate(*rate);
            while let Ok(sample) = input.pop() {
                frames.samples.push(sample);
            }
        }
        let now = Instant::now();
        let elapsed = (now - previous).as_secs_f64();
        previous = now;
        let playing = shared.playing.load(Ordering::Relaxed);
        if let Some(frame) = frames.next(elapsed, playing) {
            if let Some(listener) = lock(&shared.listener).as_mut() {
                listener(frame);
            }
        }
        drop(shared);
        next = (next + INTERVAL).max(now);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

struct Frames {
    analyzer: Option<Analyzer>,
    /// The samples not heard yet, and one window before them.
    samples: Vec<Stereo>,
    /// The playback position in `samples`. The decoder delivers samples in bursts, so this follows
    /// the clock instead of the newest sample. Otherwise the bars would move in steps.
    cursor: f64,
    bands: [[f32; BANDS]; 2],
}

impl Default for Frames {
    fn default() -> Self {
        Self {
            analyzer: None,
            samples: Vec::new(),
            cursor: 0.0,
            bands: [[0.0; BANDS]; 2],
        }
    }
}

impl Frames {
    fn set_rate(&mut self, rate: u32) {
        if rate > 0 && self.analyzer.as_ref().map(|a| a.rate) != Some(rate) {
            *self = Self {
                analyzer: Some(Analyzer::new(rate)),
                bands: self.bands,
                ..Self::default()
            };
        }
    }

    /// `None` when there is nothing new to show.
    fn next(&mut self, elapsed: f64, playing: bool) -> Option<Vec<u8>> {
        let mut frame = Vec::with_capacity(FRAME_BYTES);
        let mut bands = [[0.0; BANDS]; 2];
        if playing {
            let analyzer = self.analyzer.as_ref()?;
            let delay = OUTPUT_DELAY * f64::from(analyzer.rate);
            let available = self.samples.len() as f64;
            self.cursor += elapsed * f64::from(analyzer.rate);
            if self.cursor > available || available - self.cursor > delay * 4.0 {
                self.cursor = (available - delay).max(0.0);
            }
            let end = self.cursor as usize;
            let start = end.checked_sub(FFT_SIZE)?;
            let window = &self.samples[start..end];
            for (channel, bands) in bands.iter_mut().enumerate() {
                // The level uses only the newest part, so it follows the beat.
                let newest = window[FFT_SIZE / 2..].iter();
                let peak = newest.map(|s| s[channel].abs()).fold(0.0, f32::max);
                frame.push(byte(peak));
                let samples: Vec<f32> = window.iter().map(|s| s[channel]).collect();
                *bands = analyzer.bands(&samples);
            }
            if start > FFT_SIZE * 4 {
                self.samples.drain(..start);
                self.cursor -= start as f64;
            }
        } else if self.bands.iter().flatten().all(|band| *band == 0.0) {
            return None;
        } else {
            // The bars fall when the playback stops.
            frame.extend([0, 0]);
        }
        for (old, new) in self.bands.iter_mut().flatten().zip(bands.iter().flatten()) {
            *old = (*old - FALL * elapsed as f32).max(*new);
            frame.push(byte(*old));
        }
        Some(frame)
    }
}

/// A value from 0 to 1.
fn byte(value: f32) -> u8 {
    // Larger values become 255.
    (value * 255.0) as u8
}

/// A window function followed by an FFT and logarithmic bands.
struct Analyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    edges: Vec<f32>,
    rate: u32,
}

impl Analyzer {
    fn new(rate: u32) -> Self {
        let window = (0..FFT_SIZE)
            .map(|i| 0.5 - 0.5 * (TAU * i as f32 / FFT_SIZE as f32).cos())
            .collect();
        let max = MAX_HZ.min(rate as f32 / 2.0);
        let edges = (0..=BANDS)
            .map(|i| MIN_HZ * (max / MIN_HZ).powf(i as f32 / BANDS as f32))
            .collect();
        Self {
            fft: RealFftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE),
            window,
            edges,
            rate,
        }
    }

    /// The bands, each from 0 (silent) to 1 (full scale).
    fn bands(&self, samples: &[f32]) -> [f32; BANDS] {
        let windowed = samples.iter().zip(&self.window);
        let mut input: Vec<f32> = windowed.map(|(s, w)| s * w).collect();
        let mut output = self.fft.make_output_vec();
        let mut result = [0.0; BANDS];
        if self.fft.process(&mut input, &mut output).is_err() {
            return result;
        }
        let hz_per_bin = self.rate as f32 / FFT_SIZE as f32;
        for (band, value) in result.iter_mut().enumerate() {
            let first = (self.edges[band] / hz_per_bin).round() as usize;
            let last = ((self.edges[band + 1] / hz_per_bin).round() as usize).max(first + 1);
            let last = last.min(output.len());
            let bins = output[first.min(last - 1)..last].iter();
            let peak = bins.map(|c| c.norm()).fold(0.0, f32::max);
            // A full-scale sine gives FFT_SIZE / 4 with the Hann window.
            let db = 20.0 * (peak / (FFT_SIZE as f32 / 4.0)).max(1e-9).log10();
            *value = ((db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, rate: u32, length: usize) -> Vec<f32> {
        (0..length)
            .map(|i| (TAU * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    #[test]
    fn a_sine_peaks_in_its_own_band() {
        for (hz, rate) in [(440.0, 44_100), (1_000.0, 48_000), (8_000.0, 44_100)] {
            let analyzer = Analyzer::new(rate);
            let bands = analyzer.bands(&sine(hz, rate, FFT_SIZE));
            let loudest = (0..BANDS)
                .max_by(|a, b| bands[*a].total_cmp(&bands[*b]))
                .unwrap();
            let expected = analyzer.edges.iter().position(|e| *e > hz).unwrap() - 1;
            assert!(loudest.abs_diff(expected) <= 1, "{hz} Hz: band {loudest}");
            assert!(bands[loudest] > 0.95, "{hz} Hz: {}", bands[loudest]);
        }
    }

    #[test]
    fn silence_is_empty_also_with_a_low_sample_rate() {
        for rate in [8_000, 44_100] {
            assert_eq!(Analyzer::new(rate).bands(&[0.0; FFT_SIZE]), [0.0; BANDS]);
        }
    }

    #[test]
    fn the_channels_are_separate_and_fall_after_a_pause() {
        let mut frames = Frames::default();
        assert_eq!(frames.next(0.1, false), None);
        frames.set_rate(44_100);
        frames.samples = sine(440.0, 44_100, 44_100)
            .into_iter()
            .map(|s| [s, 0.0])
            .collect();
        let frame = frames.next(0.016, true).unwrap();
        assert_eq!(frame.len(), FRAME_BYTES);
        assert!(frame[0] > 250 && frame[1] == 0);
        assert!(frame[2..2 + BANDS].iter().any(|band| *band > 240));
        assert!(frame[2 + BANDS..].iter().all(|band| *band == 0));

        let paused = frames.next(0.1, false).unwrap();
        assert!(paused[0] == 0 && paused[2..].iter().max() < frame[2..].iter().max());
        // The last frame is empty, and nothing is sent after it.
        assert_eq!(frames.next(1.0, false), Some(vec![0; FRAME_BYTES]));
        assert_eq!(frames.next(1.0, false), None);
    }

    #[test]
    fn old_samples_are_dropped() {
        let mut frames = Frames::default();
        frames.set_rate(44_100);
        for _ in 0..600 {
            frames.samples.extend([[0.5; 2]; 735]);
            frames.next(735.0 / 44_100.0, true);
        }
        assert!(frames.samples.len() < 44_100 / 2);
    }
}
