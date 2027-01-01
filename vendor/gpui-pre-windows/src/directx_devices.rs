use anyhow::{Context, Result};
use gpui_util::ResultExt;
use itertools::Itertools;
use windows::Win32::{
    Foundation::HMODULE,
    Graphics::{
        Direct3D::{
            D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_10_1,
            D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
        },
        Direct3D11::{
            D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_DEBUG,
            D3D11_FEATURE_D3D10_X_HARDWARE_OPTIONS, D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS,
            D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
        },
        Dxgi::{
            CreateDXGIFactory2, DXGI_CREATE_FACTORY_DEBUG, DXGI_CREATE_FACTORY_FLAGS,
            IDXGIAdapter1, IDXGIFactory6,
        },
    },
};
use windows::core::Interface;

use crate::directx_renderer::can_draw;

/// Trek: whether a call failed because the graphics device went away, which
/// `handle_gpu_device_lost` recovers from (TREK-DESKTOP-K); any other failure is a fault.
pub(crate) fn is_device_gone(error: &anyhow::Error) -> bool {
    use windows::Win32::Graphics::Dxgi::{
        DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET,
    };
    error
        .downcast_ref::<windows::core::Error>()
        .is_some_and(|error| {
            [
                DXGI_ERROR_DEVICE_REMOVED,
                DXGI_ERROR_DEVICE_RESET,
                DXGI_ERROR_DEVICE_HUNG,
            ]
            .contains(&error.code())
        })
}

pub(crate) fn try_to_recover_from_device_lost<T>(mut f: impl FnMut() -> Result<T>) -> Result<T> {
    (0..5)
        .map(|i| {
            if i > 0 {
                // Add a small delay before retrying
                std::thread::sleep(std::time::Duration::from_millis(100 + i * 10));
            }
            f()
        })
        .find_or_last(Result::is_ok)
        .unwrap()
        .context("DirectXRenderer failed to recover from lost device after multiple attempts")
}

#[derive(Clone)]
pub(crate) struct DirectXDevices {
    pub(crate) adapter: IDXGIAdapter1,
    pub(crate) dxgi_factory: IDXGIFactory6,
    pub(crate) device: ID3D11Device,
    pub(crate) device_context: ID3D11DeviceContext,
}

impl DirectXDevices {
    pub(crate) fn new() -> Result<Self> {
        let debug_layer_available = check_debug_layer_available();
        let dxgi_factory =
            get_dxgi_factory(debug_layer_available).context("Creating DXGI factory")?;
        let (devices, feature_level) =
            get_adapter(&dxgi_factory, debug_layer_available).context("Getting DXGI adapter")?;
        match feature_level {
            D3D_FEATURE_LEVEL_11_1 => {
                log::info!("Created device with Direct3D 11.1 feature level.")
            }
            D3D_FEATURE_LEVEL_11_0 => {
                log::info!("Created device with Direct3D 11.0 feature level.")
            }
            D3D_FEATURE_LEVEL_10_1 => {
                log::info!("Created device with Direct3D 10.1 feature level.")
            }
            _ => unreachable!(),
        }

        Ok(devices)
    }
}

#[inline]
fn check_debug_layer_available() -> bool {
    #[cfg(debug_assertions)]
    {
        use windows::Win32::Graphics::Dxgi::{DXGIGetDebugInterface1, IDXGIInfoQueue};

        unsafe { DXGIGetDebugInterface1::<IDXGIInfoQueue>(0) }
            .log_err()
            .is_some()
    }
    #[cfg(not(debug_assertions))]
    {
        false
    }
}

#[inline]
fn get_dxgi_factory(debug_layer_available: bool) -> Result<IDXGIFactory6> {
    let factory_flag = if debug_layer_available {
        DXGI_CREATE_FACTORY_DEBUG
    } else {
        #[cfg(debug_assertions)]
        log::warn!(
            "Failed to get DXGI debug interface. DirectX debugging features will be disabled."
        );
        DXGI_CREATE_FACTORY_FLAGS::default()
    };
    unsafe { Ok(CreateDXGIFactory2(factory_flag)?) }
}

#[inline]
fn get_adapter(
    dxgi_factory: &IDXGIFactory6,
    debug_layer_available: bool,
) -> Result<(DirectXDevices, D3D_FEATURE_LEVEL)> {
    let cards = (0..).map_while(|n| unsafe { dxgi_factory.EnumAdapters(n) }.ok()?.cast().ok());
    // Trek: Windows' own software drawing last, which needs no graphics card.
    let software =
        std::iter::once_with(|| unsafe { dxgi_factory.EnumWarpAdapter() }.log_err()).flatten();
    let open = |adapter: &IDXGIAdapter1| {
        if let Ok(desc) = unsafe { adapter.GetDesc1() } {
            let gpu_name = String::from_utf16_lossy(&desc.Description)
                .trim_matches(char::from(0))
                .to_string();
            log::info!("Using GPU: {}", gpu_name);
        }
        // Check to see whether the adapter supports Direct3D 11 and create
        // the device if it does.
        let mut context: Option<ID3D11DeviceContext> = None;
        let mut feature_level = D3D_FEATURE_LEVEL::default();
        let device = get_device(
            adapter,
            Some(&mut context),
            Some(&mut feature_level),
            debug_layer_available,
        )?;
        let devices = DirectXDevices {
            adapter: adapter.clone(),
            dxgi_factory: dxgi_factory.clone(),
            device,
            device_context: context.context("no device context")?,
        };
        Ok((devices, feature_level))
    };
    // Trek: a card may give a device and then not what a window is drawn with (one shared with a
    // virtual machine, one out of memory): the first window failed, and Trek with it.
    first_that_draws(cards.chain(software), open, |(devices, _)| {
        can_draw(devices)
    })
}

