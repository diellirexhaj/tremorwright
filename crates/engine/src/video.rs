//! Opens films with what Windows brings along, or with FFmpeg if that is on the computer. Writes H.264.

use crate::clip::{Clip, Limits, fit, shrink};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Lets another thread watch and stop a long job.
#[derive(Default)]
pub struct Job {
    pub done: AtomicUsize,
    pub all: AtomicUsize,
    pub stop: AtomicBool,
}

impl Job {
    pub fn begin(&self, all: usize) {
        self.done.store(0, Ordering::Relaxed);
        self.all.store(all, Ordering::Relaxed);
    }
    pub fn step(&self) {
        self.done.fetch_add(1, Ordering::Relaxed);
    }
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    pub fn part(&self) -> f32 {
        self.done.load(Ordering::Relaxed) as f32 / self.all.load(Ordering::Relaxed).max(1) as f32
    }
}

pub fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// A variable, the PATH, or the copy that Python's imageio brings along.
pub fn ffmpeg() -> Option<PathBuf> {
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let own = std::env::var_os("TREMORWRIGHT_FFMPEG").map(PathBuf::from);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut all: Vec<PathBuf> = own.into_iter().chain(std::env::split_paths(&path).filter(|p| p.is_absolute()).map(|p| p.join(name))).collect();
    let base = |v: &str, more: &str| std::env::var_os(v).map(|d| PathBuf::from(d).join(more));
    for python in [base("APPDATA", "Python"), base("LOCALAPPDATA", "Programs/Python")]
        .into_iter()
        .flatten()
        .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
    {
        for site in ["site-packages", "Lib/site-packages"] {
            let dir = python.path().join(site).join("imageio_ffmpeg").join("binaries");
            all.extend(std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "exe")));
        }
    }
    all.into_iter().find(|p| p.is_file())
}

pub fn open(file: &Path, limits: Limits, job: &Job) -> Result<Clip, String> {
    if !file.is_file() {
        return Err(format!("{} is not there.", file.display()));
    }
    #[cfg(windows)]
    let first = win::open(file, limits, job);
    #[cfg(not(windows))]
    let first: Result<Clip, String> = Err("only FFmpeg opens films here".into());
    let mut clip = match first {
        Ok(c) => c,
        Err(_) if job.stopped() => return Err("stopped".into()),
        Err(e) => match ffmpeg() {
            Some(f) => with_ffmpeg(&f, file, limits, job)?,
            None => {
                return Err(format!(
                    "Windows cannot open this film ({e}). iPhones save HEVC by default: set Camera > Formats to Most Compatible, or put FFmpeg on the PATH."
                ));
            }
        },
    };
    if clip.len() < 16 {
        return Err("This film has fewer than 16 pictures. Film for a few seconds.".into());
    }
    clip.name = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    clip.settle();
    Ok(clip)
}

/// Turns one NV12 picture clockwise.
fn turn(w: usize, h: usize, y: Box<[u8]>, uv: Box<[u8]>, by: u32) -> (usize, usize, Box<[u8]>, Box<[u8]>) {
    fn go(p: &[u8], w: usize, h: usize, n: usize, by: u32) -> Box<[u8]> {
        let mut out = Vec::with_capacity(p.len());
        let (tw, th) = if by == 180 { (w, h) } else { (h, w) };
        for r in 0..th {
            for c in 0..tw {
                let (x, y) = match by {
                    90 => (r, h - 1 - c),
                    180 => (w - 1 - c, h - 1 - r),
                    _ => (w - 1 - r, c),
                };
                out.extend_from_slice(&p[(y * w + x) * n..(y * w + x) * n + n]);
            }
        }
        out.into()
    }
    if by == 0 {
        return (w, h, y, uv);
    }
    let (y, uv) = (go(&y, w, h, 1, by), go(&uv, w / 2, h / 2, 2, by));
    if by == 180 { (w, h, y, uv) } else { (h, w, y, uv) }
}

