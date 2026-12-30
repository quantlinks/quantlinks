// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Audio and camera device adapters (cpal, nokhwa) with virtual fallbacks.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use nokhwa::Camera;
use nokhwa::pixel_format::RgbFormat;
use nokhwa::utils::{CameraIndex, RequestedFormat, RequestedFormatType};

#[derive(Clone, Debug)]
pub struct RgbFrame {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

pub enum AudioInput {
    Virtual {
        samples: VecDeque<i16>,
        tick: u32,
    },
    Native {
        _stream: cpal::Stream,
        buffer: Arc<Mutex<VecDeque<i16>>>,
        rate: u32,
        channels: u16,
    },
}

impl AudioInput {
    pub fn start(virtual_mode: bool) -> Result<Self, String> {
        if virtual_mode {
            return Ok(Self::Virtual {
                samples: VecDeque::new(),
                tick: 0,
            });
        }
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| String::from("no microphone is available"))?;
        let supported = device
            .default_input_config()
            .map_err(|error| format!("microphone unavailable: {error}"))?;
        let rate = supported.sample_rate();
        let channels = supported.channels();
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let buffer: Arc<Mutex<VecDeque<i16>>> = Arc::default();
        let sink = Arc::clone(&buffer);
        let stream = match format {
            cpal::SampleFormat::F32 => device
                .build_input_stream::<f32, _, _>(
                    config,
                    move |data, _| {
                        let mut queue = sink
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        for frame in data.chunks(channels as usize) {
                            let sum: f32 = frame.iter().sum();
                            let value = (sum / channels as f32 * 32767.0).clamp(-32768.0, 32767.0);
                            queue.push_back(value as i16);
                            if queue.len() > 96_000 {
                                queue.pop_front();
                            }
                        }
                    },
                    |_| {},
                    None,
                )
                .map_err(|error| format!("cannot open microphone: {error}"))?,
            cpal::SampleFormat::I16 => device
                .build_input_stream::<i16, _, _>(
                    config,
                    move |data, _| {
                        let mut queue = sink
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        for frame in data.chunks(channels as usize) {
                            let value = frame.iter().map(|v| i32::from(*v)).sum::<i32>()
                                / i32::from(channels);
                            queue.push_back(value as i16);
                            if queue.len() > 96_000 {
                                queue.pop_front();
                            }
                        }
                    },
                    |_| {},
                    None,
                )
                .map_err(|error| format!("cannot open microphone: {error}"))?,
            other => return Err(format!("unsupported microphone sample format {other:?}")),
        };
        stream
            .play()
            .map_err(|error| format!("cannot start microphone: {error}"))?;
        Ok(Self::Native {
            _stream: stream,
            buffer,
            rate,
            channels,
        })
    }

    pub fn read_pcm(&mut self, max_samples: usize) -> Vec<i16> {
        match self {
            Self::Virtual { samples, tick, .. } => {
                let count = max_samples.min(960);
                for index in 0..count {
                    let phase = i16::try_from((*tick as usize + index) % 32).unwrap_or(0);
                    let offset = phase.saturating_sub(16);
                    samples.push_back(offset.saturating_mul(700));
                }
                *tick = tick.wrapping_add(1);
                samples.drain(..count.min(samples.len())).collect()
            }
            Self::Native {
                buffer,
                rate,
                channels,
                ..
            } => {
                let guard = buffer
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let mut raw: Vec<i16> = guard
                    .iter()
                    .take(max_samples * usize::from(*channels) * 4)
                    .copied()
                    .collect();
                drop(guard);
                let mut guard = buffer
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                for _ in 0..raw.len().min(guard.len()) {
                    guard.pop_front();
                }
                drop(guard);
                if *channels > 1 {
                    raw = raw
                        .chunks(*channels as usize)
                        .map(|frame| {
                            let sum: i32 = frame.iter().map(|v| i32::from(*v)).sum();
                            (sum / i32::from(*channels)) as i16
                        })
                        .collect();
                }
                if *rate != 48_000 && !raw.is_empty() {
                    let target = (raw.len() * 48_000 / (*rate as usize)).max(1);
                    let mut resampled = Vec::with_capacity(target);
                    for index in 0..target {
                        let source = index * raw.len() / target;
                        resampled.push(raw.get(source).copied().unwrap_or(0));
                    }
                    raw = resampled;
                }
                raw.truncate(max_samples);
                raw
            }
        }
    }
}

