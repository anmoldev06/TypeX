use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    let Ok(devices) = host.input_devices() else {
        return Vec::new();
    };
    let mut names: Vec<String> = devices.filter_map(|d| d.name().ok()).collect();
    names.sort();
    names.dedup();
    names
}

enum AudioControl {
    Stop {
        trim_silence: bool,
        resp_tx: mpsc::Sender<Result<RecordedAudio, String>>,
    },
    Cancel,
}

pub struct RecordedAudio {
    pub wav_bytes: Vec<u8>,
    pub duration_ms: u64,
}

pub struct AudioRecorder {
    active: Mutex<Option<ActiveSession>>,
}

struct ActiveSession {
    ctrl_tx: mpsc::Sender<AudioControl>,
    stop_flag: Arc<AtomicBool>,
}

impl Default for AudioRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioRecorder {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(None),
        }
    }

    pub fn start(
        &self,
        device_name: Option<&str>,
        on_level: impl Fn(f32) + Send + Sync + 'static,
    ) -> Result<(), String> {
        let mut guard = self
            .active
            .lock()
            .map_err(|_| "Audio recorder lock poisoned".to_string())?;
        if guard.is_some() {
            return Err("Recording is already in progress".to_string());
        }

        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);
        let (ctrl_tx, ctrl_rx) = mpsc::channel::<AudioControl>();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_flag_thread = Arc::clone(&stop_flag);
        let on_level: Arc<dyn Fn(f32) + Send + Sync + 'static> = Arc::new(on_level);
        let preferred_device = device_name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        std::thread::spawn(move || {
            run_capture_thread(preferred_device, on_level, ready_tx, ctrl_rx, stop_flag_thread);
        });

        match ready_rx.recv() {
            Ok(Ok(())) => {
                *guard = Some(ActiveSession { ctrl_tx, stop_flag });
                Ok(())
            }
            Ok(Err(e)) => Err(e),
            Err(_) => Err("Audio capture thread terminated unexpectedly".to_string()),
        }
    }

    pub fn stop(&self, trim_silence: bool) -> Result<RecordedAudio, String> {
        let session = {
            let mut guard = self
                .active
                .lock()
                .map_err(|_| "Audio recorder lock poisoned".to_string())?;
            guard
                .take()
                .ok_or_else(|| "No active recording to stop".to_string())?
        };

        let (resp_tx, resp_rx) = mpsc::channel();
        session.stop_flag.store(true, Ordering::SeqCst);
        session
            .ctrl_tx
            .send(AudioControl::Stop {
                trim_silence,
                resp_tx,
            })
            .map_err(|_| "Audio capture thread is no longer running".to_string())?;

        resp_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "Timed out waiting for audio capture to finish".to_string())?
    }

    pub fn cancel(&self) {
        let session = self.active.lock().ok().and_then(|mut g| g.take());
        if let Some(session) = session {
            session.stop_flag.store(true, Ordering::SeqCst);
            let _ = session.ctrl_tx.send(AudioControl::Cancel);
        }
    }
}

fn run_capture_thread(
    preferred_device: Option<String>,
    on_level: Arc<dyn Fn(f32) + Send + Sync + 'static>,
    ready_tx: mpsc::SyncSender<Result<(), String>>,
    ctrl_rx: mpsc::Receiver<AudioControl>,
    stop_flag: Arc<AtomicBool>,
) {
    let host = cpal::default_host();
    let chosen_device = preferred_device
        .as_deref()
        .and_then(|target| {
            host.input_devices()
                .ok()
                .and_then(|mut list| list.find(|d| d.name().ok().as_deref() == Some(target)))
        })
        .or_else(|| host.default_input_device());

    let device = match chosen_device {
        Some(d) => d,
        None => {
            let _ = ready_tx.send(Err("No default microphone input device found".to_string()));
            return;
        }
    };

    let supported_config = match device.default_input_config() {
        Ok(c) => c,
        Err(e) => {
            let _ = ready_tx.send(Err(format!("Failed to get default input config: {e}")));
            return;
        }
    };

    let sample_rate = supported_config.sample_rate().0;
    let channels = supported_config.channels() as usize;
    let sample_format = supported_config.sample_format();
    let stream_config: StreamConfig = supported_config.into();

    let samples: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::with_capacity(
        sample_rate as usize * 30,
    )));
    let level_bits = Arc::new(AtomicU32::new(0.0f32.to_bits()));

    let samples_cb = Arc::clone(&samples);
    let level_cb = Arc::clone(&level_bits);
    let err_fn = |err| {
        eprintln!("cpal input stream error: {err}");
    };

    let stream = match sample_format {
        SampleFormat::F32 => device.build_input_stream(
            &stream_config,
            move |data: &[f32], _| {
                push_mono_samples(data, channels, &samples_cb, &level_cb, |s| s);
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            &stream_config,
            move |data: &[i16], _| {
                push_mono_samples(data, channels, &samples_cb, &level_cb, |s| {
                    s as f32 / i16::MAX as f32
                });
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            &stream_config,
            move |data: &[u16], _| {
                push_mono_samples(data, channels, &samples_cb, &level_cb, |s| {
                    (s as f32 - 32768.0) / 32768.0
                });
            },
            err_fn,
            None,
        ),
        other => {
            let _ = ready_tx.send(Err(format!("Unsupported sample format: {other:?}")));
            return;
        }
    };

    let stream = match stream {
        Ok(s) => s,
        Err(e) => {
            let _ = ready_tx.send(Err(format!("Failed to build audio input stream: {e}")));
            return;
        }
    };

    if let Err(e) = stream.play() {
        let _ = ready_tx.send(Err(format!("Failed to start audio stream: {e}")));
        return;
    }

    let started_at = Instant::now();
    let _ = ready_tx.send(Ok(()));

    // Emit ~30fps audio levels while recording until stop_flag or control message arrives.
    let mut final_ctrl: Option<AudioControl> = None;
    loop {
        if stop_flag.load(Ordering::SeqCst) {
            if let Ok(msg) = ctrl_rx.recv_timeout(Duration::from_millis(200)) {
                final_ctrl = Some(msg);
            }
            break;
        }

        match ctrl_rx.recv_timeout(Duration::from_millis(33)) {
            Ok(msg) => {
                final_ctrl = Some(msg);
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let raw_rms = f32::from_bits(level_bits.load(Ordering::Relaxed));
                // Boost quiet mic RMS into a lively 0.0..1.0 visual range.
                let normalized = (raw_rms * 7.5).sqrt().clamp(0.0, 1.0);
                on_level(normalized);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                break;
            }
        }
    }

    drop(stream);

    if let Some(AudioControl::Stop {
        trim_silence,
        resp_tx,
    }) = final_ctrl
    {
        let duration_ms = started_at.elapsed().as_millis() as u64;
        let recorded = match samples.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => {
                let _ = resp_tx.send(Err("Failed to read recorded audio buffer".to_string()));
                return;
            }
        };

        let result =
            encode_wav_16khz_mono(&recorded, sample_rate, trim_silence).map(|wav_bytes| {
                RecordedAudio {
                    wav_bytes,
                    duration_ms,
                }
            });
        let _ = resp_tx.send(result);
    }
}