fn with_ffmpeg(program: &Path, file: &Path, limits: Limits, job: &Job) -> Result<Clip, String> {
    let ask = quiet(program).args(["-hide_banner", "-nostdin", "-i"]).arg(file).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    let said = String::from_utf8_lossy(&ask.stderr).into_owned();
    let line = said.lines().find(|l| l.contains("Video:")).ok_or("There is no picture in this file.")?;
    let mut size = line
        .split([',', ' '])
        .find_map(|p| p.split_once('x').and_then(|(a, b)| Some([a.parse::<usize>().ok()?, b.parse::<usize>().ok()?])))
        .filter(|s| s[0] > 15 && s[1] > 15)
        .ok_or("The size of the film is unknown.")?;
    let fps: f64 = line.split(',').find_map(|p| p.trim().strip_suffix(" fps")?.parse().ok()).unwrap_or(30.0);
    let long: f64 = said
        .lines()
        .find_map(|l| l.trim().strip_prefix("Duration: "))
        .and_then(|l| l.split(',').next().map(|t| t.split(':').filter_map(|p| p.parse::<f64>().ok()).fold(0.0, |a, b| a * 60.0 + b)))
        .unwrap_or(10.0);
    let turned = said
        .lines()
        .find_map(|l| l.split_once("rotation of ")?.1.split_whitespace().next()?.parse::<f64>().ok())
        .map_or(0, |d| (-d).rem_euclid(360.0).round() as u32);
    if turned % 180 == 90 {
        size.swap(0, 1);
    }
    let all = (long * fps).round().max(1.0) as usize;
    let [w, h] = fit(size, all, limits);
    job.begin(all.min(limits.pictures));
    let mut child = quiet(program)
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(file)
        .args(["-map", "0:v:0", "-an", "-sn", "-fps_mode", "passthrough", "-frames:v", &limits.pictures.to_string()])
        .args(["-vf", &format!("scale={w}:{h}:flags=area:out_color_matrix=bt709:out_range=tv,showinfo=checksum=0"), "-pix_fmt", "nv12", "-f", "rawvideo", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut errors = child.stderr.take().unwrap();
    let words = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = errors.read_to_end(&mut s);
        String::from_utf8_lossy(&s).into_owned()
    });
    let mut from = child.stdout.take().unwrap();
    let mut clip = Clip { w, h, fps, turned, file_size: size, ..Default::default() };
    let mut px = vec![0u8; w * h * 3 / 2];
    while from.read_exact(&mut px).is_ok() {
        if job.stopped() {
            let _ = child.kill();
            break;
        }
        clip.y.push(px[..w * h].into());
        clip.uv.push(px[w * h..].into());
        job.step();
    }
    drop(from);
    let _ = child.wait();
    if job.stopped() {
        return Err("stopped".into());
    }
    let said = words.join().unwrap_or_default();
    clip.times = said.lines().filter(|l| l.contains("showinfo")).filter_map(|l| l.split_once("pts_time:")?.1.split_whitespace().next()?.parse().ok()).collect();
    if clip.times.len() < clip.len() {
        clip.times = (0..clip.len()).map(|k| k as f64 / fps).collect();
    }
    clip.times.truncate(clip.len());
    clip.left_out = all.saturating_sub(clip.len());
    if clip.is_empty() { Err(said.lines().last().unwrap_or("FFmpeg could not open the film").into()) } else { Ok(clip) }
}

#[cfg(windows)]
pub use win::Writer;

#[cfg(windows)]
mod win {
    use super::*;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::core::{GUID, HSTRING};

    const FIRST: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

    fn told(e: windows::core::Error) -> String {
        let words = e.message();
        if words.is_empty() { format!("error {:#x}", e.code().0) } else { words.trim().into() }
    }