pub enum AudioOutput {
    Virtual {
        played: usize,
    },
    Native {
        _stream: cpal::Stream,
        pushed: Arc<Mutex<VecDeque<i16>>>,
        channels: u16,
    },
}

impl AudioOutput {
    pub fn start(virtual_mode: bool) -> Result<Self, String> {
        if virtual_mode {
            return Ok(Self::Virtual { played: 0 });
        }
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| String::from("no speaker is available"))?;
        let supported = device
            .default_output_config()
            .map_err(|error| format!("speaker unavailable: {error}"))?;
        let channels = supported.channels();
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let queue: Arc<Mutex<VecDeque<i16>>> = Arc::default();
        let source = Arc::clone(&queue);
        let stream = match format {
            cpal::SampleFormat::F32 => device
                .build_output_stream::<f32, _, _>(
                    config,
                    move |data, _| {
                        let mut queue = source
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        for slot in data.iter_mut() {
                            let sample = queue.pop_front().unwrap_or(0);
                            *slot = f32::from(sample) / 32768.0;
                        }
                    },
                    |_| {},
                    None,
                )
                .map_err(|error| format!("cannot open speaker: {error}"))?,
            cpal::SampleFormat::I16 => device
                .build_output_stream::<i16, _, _>(
                    config,
                    move |data, _| {
                        let mut queue = source
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        for slot in data.iter_mut() {
                            *slot = queue.pop_front().unwrap_or(0);
                        }
                    },
                    |_| {},
                    None,
                )
                .map_err(|error| format!("cannot open speaker: {error}"))?,
            other => return Err(format!("unsupported speaker sample format {other:?}")),
        };
        stream
            .play()
            .map_err(|error| format!("cannot start speaker: {error}"))?;
        Ok(Self::Native {
            _stream: stream,
            pushed: queue,
            channels,
        })
    }

    pub fn write_pcm(&mut self, samples: &[i16]) {
        match self {
            Self::Virtual { played } => *played = played.saturating_add(samples.len()),
            Self::Native {
                pushed, channels, ..
            } => {
                let mut queue = pushed
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                for sample in samples {
                    for _ in 0..*channels {
                        queue.push_back(*sample);
                    }
                }
                while queue.len() > 192_000 {
                    queue.pop_front();
                }
            }
        }
    }
}

pub enum VideoInput {
    Virtual {
        width: usize,
        height: usize,
        tick: u8,
    },
    Native {
        camera: Camera,
    },
}

impl VideoInput {
    pub fn start(virtual_mode: bool, width: usize, height: usize) -> Result<Self, String> {
        if virtual_mode {
            return Ok(Self::Virtual {
                width: width.clamp(16, 160),
                height: height.clamp(16, 120),
                tick: 0,
            });
        }
        let format =
            RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate);
        let mut camera = Camera::new(CameraIndex::Index(0), format)
            .map_err(|error| format!("camera unavailable: {error}"))?;
        camera
            .open_stream()
            .map_err(|error| format!("cannot open camera: {error}"))?;
        Ok(Self::Native { camera })
    }

    pub fn read(&mut self) -> Result<RgbFrame, String> {
        match self {
            Self::Virtual {
                width,
                height,
                tick,
            } => {
                let w = *width;
                let h = *height;
                let shade = tick.wrapping_mul(9);
                *tick = tick.wrapping_add(1);
                let mut rgb = Vec::with_capacity(w * h * 3);
                for y in 0..h {
                    for x in 0..w {
                        rgb.push((x * 255 / w.max(1)) as u8 ^ shade);
                        rgb.push((y * 255 / h.max(1)) as u8);
                        rgb.push(96_u8.wrapping_add(shade));
                    }
                }
                Ok(RgbFrame {
                    width: w,
                    height: h,
                    rgb,
                })
            }
            Self::Native { camera } => {
                let buffer = camera
                    .frame()
                    .map_err(|error| format!("camera frame failed: {error}"))?;
                let resolution = buffer.resolution();
                let decoded = buffer
                    .decode_image::<RgbFormat>()
                    .map_err(|error| format!("camera decode failed: {error}"))?;
                Ok(RgbFrame {
                    width: resolution.width() as usize,
                    height: resolution.height() as usize,
                    rgb: decoded.into_raw(),
                })
            }
        }
    }
}
