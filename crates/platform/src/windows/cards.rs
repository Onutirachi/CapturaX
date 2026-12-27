//! The graphics cards, through DXGI (compatibility FR-004, research R3).

use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_ERROR_NOT_FOUND, IDXGIAdapter,
    IDXGIFactory1, IDXGIFactory4,
};

use crate::GraphicsCard;

pub(crate) fn cards() -> Vec<GraphicsCard> {
    let mut cards = Vec::new();
    // SAFETY: no arguments; the factory is released when dropped.
    let factory: IDXGIFactory1 = match unsafe { CreateDXGIFactory1() } {
        Ok(factory) => factory,
        Err(err) => {
            log::warn!("graphics cards: cannot be listed: {err}");
            return cards;
        }
    };
    for index in 0.. {
        // SAFETY: the factory is live; an index past the last card is an error, not a fault.
        let desc = match unsafe { factory.EnumAdapters1(index).and_then(|adapter| adapter.GetDesc1()) } {
            Ok(desc) => desc,
            Err(err) => {
                if err.code() != DXGI_ERROR_NOT_FOUND {
                    log::warn!("graphics cards: card {index} cannot be read: {err}");
                }
                break;
            }
        };
        cards.extend(card(&desc));
    }
    cards
}

/// The adapter of the card `luid`; an error when it is not there (any more).
pub(super) fn adapter(luid: i64) -> windows::core::Result<IDXGIAdapter> {
    let luid = LUID {
        LowPart: luid as u32,
        HighPart: (luid >> 32) as i32,
    };
    // SAFETY: no arguments; then a lookup by value on a live factory.
    unsafe { CreateDXGIFactory1::<IDXGIFactory4>()?.EnumAdapterByLuid(luid) }
}

/// The card of a description; none for Windows' own software renderer.
fn card(desc: &DXGI_ADAPTER_DESC1) -> Option<GraphicsCard> {
    if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
        return None;
    }
    let length = desc.Description.iter().position(|c| *c == 0);
    let name = &desc.Description[..length.unwrap_or(desc.Description.len())];
    Some(GraphicsCard {
        luid: luid(desc.AdapterLuid),
        vendor: desc.VendorId,
        name: String::from_utf16_lossy(name).trim().to_owned(),
    })
}

/// The LUID as one number, the way GStreamer's `adapter-luid` gives it.
pub(super) fn luid(luid: LUID) -> i64 {
    (i64::from(luid.HighPart) << 32) | i64::from(luid.LowPart)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desc(name: &str, flags: u32) -> DXGI_ADAPTER_DESC1 {
        let mut desc = DXGI_ADAPTER_DESC1 {
            VendorId: 0x10de,
            AdapterLuid: LUID {
                LowPart: 0xf000_0001,
                HighPart: 2,
            },
            Flags: flags,
            ..Default::default()
        };
        for (to, from) in desc.Description.iter_mut().zip(name.encode_utf16()) {
            *to = from;
        }
        desc
    }

    #[test]
    fn a_description_gives_the_card() {
        assert_eq!(
            card(&desc("NVIDIA GeForce RTX 5070 Ti", 0)),
            Some(GraphicsCard {
                luid: 0x2_f000_0001,
                vendor: 0x10de,
                name: "NVIDIA GeForce RTX 5070 Ti".to_owned(),
            })
        );
        // A name that fills the field has no end mark.
        let long = "x".repeat(128);
        assert_eq!(card(&desc(&long, 0)).map(|card| card.name), Some(long));
    }

    #[test]
    fn the_software_renderer_is_not_a_card() {
        let flags = DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32;
        assert_eq!(card(&desc("Microsoft Basic Render Driver", flags)), None);
    }

    /// Passes with an empty list on GitHub's machines, which have no graphics card.
    #[test]
    fn the_cards_of_this_pc_differ() {
        let cards = cards();
        for (index, card) in cards.iter().enumerate() {
            println!("{card:x?}");
            assert_ne!(card.luid, 0);
            assert!(!card.name.is_empty());
            assert!(cards[..index].iter().all(|other| other.luid != card.luid));
        }
    }
}