    fn start() -> windows::core::Result<()> {
        // SAFETY: both may be called again in any thread.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE)
        }
    }

    fn pair(v: u64) -> [usize; 2] {
        [(v >> 32) as usize, (v & 0xffff_ffff) as usize]
    }

    pub fn open(file: &Path, limits: Limits, job: &Job) -> Result<Clip, String> {
        start().map_err(told)?;
        // SAFETY: plain calls on objects that live long enough. The bytes of a buffer are only read while it is locked.
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 1).map_err(told)?;
            let a = a.ok_or("no attributes")?;
            a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1).map_err(told)?;
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(file), &a).map_err(told)?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).map_err(told)?;
            reader.SetStreamSelection(FIRST, true).map_err(told)?;
            let native = reader.GetNativeMediaType(FIRST, 0).map_err(told)?;
            let turned = native.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) % 360;
            let rate = native.GetUINT64(&MF_MT_FRAME_RATE).map(pair).unwrap_or([30, 1]);
            let fps = rate[0] as f64 / rate[1].max(1) as f64;
            let wish = MFCreateMediaType().map_err(told)?;
            wish.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(told)?;
            wish.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12).map_err(told)?;
            reader.SetCurrentMediaType(FIRST, None, &wish).map_err(told)?;
            let long = reader
                .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
                .ok()
                .and_then(|v: PROPVARIANT| u64::try_from(&v).ok())
                .unwrap_or(0) as f64
                / 1e7;
            let all = ((long * fps).round() as usize).max(1);
            job.begin(all.min(limits.pictures));
            let shape = || -> Result<([usize; 2], usize), String> {
                let now = reader.GetCurrentMediaType(FIRST).map_err(told)?;
                let [w, h] = pair(now.GetUINT64(&MF_MT_FRAME_SIZE).map_err(told)?);
                let mut seen = [w, h];
                let mut area = MFVideoArea::default();
                let bytes = std::slice::from_raw_parts_mut((&raw mut area).cast::<u8>(), size_of::<MFVideoArea>());
                if now.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None).is_ok() && area.Area.cx > 0 && area.OffsetX.value == 0 && area.OffsetY.value == 0 {
                    seen = [area.Area.cx as usize, area.Area.cy as usize];
                }
                Ok((seen, h))
            };
            let (mut seen, mut rows) = shape()?;
            let mut size = fit(seen, all, limits);
            let mut clip = Clip { fps, turned, file_size: seen, ..Default::default() };
            while clip.len() < limits.pictures {
                if job.stopped() {
                    return Err("stopped".into());
                }
                let (mut flags, mut at, mut sample) = (0, 0, None);
                reader.ReadSample(FIRST, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample)).map_err(told)?;
                if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                    (seen, rows) = shape()?;
                    if clip.is_empty() {
                        size = fit(seen, all, limits);
                        clip.file_size = seen;
                    }
                }
                if let Some(sample) = sample {
                    let b = sample.ConvertToContiguousBuffer().map_err(told)?;
                    let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
                    b.Lock(&mut p, None, Some(&mut n)).map_err(told)?;
                    let bytes = std::slice::from_raw_parts(p, n as usize);
                    let stride = bytes.len() * 2 / 3 / rows;
                    let made = (stride >= seen[0]).then(|| shrink(bytes, stride, rows, [seen[0] / 2 * 2, seen[1] / 2 * 2], size));
                    b.Unlock().map_err(told)?;
                    let (y, uv) = made.ok_or("the pictures have an unknown layout")?;
                    let (w, h, y, uv) = turn(size[0], size[1], y, uv, turned);
                    (clip.w, clip.h) = (w, h);
                    clip.y.push(y);
                    clip.uv.push(uv);
                    clip.times.push(at as f64 / 1e7);
                    job.step();
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    break;
                }
            }
            if turned % 180 == 90 {
                clip.file_size.swap(0, 1);
            }
            clip.left_out = if clip.len() == limits.pictures { all.saturating_sub(clip.len()) } else { 0 };
            Ok(clip)
        }
    }

    /// Writes pictures into an MP4 file.
    pub struct Writer {
        writer: IMFSinkWriter,
        stream: u32,
        size: [u32; 2],
        fps: u32,
        done: i64,
    }

    fn kind(format: &GUID, [w, h]: [u32; 2], fps: u32) -> windows::core::Result<IMFMediaType> {
        let pair = |a: u32, b: u32| (u64::from(a) << 32) | u64::from(b);
        // SAFETY: plain setters.
        unsafe {
            let k = MFCreateMediaType()?;
            k.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            k.SetGUID(&MF_MT_SUBTYPE, format)?;
            k.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            k.SetUINT64(&MF_MT_FRAME_SIZE, pair(w, h))?;
            k.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
            k.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
            k.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            k.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            k.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            Ok(k)
        }
    }

    impl Writer {
        /// `bits` for each second
        pub fn new(file: &Path, size: [u32; 2], fps: u32, bits: u32) -> Result<Self, String> {
            Self::open(file, size, fps, bits, true)
                .or_else(|_| Self::open(file, size, fps, bits, false))
                .map_err(|e| format!("Windows cannot write this film: {}", told(e)))
        }

        fn open(file: &Path, size: [u32; 2], fps: u32, bits: u32, card: bool) -> windows::core::Result<Self> {
            start()?;
            // SAFETY: every pointer belongs to an object or a local value that outlives its call.
            unsafe {
                let mut wish = None;
                MFCreateAttributes(&mut wish, 4)?;
                let wish = wish.ok_or_else(windows::core::Error::empty)?;
                wish.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, card.into())?;
                wish.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
                let writer = MFCreateSinkWriterFromURL(&HSTRING::from(file), None, &wish)?;
                let out = kind(&MFVideoFormat_H264, size, fps)?;
                out.SetUINT32(&MF_MT_AVG_BITRATE, bits)?;
                out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
                out.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
                let stream = writer.AddStream(&out)?;
                let plain = kind(&MFVideoFormat_NV12, size, fps)?;
                plain.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
                writer.SetInputMediaType(stream, &plain, None)?;
                writer.BeginWriting()?;
                Ok(Self { writer, stream, size, fps, done: 0 })
            }
        }

        /// Brightness, then U and V in turn at half the size.
        pub fn add_nv12(&mut self, y: &[u8], uv: &[u8]) -> Result<(), String> {
            let n = (self.size[0] * self.size[1]) as usize;
            if y.len() != n || uv.len() != n / 2 {
                return Err("a picture of the film has the wrong size".into());
            }
            let at = |k: i64| k * 10_000_000 / self.fps as i64;
            // SAFETY: the buffer has room for all bytes and is unlocked before use.
            unsafe {
                (|| {
                    let b = MFCreateMemoryBuffer((n * 3 / 2) as u32)?;
                    let mut to = std::ptr::null_mut();
                    b.Lock(&mut to, None, None)?;
                    let to = std::slice::from_raw_parts_mut(to, n * 3 / 2);
                    to[..n].copy_from_slice(y);
                    to[n..].copy_from_slice(uv);
                    b.Unlock()?;
                    b.SetCurrentLength((n * 3 / 2) as u32)?;
                    let s = MFCreateSample()?;
                    s.AddBuffer(&b)?;
                    s.SetSampleTime(at(self.done))?;
                    s.SetSampleDuration(at(self.done + 1) - at(self.done))?;
                    self.writer.WriteSample(self.stream, &s)
                })()
                .map_err(|e: windows::core::Error| format!("the encoder stopped: {}", told(e)))?;
            }
            self.done += 1;
            Ok(())
        }

        pub fn add_rgba(&mut self, px: &[u8]) -> Result<(), String> {
            let (y, uv) = super::nv12(px, self.size[0] as usize, self.size[1] as usize);
            self.add_nv12(&y, &uv)
        }

        pub fn end(self) -> Result<(), String> {
            // SAFETY: a plain call.
            unsafe { self.writer.Finalize() }.map_err(|e| format!("the film could not be written: {}", told(e)))
        }
    }
}

/// BT.709, limited range
pub fn nv12(px: &[u8], w: usize, h: usize) -> (Vec<u8>, Vec<u8>) {
    let y = px.as_chunks::<4>().0.iter().map(|p| (16.5 + 0.182_586 * p[0] as f32 + 0.614_231 * p[1] as f32 + 0.062_007 * p[2] as f32) as u8).collect();
    let mut uv = Vec::with_capacity(w * h / 2);
    for r in 0..h / 2 {
        for c in 0..w / 2 {
            let mut s = [0f32; 3];
            for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i = ((r * 2 + b) * w + c * 2 + a) * 4;
                (0..3).for_each(|k| s[k] += px[i + k] as f32 * 0.25);
            }
            uv.push((128.5 - 0.100_644 * s[0] - 0.338_572 * s[1] + 0.439_216 * s[2]) as u8);
            uv.push((128.5 + 0.439_216 * s[0] - 0.398_942 * s[1] - 0.040_274 * s[2]) as u8);
        }
    }
    (y, uv)
}