/// Trek: the first of `adapters` that `open`s and `draws`. With none that draws, the last that
/// opened: the app starts, and opening its window fails, which it can say; here it can't yet.
fn first_that_draws<A, T>(
    adapters: impl Iterator<Item = A>,
    mut open: impl FnMut(&A) -> Result<T>,
    draws: impl Fn(&T) -> Result<()>,
) -> Result<T> {
    let mut last = Err(anyhow::anyhow!("there are no graphics adapters"));
    for adapter in adapters {
        let why = match open(&adapter) {
            Ok(opened) => match draws(&opened) {
                Ok(()) => return Ok(opened),
                Err(why) => {
                    last = Ok(opened);
                    why.context("It can't draw a window")
                }
            },
            Err(why) => why,
        };
        log::warn!("graphics adapter passed over: {why:#}");
        if last.is_err() {
            last = Err(why);
        }
    }
    last
}

#[inline]
fn get_device(
    adapter: &IDXGIAdapter1,
    context: Option<*mut Option<ID3D11DeviceContext>>,
    feature_level: Option<*mut D3D_FEATURE_LEVEL>,
    debug_layer_available: bool,
) -> Result<ID3D11Device> {
    let mut device: Option<ID3D11Device> = None;
    let device_flags = if debug_layer_available {
        D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_DEBUG
    } else {
        D3D11_CREATE_DEVICE_BGRA_SUPPORT
    };
    unsafe {
        D3D11CreateDevice(
            adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            device_flags,
            // 4x MSAA is required for Direct3D Feature Level 10.1 or better
            Some(&[
                D3D_FEATURE_LEVEL_11_1,
                D3D_FEATURE_LEVEL_11_0,
                D3D_FEATURE_LEVEL_10_1,
            ]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            feature_level,
            context,
        )?;
    }
    let device = device.unwrap();
    let mut data = D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS::default();
    unsafe {
        device
            .CheckFeatureSupport(
                D3D11_FEATURE_D3D10_X_HARDWARE_OPTIONS,
                &mut data as *mut _ as _,
                std::mem::size_of::<D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS>() as u32,
            )
            .context("Checking GPU device feature support")?;
    }
    if data
        .ComputeShaders_Plus_RawAndStructuredBuffers_Via_Shader_4_x
        .as_bool()
    {
        Ok(device)
    } else {
        Err(anyhow::anyhow!(
            "Required feature StructuredBuffer is not supported by GPU/driver"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TREK-DESKTOP-K: as `present` returns it, under its context.
    #[test]
    fn a_graphics_device_that_went_away_is_told_from_a_fault() {
        use windows::Win32::Foundation::E_OUTOFMEMORY;
        use windows::Win32::Graphics::Dxgi::{DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_INVALID_CALL};
        let failed = |code: windows::core::HRESULT| {
            code.ok()
                .context("Presenting swap chain failed")
                .unwrap_err()
        };
        assert!(is_device_gone(&failed(DXGI_ERROR_DEVICE_REMOVED)));
        assert!(!is_device_gone(&failed(DXGI_ERROR_INVALID_CALL)));
        assert!(!is_device_gone(&failed(E_OUTOFMEMORY)));
        assert!(!is_device_gone(&anyhow::anyhow!("devices missing")));
    }

    #[test]
    fn an_adapter_that_cant_draw_is_passed_over() {
        let mut tried = vec![];
        let open = |n: &u32| {
            tried.push(*n);
            anyhow::ensure!(*n != 0, "no device");
            Ok(*n)
        };
        let draws = |n: &u32| {
            anyhow::ensure!(*n > 1, "not enough memory");
            Ok(())
        };
        assert_eq!(first_that_draws(0..9, open, draws).unwrap(), 2);
        assert_eq!(tried, [0, 1, 2], "and no further");
    }

    #[test]
    fn with_none_that_draws_the_app_still_starts() {
        let never = |_: &u32| Err(anyhow::anyhow!("not enough memory"));
        let open = |n: &u32| {
            anyhow::ensure!(*n < 2, "no device");
            Ok(*n)
        };
        assert_eq!(first_that_draws(0..3, open, never).unwrap(), 1);
        let closed = |_: &u32| Err::<u32, _>(anyhow::anyhow!("no device"));
        let why = first_that_draws(0..2, closed, never).unwrap_err();
        assert_eq!(why.to_string(), "no device");
        assert!(first_that_draws(0..0, open, never).is_err());
    }

    /// Windows' software drawing can make all a window needs: with no card that can, it's what
    /// Trek is drawn with.
    #[test]
    fn windows_software_drawing_is_enough_for_a_window() {
        let factory = get_dxgi_factory(false).unwrap();
        let software: IDXGIAdapter1 = unsafe { factory.EnumWarpAdapter() }.unwrap();
        let mut context = None;
        let device = get_device(&software, Some(&mut context), None, false).unwrap();
        let devices = DirectXDevices {
            adapter: software,
            dxgi_factory: factory,
            device,
            device_context: context.unwrap(),
        };
        can_draw(&devices).unwrap();
    }
}
