//! NexusOffice: the slide show as a video (`file.export` with format `mp4` or `webm`).
//!
//! What a full-screen show plays, nobody clicking: transitions, animations, moving GIFs, video and
//! sound clips and transition sounds, each slide staying for its own timing or `secondsPerSlide`.
//! Animations that wait for a click are spread evenly over that time.
//!
//! The deck is planned first ([`plan`]: which slide, animation step and clip runs when) and then
//! written picture by picture. A picture is drawn and coded only when it differs from the last one,
//! so slides that stand still cost next to nothing.
//!
//! All parameters are hostile: sizes, times and lists are bounded, and so is the size of the file.

use std::collections::HashMap;
use std::sync::Arc;

use deckcraft_anim::{EffectTiming, Sequence, ShowState, Timeline, transition_frame, uses_slide_parts};
pub use deckcraft_media::nexus_video_out::Wrap;
use deckcraft_media::nexus_video_out::{PACKET, RATE, VideoOut};
use deckcraft_media::{Bytes, ClipParams, Frame, Pcm, VideoDecoder};
use deckcraft_model::{AnimClass, MediaClip, MediaId, Presentation, Shape, ShapeId, ShapeKind};
use deckcraft_render::{Image, ParaState, RenderOpts, ShapeState, SlidePart, SlideParts};
use serde_json::Value;

use crate::cmd::bad;
use crate::gif_export::{GifOptions, frame_size, on_white};
use crate::{EngineError, Result};

const CMD: &str = "file.export";

/// Pictures a second while something moves.
pub const FRAME_RATE: f64 = 30.0;
/// Frame width when none is given: 1280×720 for 16:9 slides.
pub const DEFAULT_WIDTH: u32 = 1280;
const QUALITY: u8 = 82;
/// A still picture is written again this often, so players can jump to about any second.
const REPEAT_SECONDS: f64 = 1.0;
/// Least time between two animations that wait for a click.
const CLICK_GAP: f64 = 0.5;
/// Longest transition or animation step played out.
const MAX_EFFECT_SECONDS: f64 = 60.0;
/// Longest video, and the largest file held in memory.
const MAX_SECONDS: f64 = 3.0 * 3600.0;
const MAX_BYTES: u64 = 1 << 30;

/// The error of an export its `progress` stopped.
pub const CANCELLED: &str = "the video export was cancelled";

/// What to export.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoOptions {
    pub wrap: Wrap,
    pub sound: bool,
    /// Slides with a timing of their own (Transitions ▸ Advance ▸ After) keep it.
    pub use_timings: bool,
    /// Frame width, slides and seconds a slide, as for a GIF.
    pub pictures: GifOptions,
}

/// A finished video.
#[derive(Clone, Debug)]
pub struct VideoOutput {
    pub bytes: Vec<u8>,
    pub seconds: f64,
    pub slides: usize,
    pub width: u32,
    pub height: u32,
}

impl VideoOptions {
    /// Read `{width?, secondsPerSlide?, slides?, includeHidden?, sound?: bool, useTimings?: bool}`;
    /// the first four as [`GifOptions::from_params`] does.
    pub fn from_params(wrap: Wrap, p: &Value) -> Result<Self> {
        let flag = |key: &str| match p.get(key) {
            None | Some(Value::Null) => Ok(true),
            Some(v) => v.as_bool().ok_or_else(|| bad(CMD, format!("`{key}` must be true or false"))),
        };
        let mut pictures = GifOptions::from_params(p)?;
        if p.get("width").is_none_or(Value::is_null) {
            pictures.width = DEFAULT_WIDTH;
        }
        Ok(VideoOptions { wrap, sound: flag("sound")?, use_timings: flag("useTimings")?, pictures })
    }

    /// Frame size: the slide's shape, both sides even (the colours are stored at half size).
    fn size(&self, doc: &Presentation) -> (u32, u32) {
        let (w, h) = frame_size(doc, self.pictures.width);
        let even = |v: u32| (v - v % 2).max(16);
        (even(w), even(h))
    }
}

// ---------- the plan ----------

/// One slide of the video; times in seconds from its start.
#[derive(Clone, Debug)]
struct Shot {
    slide: usize,
    start: f64,
    /// Length of the transition that brings the slide in (0: a cut).
    enter: f64,
    /// When each animation step starts, from the slide's start, and how long it moves (without end
    /// when an effect repeats until the next click).
    steps: Vec<(f64, f64)>,
    timeline: Timeline,
    end: f64,
}

/// A clip playing from `from` to `to` (seconds of the video); `skip` seconds of it had played before.
#[derive(Clone, Debug)]
struct Playing {
    shape: Option<ShapeId>,
    clip: MediaClip,
    from: f64,
    to: f64,
    skip: f64,
    /// Length of the media (0: unknown).
    length: f64,
}