fn push_mono_samples<T: Copy>(
    data: &[T],
    channels: usize,
    samples: &Arc<Mutex<Vec<f32>>>,
    level_bits: &Arc<AtomicU32>,
    to_f32: impl Fn(T) -> f32,
) {
    if data.is_empty() || channels == 0 {
        return;
    }

    let frame_count = data.len() / channels;
    let mut mono = Vec::with_capacity(frame_count);
    let mut sum_sq = 0.0f32;

    for frame in data.chunks_exact(channels) {
        let mut acc = 0.0f32;
        for &ch in frame {
            acc += to_f32(ch);
        }
        let sample = acc / channels as f32;
        sum_sq += sample * sample;
        mono.push(sample);
    }

    if !mono.is_empty() {
        let rms = (sum_sq / mono.len() as f32).sqrt();
        level_bits.store(rms.to_bits(), Ordering::Relaxed);
        if let Ok(mut guard) = samples.lock() {
            guard.extend_from_slice(&mono);
        }
    }
}

fn trim_silence_edges(samples: &[f32], sample_rate: u32) -> &[f32] {
    const THRESHOLD: f32 = 0.008;
    let pad = (sample_rate as usize / 8).max(1);
    let first = samples.iter().position(|&s| s.abs() > THRESHOLD);
    let last = samples.iter().rposition(|&s| s.abs() > THRESHOLD);
    match (first, last) {
        (Some(f), Some(l)) if f <= l => {
            let start = f.saturating_sub(pad);
            let end = (l + 1 + pad).min(samples.len());
            &samples[start..end]
        }
        _ => samples,
    }
}

fn encode_wav_16khz_mono(
    samples: &[f32],
    src_rate: u32,
    trim_silence: bool,
) -> Result<Vec<u8>, String> {
    if samples.is_empty() {
        return Err("No audio was captured".to_string());
    }

    const TARGET_RATE: u32 = 16_000;
    let resampled = resample_linear(samples, src_rate, TARGET_RATE);
    let slice = if trim_silence {
        trim_silence_edges(&resampled, TARGET_RATE)
    } else {
        resampled.as_slice()
    };

    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: TARGET_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec)
            .map_err(|e| format!("Failed to initialize WAV writer: {e}"))?;
        for &sample in slice {
            let clamped = sample.clamp(-1.0, 1.0);
            let pcm = (clamped * i16::MAX as f32) as i16;
            writer
                .write_sample(pcm)
                .map_err(|e| format!("Failed to write WAV sample: {e}"))?;
        }
        writer
            .finalize()
            .map_err(|e| format!("Failed to finalize WAV buffer: {e}"))?;
    }

    Ok(cursor.into_inner())
}

fn resample_linear(samples: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if src_rate == dst_rate || samples.len() < 2 {
        return samples.to_vec();
    }

    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((samples.len() as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);

    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos.floor() as usize;
        let frac = (src_pos - idx as f64) as f32;
        if idx + 1 < samples.len() {
            let a = samples[idx];
            let b = samples[idx + 1];
            out.push(a + (b - a) * frac);
        } else {
            out.push(samples[samples.len() - 1]);
        }
    }

    out
}
