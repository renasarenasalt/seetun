//! Media Foundation: the source reader opens the file, converts to RGB32 and seeks.

use std::path::Path;

use anyhow::{bail, Context, Result};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Media::MediaFoundation::{
    IMFAttributes, IMFSourceReader, MFCreateAttributes, MFCreateMediaType, MFCreateSourceReaderFromURL,
    MFMediaType_Video, MFShutdown, MFStartup, MFVideoFormat_RGB32, MFSTARTUP_FULL, MF_MT_DEFAULT_STRIDE,
    MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_PD_DURATION, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
    MF_VERSION,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

use crate::VideoInfo;

const FIRST_VIDEO_STREAM: u32 = 0xFFFF_FFFC;
const MEDIA_SOURCE: u32 = 0xFFFF_FFFF;
const END_OF_STREAM: u32 = 0x2;

/// Starts Media Foundation and stops it when dropped.
struct Session;

impl Session {
    fn start() -> Result<Session> {
        unsafe {
            // Already initialised differently by the caller is fine.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL).context("Media Foundation did not start")?;
        }
        Ok(Session)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}

fn open(path: &Path) -> Result<IMFSourceReader> {
    if !path.is_file() {
        bail!("the file {} does not exist", path.display());
    }
    unsafe {
        let mut attributes: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attributes, 1)?;
        let attributes = attributes.context("no attributes")?;
        // Lets the reader convert the picture to RGB for us.
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        let url = HSTRING::from(path.as_os_str());
        MFCreateSourceReaderFromURL(PCWSTR(url.as_ptr()), &attributes)
            .with_context(|| format!("Windows cannot read {}; the codec may be missing", path.display()))
    }
}

fn size_of(reader: &IMFSourceReader) -> Result<(u32, u32)> {
    unsafe {
        let native = reader
            .GetNativeMediaType(FIRST_VIDEO_STREAM, 0)
            .context("the file has no video")?;
        let packed = native.GetUINT64(&MF_MT_FRAME_SIZE)?;
        Ok(((packed >> 32) as u32, (packed & 0xFFFF_FFFF) as u32))
    }
}

fn duration_ms(reader: &IMFSourceReader) -> u64 {
    unsafe {
        reader
            .GetPresentationAttribute(MEDIA_SOURCE, &MF_PD_DURATION)
            .ok()
            .and_then(|value| u64::try_from(&value).ok())
            // Media Foundation counts in units of 100 nanoseconds.
            .map_or(0, |units| units / 10_000)
    }
}

pub fn probe(path: &Path) -> Result<VideoInfo> {
    let _session = Session::start()?;
    let reader = open(path)?;
    let (width, height) = size_of(&reader)?;
    if width == 0 || height == 0 {
        bail!("the video has no size");
    }
    Ok(VideoInfo {
        width,
        height,
        duration_ms: duration_ms(&reader),
    })
}

pub fn frame_at_tenth(path: &Path) -> Result<image::RgbaImage> {
    let _session = Session::start()?;
    let reader = open(path)?;
    let (width, height) = size_of(&reader)?;
    unsafe {
        let wanted = MFCreateMediaType()?;
        wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        reader
            .SetCurrentMediaType(FIRST_VIDEO_STREAM, None, &wanted)
            .context("this video cannot be converted to a picture")?;
        // A negative stride means the rows are stored bottom to top.
        let current = reader.GetCurrentMediaType(FIRST_VIDEO_STREAM)?;
        let stride = current
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .map_or((width * 4) as i32, |s| s as i32);

        let duration = duration_ms(&reader);
        if duration > 0 {
            let position = PROPVARIANT::from((duration / 10 * 10_000) as i64);
            let _ = reader.SetCurrentPosition(&windows::core::GUID::zeroed(), &position);
        }
        for _ in 0..200 {
            let mut flags = 0u32;
            let mut sample = None;
            reader.ReadSample(FIRST_VIDEO_STREAM, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            if let Some(sample) = sample {
                let buffer = sample.ConvertToContiguousBuffer()?;
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut length = 0u32;
                buffer.Lock(&mut data, None, Some(&mut length))?;
                let bytes = std::slice::from_raw_parts(data, length as usize);
                let picture = bgrx_to_rgba(bytes, width, height, stride);
                let _ = buffer.Unlock();
                return picture;
            }
            if flags & END_OF_STREAM != 0 {
                break;
            }
        }
    }
    bail!("the video has no pictures")
}

fn bgrx_to_rgba(bytes: &[u8], width: u32, height: u32, stride: i32) -> Result<image::RgbaImage> {
    let row = stride.unsigned_abs() as usize;
    if row < (width * 4) as usize || bytes.len() < row * height as usize {
        bail!("the picture has an unexpected layout");
    }
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height as usize {
        let source = if stride < 0 { height as usize - 1 - y } else { y };
        let line = &bytes[source * row..source * row + (width * 4) as usize];
        for pixel in line.as_chunks::<4>().0 {
            rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }
    }
    image::RgbaImage::from_raw(width, height, rgba).context("the picture has the wrong size")
}
