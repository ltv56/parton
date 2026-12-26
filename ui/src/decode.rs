use std::ptr::null;

use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapFrameDecode,
    IWICBitmapSource, IWICImagingFactory, WICBitmapCacheOnLoad, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICBitmapTransformFlipHorizontal,
    WICBitmapTransformFlipVertical, WICBitmapTransformOptions, WICBitmapTransformRotate0,
    WICBitmapTransformRotate90, WICBitmapTransformRotate180, WICBitmapTransformRotate270,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::{Interface, Result, w};

/// A larger one can't be drawn.
const LARGEST: u32 = 16384;

struct Com(bool);

impl Com {
    fn start() -> Self {
        // Fails when the thread uses COM in another way already, and that way works as well.
        // SAFETY: it only touches this thread, and `drop` ends it.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: ends what `start` began.
            unsafe { CoUninitialize() };
        }
    }
}

/// The width, the height and the pixels, premultiplied, as Direct2D wants them.
pub(crate) fn decode(bytes: &[u8], largest: u32) -> Result<(u32, u32, Vec<u8>)> {
    if u32::try_from(bytes.len()).is_err() {
        return Err(E_INVALIDARG.into());
    }
    let _com = Com::start();
    // SAFETY: `bytes` outlives the stream and all that reads from it, and so does COM. The buffer is as large as the
    // rows need.
    unsafe {
        let windows: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = windows.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder =
            windows.CreateDecoderFromStream(&stream, null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let turn = turn(&frame);
        // Before it is made smaller, or the colour of what can't be seen gets into the edges.
        let convert = windows.CreateFormatConverter()?;
        convert.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut picture: IWICBitmapSource = convert.cast()?;
        let (mut width, mut height) = (0, 0);
        picture.GetSize(&mut width, &mut height)?;
        let largest = largest.clamp(1, LARGEST);
        let longest = width.max(height);
        if longest > largest {
            let smaller = |side: u32| {
                let side = f64::from(side) * f64::from(largest) / f64::from(longest);
                (side.round() as u32).max(1)
            };
            let scaler = windows.CreateBitmapScaler()?;
            scaler.Initialize(
                &picture,
                smaller(width),
                smaller(height),
                WICBitmapInterpolationModeFant,
            )?;
            picture = scaler.cast()?;
        }
        if turn != WICBitmapTransformRotate0 {
            // It asks for the pixels in another order than the file has them.
            let whole = windows.CreateBitmapFromSource(&picture, WICBitmapCacheOnLoad)?;
            let turned = windows.CreateBitmapFlipRotator()?;
            turned.Initialize(&whole, turn)?;
            picture = turned.cast()?;
        }
        picture.GetSize(&mut width, &mut height)?;
        let mut pixels = vec![0; width as usize * height as usize * 4];
        picture.CopyPixels(null(), width * 4, &mut pixels)?;
        Ok((width, height, pixels))
    }
}

/// A phone writes a photo as its camera is built in, and a note how to hold it.
fn turn(frame: &IWICBitmapFrameDecode) -> WICBitmapTransformOptions {
    let mut note = PROPVARIANT::default();
    // SAFETY: the name and the place for the note outlive the call.
    let read = unsafe {
        frame
            .GetMetadataQueryReader()
            .and_then(|notes| notes.GetMetadataByName(w!("System.Photo.Orientation"), &mut note))
    };
    let note = read.ok().and_then(|()| u16::try_from(&note).ok());
    // Windows mirrors it first, and then turns it.
    let mirrored = |turn: WICBitmapTransformOptions| {
        WICBitmapTransformOptions(turn.0 | WICBitmapTransformFlipHorizontal.0)
    };
    match note {
        Some(2) => WICBitmapTransformFlipHorizontal,
        Some(3) => WICBitmapTransformRotate180,
        Some(4) => WICBitmapTransformFlipVertical,
        Some(5) => mirrored(WICBitmapTransformRotate270),
        Some(6) => WICBitmapTransformRotate90,
        Some(7) => mirrored(WICBitmapTransformRotate90),
        Some(8) => WICBitmapTransformRotate270,
        _ => WICBitmapTransformRotate0,
    }
}
