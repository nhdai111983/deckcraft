//! NexusOffice: writing a video file: VP9 pictures and Opus sound in an MP4 or a WebM.
//!
//! VP9 and Opus because both are free of royalties; H.264 and AAC are not, and wait for a decision
//! on their licences. The encoders and the containers are craft-libs'.

use std::io::Cursor;

use craft_audio::opus::Encoder as Opus;
use craft_media::isobmff::{Brand, CodecConfig, FourCc, Mp4Writer, OpusConfig, SampleEntry, TrackConfig, VpcConfig, WriteSample, WriterOptions};
use craft_media::matroska::{MkvWriter, MuxOptions, TrackKind, TrackSpec};
use craft_video::vp9::{EncoderConfig, Vp9Encoder, rgba_to_yuv420};

use crate::{MediaError, Result};

/// The file a video is written as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    Mp4,
    WebM,
}

/// Sound is 48 kHz stereo, in packets of 20 ms.
pub const RATE: u32 = 48_000;
/// Samples per channel in one packet.
pub const PACKET: usize = Opus::FRAME_SIZE;
/// Ticks per second of the pictures' clock.
const TICKS: u32 = 90_000;
const SOUND_BITS: u32 = 128_000;
/// Longest side.
pub const MAX_SIDE: u32 = 3840;

enum Mux {
    Mp4(Box<Mp4Writer<Cursor<Vec<u8>>>>),
    WebM(Box<MkvWriter<Cursor<Vec<u8>>>>),
}

/// A video being written. Pictures and sound go in in the order of their time.
pub struct VideoOut {
    width: u32,
    height: u32,
    pictures: Vp9Encoder,
    sound: Option<Opus>,
    mux: Mux,
    /// End of the last picture (ticks), and the packets of sound written.
    at: u64,
    packets: u64,
    bytes: u64,
}

fn failed(e: impl std::fmt::Display) -> MediaError {
    MediaError::Unsupported(format!("writing this video: {e}"))
}

/// The lowest VP9 level (×10) with room for pictures of this size, 30 a second (VP9 levels, Annex A).
/// Players refuse a file that states none.
fn level(width: u32, height: u32) -> u8 {
    match u64::from(width) * u64::from(height) {
        0..=245_760 => 30,
        245_761..=983_040 => 31,
        983_041..=2_228_224 => 40,
        _ => 51,
    }
}

impl VideoOut {
    /// `width` and `height` are even; `quality` is 1 to 99.
    pub fn new(wrap: Wrap, width: u32, height: u32, frame_rate: f64, quality: u8, with_sound: bool) -> Result<VideoOut> {
        let fits = |v: u32| (16..=MAX_SIDE).contains(&v) && v.is_multiple_of(2);
        if !fits(width) || !fits(height) {
            return Err(MediaError::Unsupported(format!("a video of {width}×{height} pixels")));
        }
        let cfg = EncoderConfig { width, height, quality: quality.clamp(1, 99), frame_rate, keyframe_interval: 150, ..Default::default() };
        let sound = if with_sound { Some(Opus::new(2, SOUND_BITS).map_err(failed)?) } else { None };
        let pre_skip = sound.as_ref().map_or(0, Opus::pre_skip);
        let mux = match wrap {
            Wrap::Mp4 => {
                let mut m = Mp4Writer::new(Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).map_err(failed)?;
                let vp9 = VpcConfig {
                    profile: 0,
                    level: level(width, height),
                    bit_depth: 8,
                    chroma_subsampling: 1,
                    full_range: false,
                    colour_primaries: 1,
                    transfer_characteristics: 1,
                    matrix_coefficients: 1,
                    codec_init: vec![],
                };
                let entry = SampleEntry::video(FourCc(*b"vp09"), CodecConfig::Vp9(vp9), width as u16, height as u16);
                m.add_track(TrackConfig::new(entry, TICKS)).map_err(failed)?;
                if with_sound {
                    let opus = OpusConfig { output_channels: 2, pre_skip, input_sample_rate: RATE, ..Default::default() };
                    let entry = SampleEntry::audio(FourCc(*b"Opus"), CodecConfig::Opus(opus), 2, f64::from(RATE), 16);
                    // The decoder's warm-up is not part of the sound (Opus in ISO BMFF §4.4, §4.3.6.2).
                    let track = TrackConfig { media_start: Some(i64::from(pre_skip)), roll_distance: Some(-4), ..TrackConfig::new(entry, RATE) };
                    m.add_track(track).map_err(failed)?;
                }
                Mux::Mp4(Box::new(m))
            }
            Wrap::WebM => {
                let mut tracks = vec![TrackSpec { video_size: Some((width, height)), ..TrackSpec::new(TrackKind::Video, "V_VP9") }];
                if let Some(opus) = &sound {
                    tracks.push(TrackSpec {
                        codec_private: opus.opus_head(),
                        audio: Some((f64::from(RATE), 2, None)),
                        codec_delay_ns: u64::from(pre_skip) * 1_000_000_000 / u64::from(RATE),
                        seek_pre_roll_ns: 80_000_000,
                        ..TrackSpec::new(TrackKind::Audio, "A_OPUS")
                    });
                }
                let opts = MuxOptions { doc_type: "webm".into(), writing_app: "Nexus Slide".into(), ..Default::default() };
                Mux::WebM(Box::new(MkvWriter::new(Cursor::new(Vec::new()), tracks, opts).map_err(failed)?))
            }
        };
        Ok(VideoOut { width, height, pictures: Vp9Encoder::new(cfg), sound, mux, at: 0, packets: 0, bytes: 0 })
    }

