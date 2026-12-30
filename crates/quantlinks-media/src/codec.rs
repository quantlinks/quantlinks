// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Thin codec adapters around libopus (opus2), rav1e, and rav1d-safe.

use net_media::{CodecEngine, PortableCodec, PortableCodecKind};
use opus2::{Application, Bitrate, Channels, Decoder, Encoder};

pub struct AudioCodec {
    encoder: Option<Encoder>,
    decoder: Option<Decoder>,
    virtual_mode: bool,
}

impl AudioCodec {
    pub fn new(bitrate_bps: u32, virtual_mode: bool) -> Result<Self, String> {
        if virtual_mode {
            return Ok(Self {
                encoder: None,
                decoder: None,
                virtual_mode,
            });
        }
        let mut encoder = Encoder::new(48_000, Channels::Mono, Application::Voip)
            .map_err(|error| format!("cannot open opus encoder: {error}"))?;
        encoder
            .set_bitrate(Bitrate::Bits(i32::try_from(bitrate_bps).unwrap_or(16_000)))
            .map_err(|error| format!("cannot set opus bitrate: {error}"))?;
        encoder
            .set_inband_fec(true)
            .map_err(|error| format!("cannot enable opus in-band FEC: {error}"))?;
        encoder
            .set_packet_loss_perc(5)
            .map_err(|error| format!("cannot set opus packet loss: {error}"))?;
        let decoder = Decoder::new(48_000, Channels::Mono)
            .map_err(|error| format!("cannot open opus decoder: {error}"))?;
        Ok(Self {
            encoder: Some(encoder),
            decoder: Some(decoder),
            virtual_mode,
        })
    }

    pub fn encode(&mut self, pcm: &[i16]) -> Result<Vec<u8>, String> {
        if self.virtual_mode {
            let mut portable = PortableCodec::new(PortableCodecKind::Opus);
            let raw: Vec<u8> = pcm.iter().flat_map(|sample| sample.to_le_bytes()).collect();
            return portable
                .encode(&raw, 4096)
                .map_err(|error| format!("portable opus encode failed: {error:?}"));
        }
        let encoder = self
            .encoder
            .as_mut()
            .ok_or_else(|| String::from("opus encoder is closed"))?;
        encoder
            .encode_vec(pcm, 4000)
            .map_err(|error| format!("opus encode failed: {error}"))
    }

    pub fn decode(&mut self, packet: &[u8]) -> Result<Vec<i16>, String> {
        if self.virtual_mode {
            let mut portable = PortableCodec::new(PortableCodecKind::Opus);
            let raw = portable
                .decode(packet, 16_384)
                .map_err(|error| format!("portable opus decode failed: {error:?}"))?;
            return Ok(raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| i16::from_le_bytes(*pair))
                .collect());
        }
        let decoder = self
            .decoder
            .as_mut()
            .ok_or_else(|| String::from("opus decoder is closed"))?;
        let mut pcm = vec![0_i16; 5_760];
        let samples = decoder
            .decode(packet, &mut pcm, false)
            .map_err(|error| format!("opus decode failed: {error}"))?;
        pcm.truncate(samples);
        Ok(pcm)
    }
}

pub struct VideoCodec {
    encoder: rav1e::prelude::Context<u8>,
    decoder: rav1d_safe::Decoder,
    width: usize,
    height: usize,
    virtual_mode: bool,
}

impl VideoCodec {
    pub fn new(
        width: usize,
        height: usize,
        bitrate_bps: u32,
        virtual_mode: bool,
    ) -> Result<Self, String> {
        let width = width.max(16) & !1;
        let height = height.max(16) & !1;
        let mut config = rav1e::prelude::EncoderConfig::with_speed_preset(10);
        config.width = width;
        config.height = height;
        config.bit_depth = 8;
        config.chroma_sampling = rav1e::prelude::ChromaSampling::Cs420;
        config.low_latency = true;
        config.still_picture = false;
        config.bitrate = i32::try_from(bitrate_bps.max(100_000)).unwrap_or(500_000);
        config.speed_settings = rav1e::prelude::SpeedSettings::from_preset(10);
        let encoder = rav1e::prelude::Config::new()
            .with_encoder_config(config)
            .with_threads(1)
            .new_context::<u8>()
            .map_err(|error| format!("cannot open rav1e encoder: {error}"))?;
        let decoder = rav1d_safe::Decoder::new()
            .map_err(|error| format!("cannot open rav1d decoder: {error:?}"))?;
        Ok(Self {
            encoder,
            decoder,
            width,
            height,
            virtual_mode,
        })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn encode(&mut self, rgb: &[u8]) -> Result<Vec<u8>, String> {
        let frame = self.encoder.new_frame();
        let mut frame = frame;
        let luma: Vec<u8> = (0..self.width * self.height)
            .map(|index| {
                let pixel = index * 3;
                let r = rgb.get(pixel).copied().unwrap_or(0) as u32;
                let g = rgb.get(pixel + 1).copied().unwrap_or(0) as u32;
                let b = rgb.get(pixel + 2).copied().unwrap_or(0) as u32;
                ((77 * r + 150 * g + 29 * b) >> 8) as u8
            })
            .collect();
        let cw = self.width / 2;
        let ch = self.height / 2;
        let chroma = vec![128_u8; cw * ch];
        let u_plane = frame.planes[1].data_origin_mut();
        u_plane[..cw * ch].copy_from_slice(&chroma);
        let v_plane = frame.planes[2].data_origin_mut();
        v_plane[..cw * ch].copy_from_slice(&chroma);
        let y_plane = frame.planes[0].data_origin_mut();
        y_plane[..self.width * self.height].copy_from_slice(&luma);
        self.encoder
            .send_frame(frame)
            .map_err(|error| format!("rav1e send_frame failed: {error:?}"))?;
        self.encoder
            .receive_packet()
            .map(|packet| packet.data)
            .map_err(|error| format!("rav1e encode failed: {error:?}"))
            .or_else(|_| {
                if self.virtual_mode {
                    let mut portable = PortableCodec::new(PortableCodecKind::Av1);
                    portable
                        .encode(rgb, 16 * 1024 * 1024)
                        .map_err(|error| format!("portable av1 encode failed: {error:?}"))
                } else {
                    Err(String::from("rav1e produced no packet"))
                }
            })
    }

    pub fn decode(&mut self, packet: &[u8]) -> Result<Vec<u8>, String> {
        if self.virtual_mode && packet.starts_with(b"QLM1") {
            let mut portable = PortableCodec::new(PortableCodecKind::Av1);
            return portable
                .decode(packet, 16 * 1024 * 1024)
                .map_err(|error| format!("portable av1 decode failed: {error:?}"));
        }
        let frame = self
            .decoder
            .decode(packet)
            .map_err(|error| format!("rav1d decode failed: {error:?}"))?
            .or_else(|| {
                self.decoder
                    .flush()
                    .ok()
                    .and_then(|frames| frames.into_iter().next())
            })
            .ok_or_else(|| String::from("rav1d produced no frame"))?;
        let mut out = vec![128_u8; self.width * self.height * 3];
        if let rav1d_safe::Planes::Depth8(planes) = frame.planes() {
            let y = planes.y();
            for row in 0..self.height.min(y.height()) {
                for col in 0..self.width.min(y.width()) {
                    let sample = y.pixel(col, row);
                    let pixel = (row * self.width + col) * 3;
                    out[pixel] = sample;
                    out[pixel + 1] = sample;
                    out[pixel + 2] = sample;
                }
            }
        }
        Ok(out)
    }
}