impl Playing {
    fn params(&self) -> ClipParams {
        let c = &self.clip;
        ClipParams::from_ms(c.trim_start_ms, c.trim_end_ms, c.fade_in_ms, c.fade_out_ms, c.volume)
    }

    /// Seconds it plays if left alone (infinite when it loops or its length is unknown).
    fn runs(&self) -> f64 {
        let (a, b) = self.params().range(self.length);
        if self.clip.loop_play { f64::INFINITY } else { (b - a - self.skip).max(0.0) }
    }

    /// Time in the media at `t` of the video, held at the end; `None` before it starts.
    fn at(&self, t: f64) -> Option<f64> {
        if t < self.from {
            return None;
        }
        let (a, b) = self.params().range(self.length);
        let gone = t.min(self.to) - self.from + self.skip;
        let long = b - a;
        Some(if !long.is_finite() || gone < long {
            a + gone
        } else if self.clip.loop_play && long > 0.0 {
            a + gone % long
        } else {
            b
        })
    }
}

struct Plan {
    shots: Vec<Shot>,
    clips: Vec<Playing>,
    seconds: f64,
}

fn walk_clips(shapes: &[Shape], out: &mut Vec<(ShapeId, MediaClip)>) {
    for s in shapes {
        match &s.kind {
            ShapeKind::Media(m) => out.push((s.id, m.clone())),
            ShapeKind::Group { children, .. } => walk_clips(children, out),
            _ => {}
        }
    }
}

fn plan(doc: &Presentation, o: &VideoOptions) -> Result<Plan> {
    if o.pictures.slides.as_ref().map_or(doc.slides.len(), Vec::len) > crate::gif_export::MAX_FRAMES {
        return Err(bad(CMD, format!("a video can have at most {} slides; choose a range", crate::gif_export::MAX_FRAMES)));
    }
    let slides = o.pictures.frames(doc)?;
    let mut lengths: HashMap<MediaId, f64> = HashMap::new();
    let mut length = |id: MediaId| {
        *lengths.entry(id).or_insert_with(|| doc.media(id).and_then(|m| deckcraft_media::probe(&m.data).ok()).map_or(0.0, |i| i.duration()))
    };
    let mut p = Plan { shots: vec![], clips: vec![], seconds: 0.0 };
    for slide in slides {
        let Some(s) = doc.slides.get(slide) else { continue };
        let start = p.seconds;
        let tr = s.transition.as_ref();
        let enter = tr.filter(|t| t.kind != "none").map_or(0.0, |t| (f64::from(t.duration_ms) / 1000.0).min(MAX_EFFECT_SECONDS));
        let timeline = ShowState::timeline(doc, slide);

        // Sounds and clips of the slide before stop, except those that play on.
        let sound = tr.and_then(|t| t.sound);
        for c in p.clips.iter_mut().filter(|c| c.to > start) {
            let stays = match c.shape {
                Some(_) => c.clip.play_across_slides,
                None => sound.is_none() && !tr.is_some_and(|t| t.stop_sound),
            };
            if !stays {
                c.to = start;
            }
        }
        let mut play = |clips: &mut Vec<Playing>, shape: Option<ShapeId>, clip: MediaClip, from: f64, skip: f64| {
            let mut c = Playing { shape, from, to: f64::INFINITY, skip, length: length(clip.media), clip };
            c.to = from + c.runs();
            let to = c.to;
            clips.push(c);
            to
        };
        if let Some(media) = sound {
            let clip = MediaClip { media, volume: 1.0, loop_play: tr.is_some_and(|t| t.sound_loop), ..Default::default() };
            play(&mut p.clips, None, clip, start, 0.0);
        }

        // How long the slide stays once it is in: its timing, or the given seconds and what its own
        // clips need.
        let own = tr.and_then(|t| t.advance_after_ms).filter(|_| o.use_timings && doc.show.use_timings).map(|ms| f64::from(ms) / 1000.0);
        let mut stay = own.unwrap_or(o.pictures.seconds_per_slide).min(MAX_SECONDS);
        let mut on_slide = vec![];
        walk_clips(&s.shapes, &mut on_slide);
        for (id, clip) in on_slide.iter().filter(|(_, c)| c.autoplay) {
            let playing_on = p.clips.iter().any(|c| c.shape == Some(*id) && c.to > start && c.clip.media == clip.media);
            if !playing_on {
                let to = play(&mut p.clips, Some(*id), clip.clone(), start + enter, 0.0);
                if own.is_none() && to.is_finite() && !clip.play_across_slides {
                    stay = stay.max(to - start - enter);
                }
            }
        }

        // Animation steps: those that start by themselves at once, the others spread evenly.
        let n = if doc.show.without_animation { 0 } else { timeline.steps() };
        let moves = |k: usize| {
            let d = timeline.step_duration(k);
            if d.is_finite() { d.clamp(0.0, MAX_EFFECT_SECONDS) } else { MAX_EFFECT_SECONDS }
        };
        let total: f64 = (0..n).map(moves).sum();
        let clicks = (0..n).filter(|k| !timeline.step_is_auto(*k)).count();
        let gap = if n == 0 { 0.0 } else { ((stay - total) / (clicks + 1) as f64).max(CLICK_GAP) };
        let effects = timeline.effects();
        let mut at = enter;
        let mut steps = vec![];
        for k in 0..n {
            if !timeline.step_is_auto(k) {
                at += gap;
            }
            let runs_on = |e: &EffectTiming| e.until_next_click && e.step == k && e.sequence == Sequence::Main && e.class != AnimClass::Media;
            steps.push((at, if effects.iter().any(runs_on) { f64::INFINITY } else { moves(k) }));
            // What the step does to clips: Play, Pause, Stop.
            for cue in timeline.media_cues(k, f64::NEG_INFINITY, f64::INFINITY) {
                let when = start + at + cue.start.clamp(0.0, MAX_EFFECT_SECONDS);
                let Some((_, clip)) = on_slide.iter().find(|(id, _)| *id == cue.shape) else { continue };
                let last = p.clips.iter_mut().rev().find(|c| c.shape == Some(cue.shape));
                let playing = last.as_ref().is_some_and(|c| c.from <= when && c.to > when);
                match (s.animations.get(cue.anim).map_or("", |a| a.effect.as_str()), last) {
                    ("pause", Some(c)) if playing => c.to = when,
                    ("pause", Some(c)) => {
                        let skip = c.skip + (c.to - c.from);
                        play(&mut p.clips, Some(cue.shape), clip.clone(), when, skip);
                    }
                    ("stop", Some(c)) if playing => c.to = when,
                    ("stop", _) => {}
                    _ if playing => {}
                    _ => {
                        let to = play(&mut p.clips, Some(cue.shape), clip.clone(), when, 0.0);
                        if own.is_none() && to.is_finite() && !clip.play_across_slides {
                            stay = stay.max(to - start - enter);
                        }
                    }
                }
            }
            at += moves(k);
        }
        let end = start + (enter + stay).max(at + if n == 0 { 0.0 } else { gap });
        p.seconds = end;
        if p.seconds > MAX_SECONDS {
            return Err(bad(CMD, format!("the video would be longer than {} hours; choose fewer slides or less time on each", MAX_SECONDS / 3600.0)));
        }
        p.shots.push(Shot { slide, start, enter, steps, timeline, end });
    }
    for c in &mut p.clips {
        c.to = c.to.min(p.seconds);
    }
    Ok(p)
}