    /// Seconds of pictures written.
    pub fn seconds(&self) -> f64 {
        self.at as f64 / f64::from(TICKS)
    }

    /// Seconds of sound written.
    pub fn sound_seconds(&self) -> f64 {
        self.packets as f64 * PACKET as f64 / f64::from(RATE)
    }

    /// Size of the pictures and the sound so far.
    pub fn bytes_written(&self) -> u64 {
        self.bytes
    }

    /// One picture (opaque RGBA) shown until `until` seconds from the start. `cut`: it has little in
    /// common with the one before (a new slide), so it is coded whole. An `until` that is not after
    /// the last picture's writes nothing.
    pub fn picture(&mut self, rgba: &[u8], until: f64, cut: bool) -> Result<()> {
        let end = (until * f64::from(TICKS)).round();
        let end = if end.is_finite() && end > 0.0 { end as u64 } else { 0 };
        let Some(ticks) = end.checked_sub(self.at).filter(|t| *t > 0).and_then(|t| u32::try_from(t).ok()) else { return Ok(()) };
        let (y, u, v) = rgba_to_yuv420(rgba, self.width, self.height, false);
        let f = self.pictures.encode_frame(&y, &u, &v, cut);
        if f.is_empty() {
            return Err(failed("a picture has the wrong size"));
        }
        match &mut self.mux {
            Mux::Mp4(m) => {
                m.write_sample(0, WriteSample { data: &f.data, duration: ticks, composition_offset: 0, is_sync: f.key }).map_err(failed)?
            }
            Mux::WebM(m) => {
                let ns = |t: u64| t * 100_000 / 9;
                m.write_frame(0, ns(self.at) as i64, f.key, &f.data, Some(ns(u64::from(ticks)))).map_err(failed)?;
            }
        }
        self.at = end;
        self.bytes += f.data.len() as u64;
        Ok(())
    }

    /// The next 20 ms of sound: [`PACKET`] samples, left and right in turn.
    pub fn sound(&mut self, pcm: &[f32]) -> Result<()> {
        let Some(enc) = self.sound.as_mut() else { return Ok(()) };
        let packet = enc.encode_float(pcm).map_err(failed)?;
        match &mut self.mux {
            Mux::Mp4(m) => {
                m.write_sample(1, WriteSample { data: &packet, duration: PACKET as u32, composition_offset: 0, is_sync: true }).map_err(failed)?;
            }
            Mux::WebM(m) => {
                // The stored time adds the warm-up back.
                let pre_skip = u64::from(enc.pre_skip()) * 1_000_000_000 / u64::from(RATE);
                let at = self.packets * 20_000_000;
                m.write_frame(1, at as i64 - pre_skip as i64, true, &packet, Some(20_000_000)).map_err(failed)?;
            }
        }
        self.packets += 1;
        self.bytes += packet.len() as u64;
        Ok(())
    }

    /// The whole file.
    pub fn finish(self) -> Result<Vec<u8>> {
        Ok(match self.mux {
            Mux::Mp4(m) => m.finish_faststart().map_err(failed)?.into_inner(),
            Mux::WebM(m) => m.finish().map_err(failed)?.into_inner(),
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::sync::Arc;

    fn plain(rgb: [u8; 3], w: u32, h: u32) -> Vec<u8> {
        [rgb[0], rgb[1], rgb[2], 255].repeat((w * h) as usize)
    }

    /// What is written plays back: the pictures at their times and in their colours, the sound at
    /// its length and loudness.
    #[test]
    fn a_written_video_reads_back() {
        for wrap in [Wrap::Mp4, Wrap::WebM] {
            let mut out = VideoOut::new(wrap, 160, 90, 30.0, 85, true).unwrap();
            for (i, rgb) in [[220, 30, 30], [30, 160, 60]].into_iter().enumerate() {
                out.picture(&plain(rgb, 160, 90), (i + 1) as f64, true).unwrap();
                while out.sound_seconds() + 1e-9 < out.seconds() {
                    let at = (out.sound_seconds() * f64::from(RATE)).round();
                    let tone = |n: usize| (((at + (n / 2) as f64) * 440.0 / f64::from(RATE)) * std::f64::consts::TAU).sin() as f32 * 0.5;
                    out.sound(&(0..PACKET * 2).map(tone).collect::<Vec<f32>>()).unwrap();
                }
            }
            let bytes = Arc::new(out.finish().unwrap());
            let info = crate::probe::probe(&bytes).unwrap();
            assert!((info.duration() - 2.0).abs() < 0.1, "{wrap:?}: {}", info.duration());
            let mut d = crate::video::VideoDecoder::open(bytes.clone()).unwrap();
            let (a, b) = (d.next_frame().unwrap().unwrap(), d.next_frame().unwrap().unwrap());
            assert!(a.time < 0.05 && (b.time - 1.0).abs() < 0.05, "{wrap:?}: {} {}", a.time, b.time);
            assert!(a.rgba[0] > 180 && a.rgba[1] < 70 && b.rgba[1] > 120 && b.rgba[0] < 70, "{wrap:?}");
            let pcm = crate::audio::decode(&bytes).unwrap();
            assert!((pcm.duration() - 2.0).abs() < 0.1 && (pcm.rms() - 0.35).abs() < 0.08, "{wrap:?}: {} {}", pcm.duration(), pcm.rms());
        }
    }

    #[test]
    fn sizes_no_encoder_takes_are_refused() {
        for (w, h) in [(0, 90), (161, 90), (MAX_SIDE + 2, 90)] {
            assert!(VideoOut::new(Wrap::Mp4, w, h, 30.0, 85, false).is_err(), "{w}×{h}");
        }
    }
}
