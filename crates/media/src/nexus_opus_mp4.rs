//! NexusOffice: Opus sound in an MP4, which symphonia does not decode: the sound of the videos this
//! app writes ([`crate::nexus_video_out`]) and of many made by others.

use craft_media::isobmff::{CodecConfig, TrackKind};

use crate::{Bytes, Container, MediaError, Pcm, Result};

/// The sound of an MP4 whose sound track is Opus; `None` for any other file.
pub(crate) fn decode(bytes: &Bytes) -> Option<Result<Pcm>> {
    let src: &[u8] = bytes;
    if Container::sniff(src) != Container::Mp4 {
        return None;
    }
    let file = craft_media::isobmff::open(src).ok()?;
    let track = file.track_of_kind(TrackKind::Audio)?;
    let t = file.tracks.get(track)?;
    let CodecConfig::Opus(config) = &t.entries.first()?.codec else { return None };
    let head = config.opus_head();
    let samples = t.samples.len();
    Some((|| {
        let mut dec = craft_audio::opus::Decoder::new(&head).map_err(|e| MediaError::Corrupt(e.to_string()))?;
        dec.set_trim_pre_skip(true);
        let channels = dec.channels() as u16;
        let mut out = Vec::new();
        for i in 0..samples {
            if crate::audio::MAX_PCM_SAMPLES.saturating_sub(out.len()) < usize::from(channels.max(1)) {
                break;
            }
            let Ok(p) = file.read_sample(src, track, i) else { continue };
            if p.is_empty() {
                continue;
            }
            match dec.decode(Some(&p)) {
                Ok(planes) => Pcm::push_planar(&planes, &mut out),
                Err(e) => log::debug!("opus sample {i}: {e}"),
            }
        }
        Ok(Pcm { rate: 48_000, channels, samples: out })
    })())
}