// ---------- pictures ----------

/// How shape `id` looks `t` seconds into animation step `step`.
fn shape_state(tl: &Timeline, id: ShapeId, step: usize, t: f64) -> ShapeState {
    let offset = |a: &deckcraft_anim::AnimState| deckcraft_geom::Vec2::new(a.offset_x, a.offset_y);
    let a = tl.state(id, None, step, t);
    ShapeState {
        visible: a.visible,
        opacity: a.opacity,
        offset: offset(&a),
        scale: (a.scale_x, a.scale_y),
        rotate: a.rotate,
        clip: a.clip,
        tint: a.tint,
        paras: tl
            .paragraph_targets(id)
            .into_iter()
            .map(|p| {
                let a = tl.state(id, Some(p), step, t);
                (p, ParaState { visible: a.visible, opacity: a.opacity, offset: offset(&a) })
            })
            .collect(),
    }
}

/// The moving GIFs of a slide: shape, file and how it is adjusted.
fn gifs<'a>(doc: &'a Presentation, shapes: &'a [Shape], out: &mut Vec<(ShapeId, &'a Bytes, &'a deckcraft_model::style::PictureAdjust)>) {
    for s in shapes {
        match &s.kind {
            ShapeKind::Picture { fill } => {
                if let Some(m) = doc.media(fill.media).filter(|m| m.data.starts_with(b"GIF8")) {
                    out.push((s.id, &m.data, &fill.adjust));
                }
            }
            ShapeKind::Group { children, .. } => gifs(doc, children, out),
            _ => {}
        }
    }
}

/// A video clip being decoded along with the show.
struct Film {
    decoder: VideoDecoder,
    shown: Option<Frame>,
    next: Option<Frame>,
    at: f64,
}

impl Film {
    fn open(bytes: &Bytes) -> Option<Film> {
        VideoDecoder::open(bytes.clone()).ok().map(|decoder| Film { decoder, shown: None, next: None, at: f64::NEG_INFINITY })
    }

