//! The format a camera of the older Windows interface (DirectShow) has now (compatibility FR-011):
//! NVIDIA Broadcast's accepts no other, though it lists more.

use windows::Win32::Media::DirectShow::{IAMStreamConfig, IBaseFilter, IPin, PINDIR_OUTPUT};
use windows::Win32::Media::MediaFoundation::{AM_MEDIA_TYPE, FORMAT_VideoInfo, VIDEOINFOHEADER};
use windows::Win32::System::Com::{CoTaskMemFree, CreateBindCtx, IMoniker, MkParseDisplayName};
use windows::core::{HSTRING, Interface, Result};

use super::audio::Com;
use crate::camera::CameraFormat;

pub(crate) fn current_format(device_id: &str) -> Option<CameraFormat> {
    let name = device_id.strip_prefix("mf:").filter(|n| n.starts_with("@device:"))?;
    let name = HSTRING::from(name);
    // A thread of its own: COM in the multithreaded apartment whatever the caller's is.
    let asked = std::thread::Builder::new()
        .name("camera-format".into())
        .spawn(move || {
            let _com = Com::init();
            ask(&name)
        })
        .ok()?
        .join();
    match asked {
        Ok(Ok(format)) => format,
        Ok(Err(e)) => {
            log::debug!("cannot read the camera's current format: {e}");
            None
        }
        Err(_) => None,
    }
}

fn ask(name: &HSTRING) -> Result<Option<CameraFormat>> {
    // SAFETY: calls on live interfaces given by the system, with valid out pointers.
    unsafe {
        let context = CreateBindCtx(0)?;
        let (mut read, mut moniker) = (0, None::<IMoniker>);
        MkParseDisplayName(&context, name, &mut read, &mut moniker)?;
        let Some(moniker) = moniker else { return Ok(None) };
        let filter: IBaseFilter = moniker.BindToObject(&context, None)?;
        let pins = filter.EnumPins()?;
        loop {
            let mut pin = [None::<IPin>];
            if pins.Next(&mut pin, None).0 != 0 {
                return Ok(None);
            }
            let [Some(pin)] = pin else { return Ok(None) };
            if pin.QueryDirection()? != PINDIR_OUTPUT {
                continue;
            }
            let Ok(config) = pin.cast::<IAMStreamConfig>() else {
                continue;
            };
            let media = config.GetFormat()?;
            if media.is_null() {
                continue;
            }
            let format = format_of(&*media);
            free(media);
            if format.is_some() {
                return Ok(format);
            }
        }
    }
}

/// The size and rate of a media type; None without a plain video header (OBS's camera before its
/// first use gives an empty one).
fn format_of(media: &AM_MEDIA_TYPE) -> Option<CameraFormat> {
    let size = usize::try_from(media.cbFormat).ok()?;
    if media.formattype != FORMAT_VideoInfo || media.pbFormat.is_null() || size < size_of::<VIDEOINFOHEADER>() {
        return None;
    }
    // SAFETY: the format type says what the block holds, and its size was checked.
    let header = unsafe { media.pbFormat.cast::<VIDEOINFOHEADER>().read_unaligned() };
    let format = CameraFormat {
        width: u32::try_from(header.bmiHeader.biWidth).ok()?,
        // Negative for rows from the top.
        height: header.bmiHeader.biHeight.unsigned_abs(),
        interval_100ns: i32::try_from(header.AvgTimePerFrame).ok()?,
    };
    (format.width > 0 && format.height > 0 && format.interval_100ns > 0).then_some(format)
}

/// Frees a media type the filter allocated.
///
/// # Safety
/// `media` comes from `GetFormat` and is not used after.
unsafe fn free(media: *mut AM_MEDIA_TYPE) {
    // SAFETY: the caller's; both blocks are the task allocator's, and `pUnk` is owned by the type.
    unsafe {
        drop(std::mem::ManuallyDrop::take(&mut (*media).pUnk));
        CoTaskMemFree(Some((*media).pbFormat.cast_const().cast()));
        CoTaskMemFree(Some(media.cast_const().cast()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_older_interface_is_asked() {
        assert_eq!(
            current_format(r"mf:\\?\usb#vid_046d&pid_082d#0#{e5323777}\global"),
            None
        );
        assert_eq!(current_format("test"), None);
        assert_eq!(current_format(r"mf:@device:sw:{0}\{0}"), None, "no such filter");
    }

    #[test]
    fn a_media_type_gives_its_size_and_rate() {
        let mut header = VIDEOINFOHEADER::default();
        header.bmiHeader.biWidth = 1920;
        header.bmiHeader.biHeight = -1080;
        header.AvgTimePerFrame = 333_333;
        let mut media = AM_MEDIA_TYPE {
            formattype: FORMAT_VideoInfo,
            cbFormat: size_of::<VIDEOINFOHEADER>() as u32,
            pbFormat: (&raw mut header).cast(),
            ..Default::default()
        };
        let format = format_of(&media).unwrap();
        assert_eq!(
            (format.width, format.height, format.interval_100ns),
            (1920, 1080, 333_333)
        );
        media.pbFormat = std::ptr::null_mut();
        assert_eq!(format_of(&media), None);
    }
}
