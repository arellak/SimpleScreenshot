//! Capture the selected HWND itself. Cropping the desktop here could silently
//! include an overlapping window belonging to a different application.
use crate::{desktop::WindowTarget, frame::Frame};
use anyhow::{Context, Result, ensure};
use std::{sync::mpsc, time::Duration};
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::*,
            Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGIDevice},
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
            RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
        },
    },
    core::{Interface, factory},
};

/// Called on a worker thread. Neither the UI nor a window being captured
/// should have to pump messages for FrameArrived to be delivered.
pub fn capture(target: &WindowTarget) -> Result<Frame> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let result = capture_one(target);
    unsafe {
        RoUninitialize();
    }
    result.context("Windows could not capture this window. Try a region instead.")
}

fn capture_one(target: &WindowTarget) -> Result<Frame> {
    ensure!(
        GraphicsCaptureSession::IsSupported()?,
        "Window capture is unavailable"
    );
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(target.hwnd()?)? };
    let size = item.Size()?;
    Frame::byte_len(size.Width, size.Height)?;
    let (device, context) = device()?;
    let dxgi: IDXGIDevice = device.cast()?;
    let direct: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()? };
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &direct,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        1,
        size,
    )?;
    let session = pool.CreateCaptureSession(&item)?;
    let _ = session.SetIsCursorCaptureEnabled(false);
    let (tx, rx) = mpsc::sync_channel(1);
    let token = pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
        let _ = tx.try_send(());
        Ok(())
    }))?;
    let result = (|| {
        session.StartCapture()?;
        rx.recv_timeout(Duration::from_secs(3))
            .context("Timed out waiting for a window frame")?;
        let frame = pool.TryGetNextFrame()?;
        let image = read_pixels(&device, &context, &frame);
        let _ = frame.Close();
        image
    })();
    let _ = pool.RemoveFrameArrived(token);
    let _ = session.Close();
    let _ = pool.Close();
    result
}

fn device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let mut device = None;
    let mut context = None;
    for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
        let status = unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        };
        if status.is_ok() || driver == D3D_DRIVER_TYPE_WARP {
            status?;
            break;
        }
    }
    Ok((
        device.context("No D3D device")?,
        context.context("No D3D context")?,
    ))
}

fn read_pixels(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    frame: &Direct3D11CaptureFrame,
) -> Result<Frame> {
    let size = frame.ContentSize()?;
    let len = Frame::byte_len(size.Width, size.Height)?;
    let surface: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
    let mut pixels = Vec::with_capacity(len);
    unsafe {
        let texture: ID3D11Texture2D = surface.GetInterface()?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        texture.GetDesc(&mut desc);
        ensure!(
            desc.Format == DXGI_FORMAT_B8G8R8A8_UNORM
                && size.Width as u32 <= desc.Width
                && size.Height as u32 <= desc.Height,
            "The window changed size while being captured. Try again."
        );
        desc.Usage = D3D11_USAGE_STAGING;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        desc.BindFlags = 0;
        desc.MiscFlags = 0;
        let mut staging = None;
        device.CreateTexture2D(&desc, None, Some(&mut staging))?;
        let staging = staging.context("No staging texture")?;
        context.CopyResource(&staging, &texture);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        // Width and height are bounded by the mapped texture above. RowPitch
        // includes GPU alignment padding, which must not reach the output.
        for y in 0..size.Height as usize {
            let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
            pixels.extend_from_slice(std::slice::from_raw_parts(start, size.Width as usize * 4));
        }
        context.Unmap(&staging, 0);
    }
    // Transparent corners are outside the window. Discard their RGB values
    // before normalizing alpha so hidden padding cannot become visible.
    for p in pixels.as_chunks_mut::<4>().0 {
        if p[3] == 0 {
            p.fill(0);
        }
    }
    Frame::from_bgra(size.Width, size.Height, pixels)
}