    /// The picture at `t` seconds of the clip.
    fn picture(&mut self, t: f64) -> Option<&Frame> {
        if t + 0.001 < self.at || self.at == f64::NEG_INFINITY {
            self.decoder.seek(t);
            (self.shown, self.next) = (None, self.decoder.next_frame().ok().flatten());
        }
        self.at = t;
        while let Some(n) = self.next.take_if(|n| self.shown.is_none() || n.time <= t + 0.001) {
            self.shown = Some(n);
            self.next = self.decoder.next_frame().ok().flatten();
        }
        self.shown.as_ref()
    }
}

/// Draw `f`, cropped, over the box `at` (left, top, width, height in pixels) of an opaque picture.
fn put_film(img: &mut Image, f: &Frame, at: [f64; 4], crop: [f64; 4]) {
    let [x, y, w, h] = at;
    if !at.iter().all(|v| v.is_finite()) || w < 1.0 || h < 1.0 || f.width == 0 || f.height == 0 {
        return;
    }
    let [cl, ct, cr, cb] = crop.map(|v| if v.is_finite() { v.clamp(0.0, 0.99) } else { 0.0 });
    let (iw, ih) = (img.width as usize, img.height as usize);
    let (fw, fh) = (f.width as usize, f.height as usize);
    let range = |a: f64, len: f64, max: usize| a.round().clamp(0.0, max as f64) as usize..(a + len).round().clamp(0.0, max as f64) as usize;
    // Bilinear: source position and weight of every column, once.
    let source = |p: usize, a: f64, len: f64, lo: f64, hi: f64, n: usize| {
        let u = lo + ((p as f64 + 0.5 - a) / len) * (1.0 - lo - hi).max(0.01);
        let s = (u * n as f64 - 0.5).clamp(0.0, (n - 1) as f64);
        (s.floor() as usize, (s.floor() as usize + 1).min(n - 1), (s.fract() * 256.0) as u32)
    };
    let columns: Vec<_> = range(x, w, iw).map(|px| (px, source(px, x, w, cl, cr, fw))).collect();
    for py in range(y, h, ih) {
        let (y0, y1, wy) = source(py, y, h, ct, cb, fh);
        for (px, (x0, x1, wx)) in &columns {
            let texel = |xx: usize, yy: usize| f.rgba.get((yy * fw + xx) * 4..(yy * fw + xx) * 4 + 3);
            let (Some(a), Some(b), Some(c), Some(d)) = (texel(*x0, y0), texel(*x1, y0), texel(*x0, y1), texel(*x1, y1)) else { continue };
            let i = (py * iw + px) * 4;
            let Some(out) = img.pixels.get_mut(i..i + 3) else { continue };
            for k in 0..3 {
                let top = u32::from(a[k]) * (256 - wx) + u32::from(b[k]) * wx;
                let low = u32::from(c[k]) * (256 - wx) + u32::from(d[k]) * wx;
                out[k] = ((top * (256 - wy) + low * wy) >> 16) as u8;
            }
        }
    }
}

/// `top` (premultiplied) over the opaque `img`.
fn put_over(img: &mut Image, top: &Image) {
    if (img.width, img.height) != (top.width, top.height) {
        return;
    }
    for (d, s) in img.pixels.as_chunks_mut::<4>().0.iter_mut().zip(top.pixels.as_chunks::<4>().0) {
        if s[3] == 0 {
            continue;
        }
        let left = 255 - u32::from(s[3]);
        for k in 0..3 {
            d[k] = (u32::from(s[k]) + (u32::from(d[k]) * left + 127) / 255).min(255) as u8;
        }
    }
}

/// What a slide's picture depends on besides the slide: nothing changes while it stays the same.
#[derive(Clone, PartialEq, Debug)]
struct Look {
    /// The animation step, and the time in it while it moves.
    step: usize,
    t: Option<f64>,
    gifs: Vec<usize>,
    /// Films on show and the time each is at.
    films: Vec<(usize, f64)>,
}

struct Artist<'a> {
    doc: &'a Presentation,
    size: (u32, u32),
    scale: f64,
    films: HashMap<usize, Option<Film>>,
}

