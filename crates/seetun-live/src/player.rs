//! Plays one video into a wallpaper window with the Media Foundation media
//! engine in frame server mode: the engine decodes (on the GPU when it can) and
//! we copy one frame into the window's swap chain at the chosen frame rate.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use windows::core::{implement, Interface, Result as WinResult, BSTR};
use windows::Win32::Foundation::{HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11Multithread, ID3D11Texture2D, D3D11_BIND_RENDER_TARGET,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
    D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Media::MediaFoundation::{
    CLSID_MFMediaEngineClassFactory, IMFAttributes, IMFDXGIDeviceManager, IMFMediaEngine, IMFMediaEngineClassFactory,
    IMFMediaEngineNotify, IMFMediaEngineNotify_Impl, MFCreateAttributes, MFCreateDXGIDeviceManager, MFStartup,
    MFVideoNormalizedRect, MFARGB, MFSTARTUP_FULL, MF_MEDIA_ENGINE_CALLBACK, MF_MEDIA_ENGINE_DXGI_MANAGER,
    MF_MEDIA_ENGINE_EVENT_ERROR, MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA, MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, MF_VERSION,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

/// Flags written by the engine's own threads.
#[derive(Default)]
struct Events {
    ready: AtomicBool,
    error: AtomicU32,
}

#[implement(IMFMediaEngineNotify)]
struct Notify(Arc<Events>);

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, _param1: usize, param2: u32) -> WinResult<()> {
        if event == MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA.0 as u32 {
            self.0.ready.store(true, Ordering::SeqCst);
        } else if event == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 {
            self.0.error.store(param2.max(1), Ordering::SeqCst);
        }
        Ok(())
    }
}

pub struct Player {
    engine: IMFMediaEngine,
    swap: Option<IDXGISwapChain1>,
    device: ID3D11Device,
    _manager: IMFDXGIDeviceManager,
    video: (u32, u32),
    width: i32,
    height: i32,
    source: MFVideoNormalizedRect,
    last_pts: i64,
    pub frames: u64,
}

/// Starts Media Foundation for this process; call once.
pub fn startup() -> Result<()> {
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL).context("Media Foundation did not start") }
}

fn file_url(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/").replace(' ', "%20");
    format!("file:///{text}")
}

impl Player {
    /// Opens `file`, starting `start_at` seconds in. Nothing is drawn until `attach`,
    /// so a file that cannot be played leaves the current wallpaper alone.
    pub fn load(file: &Path, start_at: f64) -> Result<Player> {
        if !file.is_file() {
            bail!("the file {} does not exist", file.display());
        }
        unsafe {
            let mut device: Option<ID3D11Device> = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
            .context("no graphics device")?;
            let device = device.context("no graphics device")?;
            let multithread: ID3D11Multithread = device.cast()?;
            let _ = multithread.SetMultithreadProtected(true);

            let mut token = 0u32;
            let mut manager: Option<IMFDXGIDeviceManager> = None;
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.context("no device manager")?;
            manager.ResetDevice(&device, token)?;

            let events = Arc::new(Events::default());
            let notify: IMFMediaEngineNotify = Notify(events.clone()).into();
            let mut attributes: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attributes, 3)?;
            let attributes = attributes.context("no attributes")?;
            attributes.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manager)?;
            attributes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
            attributes.SetUINT32(
                &MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT,
                DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32,
            )?;

            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let engine = factory.CreateInstance(0, &attributes)?;
            engine.SetMuted(true)?;
            engine.SetLoop(false)?;
            engine.SetSource(&BSTR::from(file_url(file)))?;

            let started = Instant::now();
            while !events.ready.load(Ordering::SeqCst) {
                if events.error.load(Ordering::SeqCst) != 0 {
                    bail!(
                        "Windows cannot play this video (media error {}); the codec may be missing",
                        events.error.load(Ordering::SeqCst)
                    );
                }
                if started.elapsed() > Duration::from_secs(8) {
                    bail!("the video did not open in time");
                }
                std::thread::sleep(Duration::from_millis(20));
            }

