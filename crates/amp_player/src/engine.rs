//! Plays files on the default output device.

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, AtomicU64, Ordering},
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc,
    },
    time::{Duration, Instant},
};

use rodio::{
    cpal::{
        self,
        traits::{DeviceTrait, HostTrait},
        ErrorKind,
    },
    ChannelCount, DeviceSinkBuilder, MixerDeviceSink, Sample, SampleRate, Source,
};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    decode::open_file,
    spectrum::{Spectrum, Tap},
    Audio, AudioEvent,
};

/// How often the end of the file is checked.
const POLL: Duration = Duration::from_millis(50);
/// The output is closed after a pause of this long, because an open one keeps the computer awake.
const IDLE: Duration = Duration::from_secs(30);

enum Command {
    Open(u64, PathBuf),
    Play,
    Pause,
    Stop,
    Seek(f64),
    Volume(f32),
    /// The output stream failed; the number identifies the stream.
    StreamFailed(u32, String),
}

/// Plays on its own thread, which stops when this is dropped.
pub struct Engine {
    commands: Sender<Command>,
    /// The position in seconds as the bits of an `f64`.
    position: Arc<AtomicU64>,
    underruns: Arc<AtomicU32>,
    spectrum: Spectrum,
}

impl Engine {
    pub fn start(events: UnboundedSender<AudioEvent>) -> Self {
        let (commands, receiver) = channel();
        let position = Arc::new(AtomicU64::new(0));
        let underruns = Arc::new(AtomicU32::new(0));
        let spectrum = Spectrum::start();
        let mut worker = Worker {
            stream_errors: channel().0,
            events,
            position: position.clone(),
            underruns: underruns.clone(),
            spectrum: spectrum.clone(),
            output: None,
            stream: 0,
            output_lost: false,
            sink: None,
            file: None,
            start: 0.0,
            duration: None,
            playing: false,
            volume: 1.0,
            idle_since: Instant::now(),
        };
        std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                // The worker has its own channel for stream errors: if it had a sender of the
                // commands, it would never notice that the engine is gone.
                let (sender, stream_errors) = channel();
                worker.stream_errors = sender;
                worker.run(&receiver, &stream_errors);
            })
            .expect("the system can't start a thread");
        Self {
            commands,
            position,
            underruns,
            spectrum,
        }
    }

    /// How many times the system has reported a gap in the sound.
    pub fn underruns(&self) -> Arc<AtomicU32> {
        self.underruns.clone()
    }

    /// The frames for the visualizer.
    pub fn spectrum(&self) -> Spectrum {
        self.spectrum.clone()
    }

    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }
}

impl Audio for Engine {
    fn open(&mut self, id: u64, path: &Path) {
        self.position.store(0, Ordering::Relaxed);
        self.send(Command::Open(id, path.to_path_buf()));
    }

    fn play(&mut self) {
        self.send(Command::Play);
    }

    fn pause(&mut self) {
        self.send(Command::Pause);
    }

    fn stop(&mut self) {
        self.send(Command::Stop);
    }

    fn seek(&mut self, position: f64) {
        self.send(Command::Seek(position));
    }

    fn set_volume(&mut self, volume: f64) {
        self.send(Command::Volume(volume as f32));
    }

    fn position(&self) -> f64 {
        f64::from_bits(self.position.load(Ordering::Relaxed))
    }
}

struct Output {
    device: MixerDeviceSink,
    /// The default device when this was opened. It can differ from the opened one.
    default_id: Option<String>,
}

struct Worker {
    stream_errors: Sender<Command>,
    events: UnboundedSender<AudioEvent>,
    position: Arc<AtomicU64>,
    underruns: Arc<AtomicU32>,
    spectrum: Spectrum,
    output: Option<Output>,
    stream: u32,
    /// The loss of the output has been reported.
    output_lost: bool,
    /// Plays the current file from `start`.
    sink: Option<(rodio::Player, Arc<AtomicU64>)>,
    file: Option<(u64, PathBuf)>,
    /// The position where the sink started, in seconds.
    start: f64,
    duration: Option<f64>,
    playing: bool,
    volume: f32,
    idle_since: Instant,
}