impl Artist<'_> {
    fn opts(&self) -> RenderOpts<'static> {
        RenderOpts { scale: self.scale, size: Some(self.size), ..Default::default() }
    }

    fn opaque(&self, img: &Image) -> Image {
        let (width, height) = self.size;
        Image { width, height, pixels: on_white(img, width, height) }
    }

    /// Slide of `shot` as it looks at `look`; `clips` are the plan's.
    fn draw(&mut self, shot: &Shot, look: &Look, gif_times: &[(ShapeId, f64)], clips: &[Playing]) -> Image {
        let t = look.t.unwrap_or(MAX_SECONDS);
        let state = |id: ShapeId| shape_state(&shot.timeline, id, look.step, t);
        let still = self.doc.show.without_animation || shot.timeline.steps() == 0;
        let opts = RenderOpts { state: if still { None } else { Some(&state) }, gif_times, ..self.opts() };
        let mut img = self.opaque(&deckcraft_render::render_slide(self.doc, shot.slide, &opts));
        let Some(slide) = self.doc.slides.get(shot.slide) else { return img };
        for (c, at) in &look.films {
            let Some(p) = clips.get(*c) else { continue };
            let Some(z) = slide.shapes.iter().position(|s| Some(s.id) == p.shape) else { continue };
            let Some(x) = slide.shapes.get(z).and_then(|s| s.xfrm) else { continue };
            if !still && !shape_state(&shot.timeline, slide.shapes[z].id, look.step, t).visible {
                continue;
            }
            let doc = self.doc;
            let film = self.films.entry(*c).or_insert_with(|| doc.media(p.clip.media).and_then(|m| Film::open(&m.data)));
            let Some(frame) = film.as_mut().and_then(|f| f.picture(*at)) else { continue };
            let k = self.scale;
            let place =
                if p.clip.full_screen { [0.0, 0.0, f64::from(self.size.0), f64::from(self.size.1)] } else { [x.x * k, x.y * k, x.w * k, x.h * k] };
            put_film(&mut img, frame, place, p.clip.crop);
            // Shapes stacked above the film show over it.
            if !p.clip.full_screen && z + 1 < slide.shapes.len() {
                let below: Vec<ShapeId> = slide.shapes.iter().take(z + 1).map(|s| s.id).collect();
                let over = RenderOpts { skip: &below, state: if still { None } else { Some(&state) }, gif_times, ..self.opts() };
                put_over(&mut img, &deckcraft_render::render_slide_part(self.doc, shot.slide, SlidePart::Content, &over));
            }
        }
        img
    }
}

/// Pictures of the transition into a slide.
struct Entrance<'a> {
    kind: &'a str,
    option: &'a str,
    parts: Option<SlideParts>,
    aspect: f64,
    /// Morph draws the shapes between the two slides itself.
    morph: bool,
}

// ---------- sound ----------

/// Mixes the clips playing at a time into packets.
struct Mixer<'a> {
    doc: &'a Presentation,
    decoded: HashMap<usize, Option<Arc<Pcm>>>,
    pcm: Vec<f32>,
}

impl Mixer<'_> {
    /// The packet that starts `from` seconds into the video.
    fn packet(&mut self, clips: &[Playing], from: f64) -> &[f32] {
        self.pcm.clear();
        self.pcm.resize(PACKET * 2, 0.0);
        let rate = f64::from(RATE);
        let end = from + PACKET as f64 / rate;
        for (i, c) in clips.iter().enumerate() {
            if c.to <= from {
                self.decoded.remove(&i);
                continue;
            }
            if c.from >= end {
                continue;
            }
            let doc = self.doc;
            let sound = self.decoded.entry(i).or_insert_with(|| {
                let pcm = deckcraft_media::audio::decode(&doc.media(c.clip.media)?.data).ok()?;
                Some(Arc::new(if pcm.rate == RATE { pcm } else { deckcraft_media::audio::resample(&pcm, RATE) }))
            });
            let Some(pcm) = sound else { continue };
            // The sound's own length settles where it loops or ends.
            let c = Playing { length: pcm.duration(), ..c.clone() };
            let params = c.params();
            for (n, out) in self.pcm.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let t = from + n as f64 / rate;
                if t >= c.to {
                    break;
                }
                let Some(at) = c.at(t) else { continue };
                let sample = (at * rate).round() as usize;
                if sample >= pcm.frames() {
                    continue;
                }
                let gain = params.gain(at, c.length);
                out[0] += pcm.at(sample, 0) * gain;
                out[1] += pcm.at(sample, usize::from(pcm.channels > 1)) * gain;
            }
        }
        for v in &mut self.pcm {
            *v = v.clamp(-1.0, 1.0);
        }
        &self.pcm
    }
}

// ---------- writing ----------

