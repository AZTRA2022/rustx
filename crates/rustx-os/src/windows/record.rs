//! Recording the screen under Windows: DXGI Desktop Duplication of the
//! primary monitor (the first output of the first adapter).
//!
//! Each tick asks `AcquireNextFrame` for the desktop image, copies it to
//! a staging texture the CPU can read, maps it and keeps the requested
//! rectangle as BGRA. When nothing changed on screen since the last
//! tick, Windows answers `DXGI_ERROR_WAIT_TIMEOUT` and the previous image
//! is delivered again, so the rate stays the one asked for.
//!
//! `DXGI_ERROR_ACCESS_LOST` (a mode change, the secure desktop, a
//! full-screen game taking over) reopens the duplication once.
//!
//! Type-checked (`cargo check --target x86_64-pc-windows-gnu`); never run.
//! Other monitors and window capture (`Windows.Graphics.Capture`) are
//! not done.

use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, IDXGIDevice,
    IDXGIOutput1, IDXGIOutputDuplication, IDXGIResource,
};
use windows::core::Interface;

use crate::clipboard::Image;
use crate::error::OsError;
use crate::record::{Grab, crop};
use crate::screen::Area;

fn said(what: &str) -> impl Fn(windows::core::Error) -> OsError + '_ {
    move |error| OsError::Platform(format!("{what}: {error}"))
}

struct Duplication {
    /// Holds the device the duplication and the textures belong to.
    _device: ID3D11Device,
    context: ID3D11DeviceContext,
    duplication: IDXGIOutputDuplication,
    /// The output's top-left corner on the desktop.
    origin: (i32, i32),
    size: (u32, u32),
    staging: ID3D11Texture2D,
}

impl Duplication {
    fn open() -> Result<Self, OsError> {
        let mut device = None;
        let mut context = None;
        // SAFETY: out-pointers to locals; every result is checked.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(said("no Direct3D 11 device"))?;
        }
        let device: ID3D11Device =
            device.ok_or_else(|| OsError::Platform("no Direct3D 11 device".to_string()))?;
        let context =
            context.ok_or_else(|| OsError::Platform("no Direct3D 11 context".to_string()))?;
        // SAFETY: COM calls on live interfaces.
        unsafe {
            let dxgi: IDXGIDevice = device.cast().map_err(said("no DXGI device"))?;
            let adapter = dxgi.GetAdapter().map_err(said("no graphics adapter"))?;
            let output = adapter
                .EnumOutputs(0)
                .map_err(said("no monitor on the adapter"))?;
            let desc = output
                .GetDesc()
                .map_err(said("the monitor is unreadable"))?;
            let output: IDXGIOutput1 = output
                .cast()
                .map_err(said("Desktop Duplication needs Windows 8 or later"))?;
            let duplication = output
                .DuplicateOutput(&device)
                .map_err(said("Desktop Duplication was refused"))?;
            let rect = desc.DesktopCoordinates;
            let size = (
                (rect.right - rect.left).max(0) as u32,
                (rect.bottom - rect.top).max(0) as u32,
            );
            crate::capture::bytes_for(size.0, size.1)?;
            let staging_desc = D3D11_TEXTURE2D_DESC {
                Width: size.0,
                Height: size.1,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut staging = None;
            device
                .CreateTexture2D(&staging_desc, None, Some(&mut staging))
                .map_err(said("no staging texture"))?;
            let staging =
                staging.ok_or_else(|| OsError::Platform("no staging texture".to_string()))?;
            Ok(Self {
                _device: device,
                context,
                duplication,
                origin: (rect.left, rect.top),
                size,
                staging,
            })
        }
    }

    /// The next desktop image into `staging`. `Ok(false)`: nothing new.
    fn acquire(&self, wait_ms: u32) -> Result<bool, windows::core::Error> {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource: Option<IDXGIResource> = None;
        // SAFETY: out-pointers to locals; the frame is released below
        // whatever happens after it was acquired.
        unsafe {
            match self
                .duplication
                .AcquireNextFrame(wait_ms, &mut info, &mut resource)
            {
                Ok(()) => {}
                Err(error) if error.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(false),
                Err(error) => return Err(error),
            }
            let copied = resource
                .ok_or_else(|| windows::core::Error::from(DXGI_ERROR_ACCESS_LOST))
                .and_then(|resource| resource.cast::<ID3D11Texture2D>())
                .map(|texture| self.context.CopyResource(&self.staging, &texture));
            let released = self.duplication.ReleaseFrame();
            copied?;
            released?;
        }
        Ok(true)
    }

    /// The requested rectangle of `staging`, as BGRA rows without padding.
    fn read(&self, area: Option<Area>) -> Result<Image, OsError> {
        let (x, y, width, height) = crop(area, self.origin, self.size)?;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the staging texture is mapped for reading, read inside
        // its `RowPitch × height` bytes, and unmapped before returning.
        unsafe {
            self.context
                .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(said("the frame cannot be mapped"))?;
            let mut bgra = Vec::with_capacity(crate::capture::bytes_for(width, height)?);
            let pitch = mapped.RowPitch as usize;
            let base = mapped.pData as *const u8;
            for row in y..y + height {
                let start = base.add(row as usize * pitch + x as usize * 4);
                bgra.extend_from_slice(std::slice::from_raw_parts(start, width as usize * 4));
            }
            self.context.Unmap(&self.staging, 0);
            Ok(Image {
                width,
                height,
                bgra,
            })
        }
    }
}

struct Desktop {
    area: Option<Area>,
    duplication: Duplication,
    /// The last image, delivered again when the screen did not change.
    last: Option<Image>,
}

impl Grab for Desktop {
    fn grab(&mut self) -> Result<Image, OsError> {
        let fresh = match self.duplication.acquire(0) {
            Ok(fresh) => fresh,
            Err(error) if error.code() == DXGI_ERROR_ACCESS_LOST => {
                self.duplication = Duplication::open()?;
                self.duplication
                    .acquire(500)
                    .map_err(said("Desktop Duplication was lost"))?
            }
            Err(error) => return Err(said("no desktop image")(error)),
        };
        if fresh || self.last.is_none() {
            self.last = Some(self.duplication.read(self.area)?);
        }
        let last = self.last.as_ref().expect("an image was just read");
        Ok(Image {
            width: last.width,
            height: last.height,
            bgra: last.bgra.clone(),
        })
    }
}

pub(crate) fn open(area: Option<Area>) -> Result<Box<dyn Grab>, OsError> {
    let duplication = Duplication::open()?;
    crop(area, duplication.origin, duplication.size)?;
    // The first image right after `DuplicateOutput` comes at once; wait
    // up to a second for it, so that `start` fails rather than `frame`.
    let mut fresh = false;
    for _ in 0..10 {
        fresh = duplication
            .acquire(100)
            .map_err(said("no first desktop image"))?;
        if fresh {
            break;
        }
    }
    let last = if fresh {
        Some(duplication.read(area)?)
    } else {
        None
    };
    Ok(Box::new(Desktop {
        area,
        duplication,
        last,
    }))
}
