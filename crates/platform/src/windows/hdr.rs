//! HDR screens in standard range (compatibility FR-010, research R6): whether a screen is in HDR
//! and how bright its normal white is, and the shader that turns a capture's half-float picture
//! into the 8-bit one everything after it takes.
//!
//! The shader divides by the white level, leaves what is under [`KNEE`] of white as it is, and
//! compresses the rest on the brightest channel, so that hues stay: grays up to 224 are exact,
//! white lands on 240 and the brightest light on 255.

use std::mem::size_of;

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_SDR_WHITE_LEVEL,
    DisplayConfigGetDeviceInfo,
};
use windows::Win32::Foundation::{HWND, LUID};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BUFFER_DESC, D3D11_USAGE_DEFAULT, D3D11_VIEWPORT, ID3D11Buffer, ID3D11Device,
    ID3D11DeviceContext, ID3D11PixelShader, ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6};
use windows::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::core::{Interface, PCSTR, s};

use crate::capture::CropBox;

/// The part of white, in linear light, that is left as it is.
const KNEE: f32 = 0.75;

/// The nits of 1.0 in a half-float picture (scRGB).
pub(super) const REFERENCE_NITS: f32 = 80.0;

/// The screen a capture reads: a monitor, or the one its window is on now.
#[derive(Clone, Copy)]
pub(super) enum Place {
    Monitor(HMONITOR),
    Window(HWND),
}

// SAFETY: both handles are plain identifiers.
unsafe impl Send for Place {}

/// A screen's place in the display configuration, to read its white level.
type Target = (LUID, u32);

/// Reads the HDR state of a capture's screen, again and again.
pub(super) struct Reader {
    place: Place,
    factory: Option<IDXGIFactory1>,
    /// The screen last looked up, and its target when it is in HDR.
    known: Option<(HMONITOR, Option<Target>)>,
}

// SAFETY: DXGI factories are free-threaded; the handles are plain identifiers.
unsafe impl Send for Reader {}

impl Reader {
    pub(super) fn new(place: Place) -> Reader {
        Reader {
            place,
            factory: None,
            known: None,
        }
    }

    fn monitor(&self) -> HMONITOR {
        match self.place {
            Place::Monitor(monitor) => monitor,
            // SAFETY: any handle is accepted; a monitor always comes back.
            Place::Window(hwnd) => unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) },
        }
    }

    /// Whether the capture is on another screen than when [`Reader::white`] last looked it up.
    pub(super) fn moved(&self) -> bool {
        self.known.is_none_or(|(known, _)| known != self.monitor())
    }

    /// The normal white of the screen, 1.0 being [`REFERENCE_NITS`]; None when it is not in HDR.
    /// Cheap while nothing changes: a factory is made again only when Windows says it is stale (the
    /// displays or their color changed), as OBS does.
    pub(super) fn white(&mut self) -> Option<f32> {
        let monitor = self.monitor();
        // SAFETY: a plain query on a live factory.
        if !self
            .factory
            .as_ref()
            .is_some_and(|f| unsafe { f.IsCurrent() }.as_bool())
        {
            // SAFETY: no arguments; the factory is released when dropped.
            self.factory = unsafe { CreateDXGIFactory1() }.ok();
            self.known = None;
        }
        let target = match self.known {
            Some((known, target)) if known == monitor => target,
            _ => {
                let target = hdr_output(self.factory.as_ref()?, monitor).map(|name| target_of(&name));
                // In HDR with its target not found (the displays are changing): looked up again.
                if matches!(target, Some(None)) {
                    return Some(1.0);
                }
                let target = target.flatten();
                self.known = Some((monitor, target));
                target
            }
        };
        target.map(|target| white_level(target).unwrap_or(1.0))
    }
}