impl Worker {
    fn run(mut self, commands: &Receiver<Command>, stream_errors: &Receiver<Command>) {
        let mut device_check = Instant::now();
        loop {
            match commands.recv_timeout(POLL) {
                Ok(command) => self.handle(command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            while let Ok(error) = stream_errors.try_recv() {
                self.handle(error);
            }
            if device_check.elapsed() > Duration::from_secs(1) {
                self.check_output();
                device_check = Instant::now();
            }
            self.check_end();
            self.spectrum
                .set_playing(self.playing && self.sink.is_some());
            self.position
                .store(self.current_position().to_bits(), Ordering::Relaxed);
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Open(id, path) => {
                self.close();
                self.file = Some((id, path));
                self.playing = true;
                self.load(0.0, true);
            }
            Command::Play => {
                if self.file.is_some() {
                    self.playing = true;
                    match &self.sink {
                        Some((sink, _)) => sink.play(),
                        None => self.load(self.start, false),
                    }
                }
            }
            Command::Pause => {
                self.playing = false;
                self.idle_since = Instant::now();
                if let Some((sink, _)) = &self.sink {
                    sink.pause();
                }
            }
            Command::Stop => self.close(),
            Command::Seek(position) if self.file.is_some() => {
                let end = self.duration.unwrap_or(f64::MAX);
                self.seek(position.max(0.0).min(end));
            }
            Command::Seek(_) => {}
            Command::Volume(volume) => {
                self.volume = volume.max(0.0);
                if let Some((sink, _)) = &self.sink {
                    sink.set_volume(self.volume);
                }
            }
            Command::StreamFailed(stream, error) => {
                // Late errors of streams that are already replaced are ignored.
                if stream == self.stream && self.output.is_some() {
                    self.release_output();
                    self.output_failed(error);
                    self.continue_playing();
                }
            }
        }
    }

    fn event(&self, event: AudioEvent) {
        let _ = self.events.send(event);
    }

    fn close(&mut self) {
        self.sink = None;
        self.file = None;
        self.start = 0.0;
        self.duration = None;
        self.playing = false;
        self.idle_since = Instant::now();
    }

    fn current_position(&self) -> f64 {
        let played = self
            .sink
            .as_ref()
            .map_or(0.0, |(sink, _)| sink.get_pos().as_secs_f64());
        self.start + played
    }

    /// Opens the current file from the position. The decoder is moved here and not with
    /// `rodio::Player::try_seek`, which waits for the audio callback and so hangs if the device is
    /// gone.
    fn load(&mut self, position: f64, first: bool) {
        let Some((id, path)) = self.file.clone() else {
            return;
        };
        match open_file(&path, position) {
            Ok(decoder) => {
                if first {
                    self.duration = decoder.total_duration().map(|d| d.as_secs_f64());
                    self.event(AudioEvent::Opened {
                        id,
                        duration: self.duration,
                    });
                }
                self.connect(decoder, position);
            }
            Err(error) => {
                self.close();
                self.event(AudioEvent::Failed { id, error });
            }
        }
    }

    /// If the file can't be moved to the position, the playback continues where it was.
    fn seek(&mut self, position: f64) {
        let Some((id, path)) = self.file.clone() else {
            return;
        };
        match open_file(&path, position) {
            Ok(decoder) => self.connect(decoder, position),
            Err(error) => self.event(AudioEvent::SeekFailed { id, error }),
        }
    }

    /// Plays the decoder, which starts from the position.
    fn connect(&mut self, decoder: impl Source + Send + 'static, position: f64) {
        self.sink = None;
        self.start = position;
        if self.output.is_none() {
            // When paused, the output is opened when the playback continues.
            if !self.playing {
                return;
            }
            match self.open_output() {
                Ok(output) => self.output = Some(output),
                Err(error) => return self.output_failed(error),
            }
        }
        let Some(output) = &self.output else {
            return;
        };
        let sink = rodio::Player::connect_new(output.device.mixer());
        sink.set_volume(self.volume);
        if !self.playing {
            sink.pause();
        }
        let samples = Arc::new(AtomicU64::new(0));
        sink.append(Monitored {
            tap: self.spectrum.tap(decoder.sample_rate().get()),
            source: decoder,
            samples: samples.clone(),
        });
        self.sink = Some((sink, samples));
    }

    fn check_end(&mut self) {
        if !self.playing {
            return;
        }
        let Some((sink, samples)) = &self.sink else {
            return;
        };
        if !sink.empty() {
            return;
        }
        let empty = self.start == 0.0 && samples.load(Ordering::Relaxed) == 0;
        let id = self.file.as_ref().map_or(0, |(id, _)| *id);
        self.close();
        self.event(if empty {
            AudioEvent::Failed {
                id,
                error: "the file has no sound".into(),
            }
        } else {
            AudioEvent::Ended { id }
        });
    }

    /// Follows the changes of the default device, and tries again if there was no device.
    fn check_output(&mut self) {
        if self.output.is_none() {
            if self.playing && self.sink.is_none() {
                self.load(self.start, false);
            }
            return;
        }
        if !self.playing && self.idle_since.elapsed() > IDLE {
            self.release_output();
            return;
        }
        let current = default_device_id();
        let opened = self.output.as_ref().and_then(|o| o.default_id.clone());
        if current.is_some() && current != opened {
            self.release_output();
            self.continue_playing();
        }
    }

    /// Closes the output and remembers the position.
    fn release_output(&mut self) {
        self.start = self.current_position();
        self.sink = None;
        self.output = None;
    }

    fn continue_playing(&mut self) {
        if self.playing {
            self.load(self.start, false);
        }
    }

    fn output_failed(&mut self, error: String) {
        if !std::mem::replace(&mut self.output_lost, true) {
            self.event(AudioEvent::OutputLost(error));
        }
    }

    /// Opens the default device, or another one if the default can't be opened.
    fn open_output(&mut self) -> Result<Output, String> {
        let default_id = default_device_id();
        let mut errors = Vec::new();
        for device in output_devices(default_id.as_deref()) {
            let name = device
                .description()
                .map_or("Unknown".into(), |d| d.name().to_string());
            self.stream += 1;
            let (stream, errors_to, underruns) = (
                self.stream,
                self.stream_errors.clone(),
                self.underruns.clone(),
            );
            let on_error = move |error: cpal::Error| match error.kind() {
                ErrorKind::Xrun => {
                    underruns.fetch_add(1, Ordering::Relaxed);
                }
                // Playback continues in these cases.
                ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged => {}
                _ => {
                    let _ = errors_to.send(Command::StreamFailed(stream, error.to_string()));
                }
            };
            let result = DeviceSinkBuilder::from_device(device)
                .and_then(|builder| builder.with_error_callback(on_error).open_stream());
            match result {
                Ok(mut device) => {
                    device.log_on_drop(false);
                    self.output_lost = false;
                    self.event(AudioEvent::OutputOpened(name));
                    return Ok(Output { device, default_id });
                }
                Err(error) => errors.push(format!("{name}: {}", error_chain(&error))),
            }
        }
        if errors.is_empty() {
            return Err("no output device".into());
        }
        Err(errors.join("; "))
    }
}

fn default_device_id() -> Option<String> {
    let device = cpal::default_host().default_output_device()?;
    device.id().ok().map(|id| id.to_string())
}

/// The output devices, the default one first. These are the actual devices: the virtual default
/// device of cpal couldn't be opened again on Windows after the default had changed.
fn output_devices(default_id: Option<&str>) -> Vec<cpal::Device> {
    let mut devices: Vec<_> = cpal::default_host()
        .output_devices()
        .map(Iterator::collect)
        .unwrap_or_default();
    devices.sort_by_key(|d| d.id().ok().map(|id| id.to_string()).as_deref() != default_id);
    devices
}

/// The error with its causes.
fn error_chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(error) = source {
        text = format!("{text}: {error}");
        source = error.source();
    }
    text
}

/// Copies the samples to the visualizer, and counts them to notice files that can be opened but have
/// no sound. It runs in the audio callback, so it must not wait or allocate.
struct Monitored<S> {
    source: S,
    tap: Tap,
    samples: Arc<AtomicU64>,
}

impl<S: Source> Iterator for Monitored<S> {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        let sample = self.source.next()?;
        self.samples.fetch_add(1, Ordering::Relaxed);
        self.tap.push(sample, self.source.channels().get());
        Some(sample)
    }
}

impl<S: Source> Source for Monitored<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.source.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.source.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.source.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }
}