            if start_at > 0.5 {
                let _ = engine.SetCurrentTime(start_at);
            }
            let (mut video_w, mut video_h) = (0u32, 0u32);
            engine.GetNativeVideoSize(Some(&mut video_w), Some(&mut video_h))?;
            Ok(Player {
                engine,
                swap: None,
                device,
                _manager: manager,
                video: (video_w, video_h),
                width: 0,
                height: 0,
                source: cover(0, 0, 1, 1),
                last_pts: -1,
                frames: 0,
            })
        }
    }

    /// Draws into the window `hwnd`, which is `width` by `height` pixels, and starts playing.
    pub fn attach(&mut self, hwnd: HWND, width: i32, height: i32) -> Result<()> {
        unsafe {
            let dxgi_device: IDXGIDevice = self.device.cast()?;
            let adapter = dxgi_device.GetAdapter()?;
            let dxgi_factory: IDXGIFactory2 = adapter.GetParent()?;
            let description = DXGI_SWAP_CHAIN_DESC1 {
                Width: width as u32,
                Height: height as u32,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                Flags: 0,
            };
            self.swap = Some(dxgi_factory.CreateSwapChainForHwnd(&self.device, hwnd, &description, None, None)?);
            self.width = width;
            self.height = height;
            self.source = cover(self.video.0, self.video.1, width, height);
            self.engine.Play()?;
        }
        Ok(())
    }

    /// Where the video is, in seconds.
    pub fn position(&self) -> f64 {
        unsafe { self.engine.GetCurrentTime() }
    }

    /// Stops the picture and the decoder's work but keeps the last frame on screen.
    pub fn pause(&self) {
        unsafe {
            let _ = self.engine.Pause();
        }
    }

    pub fn resume(&self) {
        unsafe {
            let _ = self.engine.Play();
        }
    }

    /// Copies the newest frame to the window. Call it at the chosen frame rate.
    pub fn tick(&mut self) -> Result<()> {
        let Some(swap) = self.swap.as_ref() else { return Ok(()) };
        unsafe {
            // Loop by hand: the engine's own loop rebuilds its pipeline at the end.
            if self.engine.IsEnded().as_bool() {
                self.engine.SetCurrentTime(0.0)?;
                self.engine.Play()?;
                self.last_pts = -1;
            }
            let pts = self.engine.OnVideoStreamTick()?;
            if pts == self.last_pts {
                return Ok(());
            }
            self.last_pts = pts;
            let back: ID3D11Texture2D = swap.GetBuffer(0)?;
            let target = RECT {
                left: 0,
                top: 0,
                right: self.width,
                bottom: self.height,
            };
            let border = MFARGB::default();
            self.engine
                .TransferVideoFrame(&back, Some(&self.source), &target, Some(&border))?;
            // Debugging aid: SEETUN_LIVE_DUMP=folder saves what is drawn and the frame as decoded.
            if self.frames == 90 {
                if let Some(folder) = std::env::var_os("SEETUN_LIVE_DUMP") {
                    let folder = std::path::PathBuf::from(folder);
                    let _ = dump_texture(&self.device, &back, &folder.join("drawn.bmp"));
                    let mut native: Option<ID3D11Texture2D> = None;
                    let description = D3D11_TEXTURE2D_DESC {
                        Width: self.video.0,
                        Height: self.video.1,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Usage: D3D11_USAGE_DEFAULT,
                        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                        ..Default::default()
                    };
                    if self
                        .device
                        .CreateTexture2D(&description, None, Some(&mut native))
                        .is_ok()
                    {
                        if let Some(native) = native {
                            let whole = RECT {
                                left: 0,
                                top: 0,
                                right: self.video.0 as i32,
                                bottom: self.video.1 as i32,
                            };
                            let _ = self.engine.TransferVideoFrame(&native, None, &whole, Some(&border));
                            let _ = dump_texture(&self.device, &native, &folder.join("native.bmp"));
                        }
                    }
                }
            }
            swap.Present(1, DXGI_PRESENT(0)).ok()?;
            self.frames += 1;
        }
        Ok(())
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // Frees the decoder and its textures now, not when the last reference goes.
        unsafe {
            let _ = self.engine.Shutdown();
        }
    }
}

/// The part of the video that fills the window without stretching it.
fn cover(video_w: u32, video_h: u32, width: i32, height: i32) -> MFVideoNormalizedRect {
    let whole = MFVideoNormalizedRect {
        left: 0.0,
        top: 0.0,
        right: 1.0,
        bottom: 1.0,
    };
    if video_w == 0 || video_h == 0 || height == 0 {
        return whole;
    }
    let video = video_w as f32 / video_h as f32;
    let window = width as f32 / height as f32;
    if video > window {
        let keep = window / video;
        let margin = (1.0 - keep) / 2.0;
        MFVideoNormalizedRect {
            left: margin,
            right: 1.0 - margin,
            ..whole
        }
    } else {
        let keep = video / window;
        let margin = (1.0 - keep) / 2.0;
        MFVideoNormalizedRect {
            top: margin,
            bottom: 1.0 - margin,
            ..whole
        }
    }
}

/// Writes `texture` (BGRA) as a 32-bit BMP.
unsafe fn dump_texture(device: &ID3D11Device, texture: &ID3D11Texture2D, path: &Path) -> Result<()> {
    let mut description = D3D11_TEXTURE2D_DESC::default();
    texture.GetDesc(&mut description);
    description.Usage = D3D11_USAGE_STAGING;
    description.BindFlags = Default::default();
    description.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    description.MiscFlags = Default::default();
    let mut staging: Option<ID3D11Texture2D> = None;
    device.CreateTexture2D(&description, None, Some(&mut staging))?;
    let staging = staging.context("no staging texture")?;
    let context = device.GetImmediateContext()?;
    context.CopyResource(&staging, texture);
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
    let (w, h) = (description.Width as usize, description.Height as usize);
    let mut out = Vec::with_capacity(54 + w * h * 4);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + w * h * 4) as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(-(h as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for row in 0..h {
        let line = std::slice::from_raw_parts((mapped.pData as *const u8).add(row * mapped.RowPitch as usize), w * 4);
        out.extend_from_slice(line);
    }
    context.Unmap(&staging, 0);
    std::fs::write(path, out)?;
    Ok(())
}