/// The GDI name of `monitor` when it is in HDR.
fn hdr_output(factory: &IDXGIFactory1, monitor: HMONITOR) -> Option<String> {
    for card in 0.. {
        // SAFETY: a live factory; an index past the last card is an error.
        let adapter = unsafe { factory.EnumAdapters1(card) }.ok()?;
        for output in 0.. {
            // SAFETY: a live adapter; an index past the last screen is an error.
            let Ok(output) = (unsafe { adapter.EnumOutputs(output) }) else {
                break;
            };
            // SAFETY: a plain query on a live output.
            let Ok(desc) = output
                .cast::<IDXGIOutput6>()
                .and_then(|output| unsafe { output.GetDesc1() })
            else {
                continue;
            };
            if desc.Monitor == monitor {
                return (desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)
                    .then(|| super::capture::from_wide(&desc.DeviceName));
            }
        }
    }
    None
}

/// The display target shown by the GDI device `name`.
fn target_of(name: &str) -> Option<Target> {
    let (paths, _) = super::capture::display_config()?;
    paths
        .iter()
        .find(|path| super::capture::source_name(path).as_deref() == Some(name))
        .map(|path| (path.targetInfo.adapterId, path.targetInfo.id))
}

fn white_level((adapter, id): Target) -> Option<f32> {
    let mut level = DISPLAYCONFIG_SDR_WHITE_LEVEL {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
            size: size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32,
            adapterId: adapter,
            id,
        },
        ..Default::default()
    };
    // SAFETY: the header starts the packet and states its size.
    let result = unsafe { DisplayConfigGetDeviceInfo(&mut level.header) };
    // Thousandths of the reference.
    (result == 0 && level.SDRWhiteLevel > 0).then(|| level.SDRWhiteLevel as f32 / 1000.0)
}

const SHADER: &str = r"
cbuffer Settings : register(b0) { int2 corner; float white; float knee; };
Texture2D<float4> picture : register(t0);

float4 vertex(uint id : SV_VertexID) : SV_Position {
    float2 at = float2((id << 1) & 2, id & 2);
    return float4(at * float2(2, -2) + float2(-1, 1), 0, 1);
}

float4 pixel(float4 at : SV_Position) : SV_Target {
    float4 color = picture.Load(int3(int2(at.xy) + corner, 0));
    // Colors outside the standard gamut are negative.
    float3 light = max(color.rgb / white, 0);
    float peak = max(light.r, max(light.g, light.b));
    if (peak > knee) {
        float t = (peak - knee) / (1 - knee);
        light *= (knee + (1 - knee) * t / (1 + t)) / peak;
    }
    float3 low = light * 12.92;
    float3 high = 1.055 * pow(max(light, 0.0031308), 1 / 2.4) - 0.055;
    return float4(light <= 0.0031308 ? low : high, saturate(color.a));
}
";

/// The shader's `Settings`.
#[repr(C)]
struct Settings {
    corner: [i32; 2],
    white: f32,
    knee: f32,
}

/// The shader on a capture's device.
pub(super) struct Converter {
    device: ID3D11Device,
    vertex: ID3D11VertexShader,
    pixel: ID3D11PixelShader,
    settings: ID3D11Buffer,
}

impl Converter {
    pub(super) fn new(device: &ID3D11Device) -> windows::core::Result<Converter> {
        let vertex_code = compile(s!("vertex"), s!("vs_4_0"))?;
        let pixel_code = compile(s!("pixel"), s!("ps_4_0"))?;
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: size_of::<Settings>() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        let (mut vertex, mut pixel, mut settings) = (None, None, None);
        // SAFETY: the code is a compiled shader of each kind, the description is complete and the
        // out pointers are to locals.
        unsafe {
            device.CreateVertexShader(code(&vertex_code), None, Some(&mut vertex))?;
            device.CreatePixelShader(code(&pixel_code), None, Some(&mut pixel))?;
            device.CreateBuffer(&desc, None, Some(&mut settings))?;
        }
        let missing = windows::core::Error::empty;
        Ok(Converter {
            device: device.clone(),
            vertex: vertex.ok_or_else(missing)?,
            pixel: pixel.ok_or_else(missing)?,
            settings: settings.ok_or_else(missing)?,
        })
    }