/// Write the video. `progress` is told how much is done (0 to 1) after each picture; when it
/// answers `false` the export stops with [`CANCELLED`].
pub fn encode(doc: &Presentation, o: &VideoOptions, progress: &mut dyn FnMut(f64) -> bool) -> Result<VideoOutput> {
    let plan = plan(doc, o)?;
    let size = o.size(doc);
    let scale = f64::from(size.0) / doc.slide_size.width;
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let failed = |e: deckcraft_media::MediaError| EngineError::Other(e.to_string());
    let with_sound = o.sound && !plan.clips.is_empty();
    let mut out = VideoOut::new(o.wrap, size.0, size.1, FRAME_RATE, QUALITY, with_sound).map_err(failed)?;
    let mut mixer = Mixer { doc, decoded: HashMap::new(), pcm: vec![] };
    let mut artist = Artist { doc, size, scale, films: HashMap::new() };
    // The picture on show: what was drawn last and when it was written last.
    let mut shown: Option<Image> = None;
    let mut before: Option<usize> = None;
    let total = plan.seconds.max(f64::MIN_POSITIVE);

    // Write `img` until `until`, with the sound up to there.
    let mut write = |img: &Image, until: f64, cut: bool| -> Result<()> {
        out.picture(&img.pixels, until, cut).map_err(failed)?;
        while with_sound && out.sound_seconds() < out.seconds() {
            let from = out.sound_seconds();
            out.sound(mixer.packet(&plan.clips, from)).map_err(failed)?;
        }
        if out.bytes_written() > MAX_BYTES {
            return Err(EngineError::Other("the video is too large; choose a smaller size or fewer slides".into()));
        }
        if progress((until / total).clamp(0.0, 1.0)) { Ok(()) } else { Err(EngineError::Other(CANCELLED.into())) }
    };

    for shot in &plan.shots {
        let Some(slide) = doc.slides.get(shot.slide) else { continue };
        let mut moving = vec![];
        gifs(doc, &slide.shapes, &mut moving);
        let films: Vec<usize> =
            (0..plan.clips.len()).filter(|i| plan.clips.get(*i).is_some_and(|c| c.clip.video && c.from < shot.end && c.to > shot.start)).collect();
        // Films of slides gone by are closed.
        artist.films.retain(|i, _| films.contains(i));

        // The slide as it looks `t` seconds after it came in, and its GIFs' clocks.
        let look = |t: f64| {
            let inside = (t - shot.enter).max(0.0);
            // The step that started last; before the first one, step 0 at its very beginning.
            let step = shot.steps.iter().rposition(|(at, _)| *at <= t);
            let (step, time) = match step.and_then(|k| shot.steps.get(k).map(|s| (k, s))) {
                Some((k, (at, moves))) if t - at < *moves => (k, Some(t - at)),
                Some((k, _)) => (k, None),
                None => (0, Some(0.0)),
            };
            let times: Vec<(ShapeId, f64)> = moving.iter().map(|(id, ..)| (*id, inside)).collect();
            let frames = moving.iter().map(|(_, data, adjust)| deckcraft_render::gif_frame(data, adjust, inside).map_or(0, |(f, _)| f)).collect();
            // A film shows the picture it is at, 30 a second.
            let at = |i: &usize| plan.clips.get(*i).and_then(|c| c.at(shot.start + t)).map(|m| (*i, (m * FRAME_RATE).floor() / FRAME_RATE));
            (Look { step, t: time, gifs: frames, films: films.iter().filter_map(at).collect() }, times)
        };

        // The transition: from the picture on show to the slide before its animations.
        let first = {
            let (l, times) = look(0.0);
            artist.draw(shot, &Look { films: vec![], ..l }, &times, &plan.clips)
        };
        let entrance = slide.transition.as_ref().filter(|_| shot.enter > 0.0).map(|t| {
            let (kind, option) = (t.kind.as_str(), t.option.as_str());
            Entrance {
                kind,
                option,
                parts: uses_slide_parts(kind, option).then(|| SlideParts::render(doc, before, shot.slide, &artist.opts())),
                aspect: doc.slide_size.width / doc.slide_size.height.max(1.0),
                morph: kind == "morph" && before.is_some() && before == shot.slide.checked_sub(1),
            }
        });
        if let Some(e) = &entrance {
            let n = (shot.enter * FRAME_RATE).ceil().max(1.0) as u32;
            for i in 0..n {
                let p = f64::from(i) / f64::from(n);
                let img = if e.morph {
                    artist.opaque(&deckcraft_render::render_transition(doc, shot.slide, p, &artist.opts()))
                } else {
                    let layers = transition_frame(e.kind, e.option, p, e.aspect);
                    deckcraft_render::composite_transition(shown.as_ref(), &first, e.parts.as_ref(), &layers)
                };
                write(&img, shot.start + shot.enter * f64::from(i + 1) / f64::from(n), false)?;
            }
        }

        // The slide itself, a picture whenever it looks different.
        let ticks = ((shot.end - shot.start - shot.enter) * FRAME_RATE).ceil().max(1.0) as u64;
        let time = |i: u64| (shot.enter + i as f64 / FRAME_RATE).min(shot.end - shot.start);
        let mut img = first;
        // Coded whole, so nothing is left of the slide before or of the movement.
        let mut cut = true;
        let mut last = None;
        let mut i = 0;
        while i < ticks {
            let (l, times) = look(time(i));
            if last.as_ref() != Some(&l) {
                img = artist.draw(shot, &l, &times, &plan.clips);
            }
            // It stays until it changes.
            let longest = (REPEAT_SECONDS * FRAME_RATE) as u64;
            let mut next = i + 1;
            while next < ticks && next - i < longest && look(time(next)).0 == l {
                next += 1;
            }
            let until = if next >= ticks { shot.end } else { shot.start + time(next) };
            write(&img, until, cut)?;
            cut = false;
            last = Some(l);
            i = next;
        }
        shown = Some(img);
        before = Some(shot.slide);
    }
    let seconds = out.seconds();
    Ok(VideoOutput { bytes: out.finish().map_err(failed)?, seconds, slides: plan.shots.len(), width: size.0, height: size.1 })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use serde_json::json;

    use super::*;
    use crate::Session;

    /// Slides with plain backgrounds.
    fn deck(colours: &[&str]) -> Session {
        let mut s = Session::new();
        s.execute("file.new", &json!({"blank": true})).unwrap();
        while s.doc().unwrap().doc.slides.len() < colours.len() {
            s.execute("slide.new", &json!({})).unwrap();
        }
        for (i, c) in colours.iter().enumerate() {
            s.execute("design.background", &json!({"color": c, "index": i})).unwrap();
        }
        s
    }

    fn video(doc: &Presentation, p: Value) -> VideoOutput {
        encode(doc, &VideoOptions::from_params(Wrap::Mp4, &p).unwrap(), &mut |_| true).unwrap()
    }

    /// The middle pixel of the picture on show at each of `times`.
    fn colours_at(v: &VideoOutput, times: &[f64]) -> Vec<[u8; 3]> {
        let bytes = Arc::new(v.bytes.clone());
        times
            .iter()
            .map(|t| {
                let f = deckcraft_media::poster_frame(&bytes, *t).unwrap();
                let i = ((f.height / 2 * f.width + f.width / 2) * 4) as usize;
                [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2]]
            })
            .collect()
    }

    /// Two seconds of a tone.
    fn tone() -> Vec<u8> {
        let samples: Vec<u8> =
            (0..16_000u32).flat_map(|i| (((f64::from(i) * 440.0 / 8000.0 * std::f64::consts::TAU).sin() * 12_000.0) as i16).to_le_bytes()).collect();
        let mut w = b"RIFF".to_vec();
        w.extend((36 + samples.len() as u32).to_le_bytes());
        w.extend(b"WAVEfmt ");
        w.extend(16u32.to_le_bytes());
        for v in [1u16, 1] {
            w.extend(v.to_le_bytes());
        }
        w.extend(8000u32.to_le_bytes());
        w.extend(16_000u32.to_le_bytes());
        for v in [2u16, 16] {
            w.extend(v.to_le_bytes());
        }
        w.extend(b"data");
        w.extend((samples.len() as u32).to_le_bytes());
        w.extend(samples);
        w
    }

    fn slide_mut(doc: &mut Presentation, i: usize) -> &mut deckcraft_model::Slide {
        Arc::make_mut(&mut doc.slides[i])
    }

    fn put_clip(doc: &mut Presentation, slide: usize, clip: MediaClip) {
        let id = ShapeId(900);
        let xfrm = Some(deckcraft_geom::Xfrm { x: 0.0, y: 0.0, w: doc.slide_size.width, h: doc.slide_size.height, ..Default::default() });
        slide_mut(doc, slide).shapes.push(Shape { id, xfrm, kind: ShapeKind::Media(clip), ..Default::default() });
    }

    #[test]
    fn each_slide_stays_for_its_time_and_a_timing_of_its_own_wins() {
        let mut s = deck(&["#E02020", "#20A040", "#2040E0"]);
        s.execute("slide.hide", &json!({"index": 2, "hidden": true})).unwrap();
        let mut doc = s.doc().unwrap().doc.as_ref().clone();
        slide_mut(&mut doc, 1).transition = Some(deckcraft_model::Transition { advance_after_ms: Some(500), ..Default::default() });
        let p = json!({"width": 160, "secondsPerSlide": 2});
        let v = video(&doc, p.clone());
        assert_eq!((v.slides, v.width, v.height), (2, 160, 90), "the hidden slide is left out");
        assert!((v.seconds - 2.5).abs() < 0.1, "{}", v.seconds);
        let c = colours_at(&v, &[0.5, 1.8, 2.2]);
        assert!(c[0][0] > 180 && c[1][0] > 180 && c[2][1] > 120 && c[2][0] < 80, "{c:?}");
        let mut without = p;
        without["useTimings"] = json!(false);
        assert!(video(&doc, without).seconds > v.seconds + 1.0);
    }

    #[test]
    fn a_transition_moves_between_the_slides() {
        let s = deck(&["#E02020", "#2040E0"]);
        let mut doc = s.doc().unwrap().doc.as_ref().clone();
        slide_mut(&mut doc, 1).transition =
            Some(deckcraft_model::Transition { kind: "fade".into(), option: "smoothly".into(), duration_ms: 1000, ..Default::default() });
        let v = video(&doc, json!({"width": 160, "secondsPerSlide": 1}));
        assert!((v.seconds - 3.0).abs() < 0.1, "{}", v.seconds);
        let c = colours_at(&v, &[0.5, 1.5, 2.5]);
        assert!(c[0][0] > c[1][0] && c[1][0] > c[2][0] && c[0][2] < c[1][2] && c[1][2] < c[2][2], "{c:?}");
    }

    #[test]
    fn an_animation_waiting_for_a_click_comes_by_itself() {
        let s = deck(&["#E02020"]);
        let mut doc = s.doc().unwrap().doc.as_ref().clone();
        let id = ShapeId(900);
        let (w, h) = (doc.slide_size.width, doc.slide_size.height);
        let xfrm = Some(deckcraft_geom::Xfrm { x: 0.0, y: 0.0, w, h, ..Default::default() });
        let fill = Some(deckcraft_model::Fill::Solid { color: deckcraft_model::ColorRef::rgb(deckcraft_model::Rgba::rgb(0x20, 0x40, 0xE0)) });
        slide_mut(&mut doc, 0).shapes.push(Shape { id, xfrm, fill, ..Default::default() });
        slide_mut(&mut doc, 0).animations.push(deckcraft_model::Animation {
            shape: id,
            class: AnimClass::Entrance,
            effect: "appear".into(),
            ..Default::default()
        });
        let v = video(&doc, json!({"width": 160, "secondsPerSlide": 4}));
        let c = colours_at(&v, &[0.5, 3.5]);
        assert!(c[0][0] > 180 && c[1][2] > 180, "{c:?}");
    }

    #[test]
    fn a_sound_is_heard_while_its_slide_is_shown_and_can_be_left_out() {
        let s = deck(&["#E02020", "#20A040"]);
        let mut doc = s.doc().unwrap().doc.as_ref().clone();
        let media = doc.add_media("t.wav", "audio/wav", tone()).unwrap();
        put_clip(&mut doc, 0, MediaClip { media, autoplay: true, volume: 1.0, ..Default::default() });
        let p = json!({"width": 160, "secondsPerSlide": 1});
        let v = video(&doc, p.clone());
        assert!((v.seconds - 3.0).abs() < 0.1, "the slide waits for its sound: {}", v.seconds);
        let pcm = deckcraft_media::audio::decode(&Arc::new(v.bytes)).unwrap();
        let loud = |a: f64, b: f64| {
            let at = |t: f64| (t * f64::from(pcm.rate)) as usize;
            (at(a)..at(b)).map(|i| pcm.at(i, 0).abs()).fold(0.0, f32::max)
        };
        assert!(loud(0.2, 1.8) > 0.2 && loud(2.2, 2.9) < 0.05, "{} {}", loud(0.2, 1.8), loud(2.2, 2.9));
        let mut quiet = p;
        quiet["sound"] = json!(false);
        assert!(deckcraft_media::audio::decode(&Arc::new(video(&doc, quiet).bytes)).is_err(), "no sound track");
    }

    #[test]
    fn a_film_on_a_slide_plays() {
        let mut film = VideoOut::new(Wrap::WebM, 160, 90, 30.0, 85, false).unwrap();
        for (i, rgb) in [[220u8, 30, 30], [30, 60, 220]].iter().enumerate() {
            film.picture(&[rgb[0], rgb[1], rgb[2], 255].repeat(160 * 90), (i + 1) as f64, true).unwrap();
        }
        let s = deck(&["#FFFFFF"]);
        let mut doc = s.doc().unwrap().doc.as_ref().clone();
        let media = doc.add_media("f.webm", "video/webm", film.finish().unwrap()).unwrap();
        put_clip(&mut doc, 0, MediaClip { media, video: true, autoplay: true, volume: 1.0, ..Default::default() });
        let v = video(&doc, json!({"width": 160, "secondsPerSlide": 1}));
        let c = colours_at(&v, &[0.5, 1.5]);
        assert!(c[0][0] > 180 && c[0][2] < 80 && c[1][2] > 180 && c[1][0] < 80, "{c:?}");
    }

    #[test]
    fn it_stops_when_told_to_and_refuses_what_makes_no_sense() {
        let s = deck(&["#E02020", "#20A040"]);
        let doc = &s.doc().unwrap().doc;
        let o = VideoOptions::from_params(Wrap::Mp4, &json!({"width": 160})).unwrap();
        let mut calls = 0;
        let r = encode(doc, &o, &mut |_| {
            calls += 1;
            false
        });
        assert!(r.is_err_and(|e| e.to_string().contains(CANCELLED)) && calls == 1);
        for p in [json!({"width": 1}), json!({"secondsPerSlide": -1}), json!({"sound": "loud"}), json!({"useTimings": 3})] {
            assert!(VideoOptions::from_params(Wrap::Mp4, &p).is_err(), "{p}");
        }
        for slides in [json!([]), json!([9])] {
            let o = VideoOptions::from_params(Wrap::Mp4, &json!({"slides": slides}));
            assert!(o.and_then(|o| encode(doc, &o, &mut |_| true)).is_err(), "{slides}");
        }
    }
}