    /// Draws `crop` of the half-float picture `from` over the whole of `to` (8 bits, the crop's
    /// size). The caller keeps every other user of `context` out meanwhile; its state is cleared.
    pub(super) fn convert(
        &self,
        context: &ID3D11DeviceContext,
        from: &ID3D11Texture2D,
        to: &ID3D11Texture2D,
        crop: CropBox,
        white: f32,
    ) -> windows::core::Result<()> {
        let (mut source, mut target) = (None, None);
        // SAFETY: live textures of this device; the out pointers are to locals.
        unsafe {
            self.device.CreateShaderResourceView(from, None, Some(&mut source))?;
            self.device.CreateRenderTargetView(to, None, Some(&mut target))?;
        }
        let settings = Settings {
            corner: [crop.left as i32, crop.top as i32],
            white,
            knee: KNEE,
        };
        let viewport = D3D11_VIEWPORT {
            Width: (crop.right - crop.left) as f32,
            Height: (crop.bottom - crop.top) as f32,
            MaxDepth: 1.0,
            ..Default::default()
        };
        // SAFETY: everything bound belongs to this device; `settings` is as long as the buffer.
        unsafe {
            context.ClearState();
            context.UpdateSubresource(&self.settings, 0, None, (&raw const settings).cast(), 0, 0);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vertex, None);
            context.PSSetShader(&self.pixel, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.settings.clone())]));
            context.PSSetShaderResources(0, Some(&[source]));
            context.RSSetViewports(Some(&[viewport]));
            context.OMSetRenderTargets(Some(&[target]), None);
            context.Draw(3, 0);
            // Lets go of both pictures.
            context.ClearState();
        }
        Ok(())
    }
}

fn compile(entry: PCSTR, target: PCSTR) -> windows::core::Result<ID3DBlob> {
    let (mut compiled, mut errors) = (None, None);
    // SAFETY: the source is given with its length, the names end in NUL, the out pointers are to
    // locals.
    let result = unsafe {
        D3DCompile(
            SHADER.as_ptr().cast(),
            SHADER.len(),
            None,
            None,
            None,
            entry,
            target,
            0,
            0,
            &mut compiled,
            Some(&mut errors),
        )
    };
    if let Err(error) = result {
        let text = errors.map(|errors| String::from_utf8_lossy(code(&errors)).into_owned());
        log::error!("capture: the HDR shader does not compile: {}", text.unwrap_or_default());
        return Err(error);
    }
    compiled.ok_or_else(windows::core::Error::empty)
}

fn code(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: the blob owns that many bytes and lives as long as the slice.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    use super::*;

    /// The shader's answer (red, green, blue) for a row of colors, on Windows' software renderer,
    /// which every PC has. The row sits at (1, 1) of a larger picture, to try the crop too.
    fn converted(colors: &[[f32; 3]], white: f32) -> Vec<[u8; 3]> {
        let (mut device, mut context) = (None, None);
        // SAFETY: the out pointers are to locals.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .unwrap();
        let (device, context) = (device.unwrap(), context.unwrap());
        let width = colors.len() as u32;
        let texture = |format, (width, height), usage, bind: i32, access: i32, data: Option<&[[f32; 4]]>| {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: usage,
                BindFlags: bind as u32,
                CPUAccessFlags: access as u32,
                MiscFlags: 0,
            };
            let data = data.map(|data| D3D11_SUBRESOURCE_DATA {
                pSysMem: data.as_ptr().cast(),
                SysMemPitch: width * 16,
                SysMemSlicePitch: 0,
            });
            let mut made = None;
            // SAFETY: the data, when given, holds every row.
            unsafe { device.CreateTexture2D(&desc, data.as_ref().map(|d| &raw const *d), Some(&mut made)) }.unwrap();
            made.unwrap()
        };
        let mut pixels = vec![[9.0; 4]; (width as usize + 1) * 2];
        for (to, [r, g, b]) in pixels[width as usize + 2..].iter_mut().zip(colors) {
            *to = [*r, *g, *b, 1.0];
        }
        let from = texture(
            DXGI_FORMAT_R32G32B32A32_FLOAT,
            (width + 1, 2),
            D3D11_USAGE_DEFAULT,
            D3D11_BIND_SHADER_RESOURCE.0,
            0,
            Some(&pixels),
        );
        let bgra = DXGI_FORMAT_B8G8R8A8_UNORM;
        let to = texture(
            bgra,
            (width, 1),
            D3D11_USAGE_DEFAULT,
            D3D11_BIND_RENDER_TARGET.0,
            0,
            None,
        );
        let read = texture(bgra, (width, 1), D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0, None);
        let crop = CropBox {
            left: 1,
            top: 1,
            right: width + 1,
            bottom: 2,
        };
        Converter::new(&device)
            .unwrap()
            .convert(&context, &from, &to, crop, white)
            .unwrap();
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: a staging texture of one row, read while it is mapped.
        unsafe {
            context.CopyResource(&read, &to);
            context.Map(&read, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).unwrap();
            let row = std::slice::from_raw_parts(mapped.pData.cast::<[u8; 4]>(), colors.len());
            row.iter().map(|[b, g, r, _]| [*r, *g, *b]).collect()
        }
    }

    /// The light of an 8-bit value.
    fn linear(value: u8) -> f32 {
        let value = f32::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }

    #[test]
    fn normal_content_keeps_its_values_at_any_white_level() {
        for white in [1.0, 2.5, 6.0] {
            let grays: Vec<_> = (0..=224).map(|gray| [linear(gray) * white; 3]).collect();
            let expected: Vec<_> = (0..=224).map(|gray| [gray; 3]).collect();
            assert_eq!(converted(&grays, white), expected);
        }
        let color = [200, 30, 90];
        assert_eq!(converted(&[color.map(|c| linear(c) * 2.5)], 2.5), [color]);
    }

    #[test]
    fn bright_content_is_compressed_and_never_cut() {
        // 1 to 32 times white, past any screen's peak; 8 bits tell the steps apart up to 5.6
        // times, and only past 14 times is it 255.
        let lights: Vec<_> = (0..=10)
            .map(|step| [2.5 * 2f32.powf(f32::from(step as u8) / 2.0); 3])
            .collect();
        let shown: Vec<u8> = converted(&lights, 2.5).iter().map(|c| c[0]).collect();
        assert_eq!(shown[0], 240, "white");
        assert!(shown.is_sorted() && shown[7] < 255, "{shown:?}");
        assert!(shown[..6].windows(2).all(|pair| pair[0] < pair[1]), "{shown:?}");
    }

    #[test]
    fn bright_colors_keep_their_hue() {
        let [shown] = converted(&[[8.0, 4.0, 1.0]], 1.0)[..] else {
            panic!("one color")
        };
        let [r, g, b] = shown.map(linear);
        assert!((g / r - 0.5).abs() < 0.01, "{shown:?}");
        assert!((b / r - 0.125).abs() < 0.01, "{shown:?}");
    }

    #[test]
    fn colors_outside_the_standard_gamut_are_clipped() {
        assert_eq!(converted(&[[0.5, -0.2, 0.0]], 1.0), [[188, 0, 0]]);
    }

    /// Reads every screen of this PC; nothing to see where there is none.
    #[test]
    fn the_white_of_each_screen_is_read() {
        for screen in super::super::capture::screens().iter().map(|screen| screen.handle) {
            let mut reader = Reader::new(Place::Monitor(HMONITOR(screen as _)));
            let first = std::time::Instant::now();
            let white = reader.white();
            let first = first.elapsed();
            let again = std::time::Instant::now();
            assert_eq!(reader.white(), white);
            assert!(!reader.moved(), "known, and a screen does not move");
            println!("{screen:#x}: {white:?}, first {first:?}, then {:?}", again.elapsed());
            assert!(white.is_none_or(|white| white >= 1.0));
        }
    }
}
