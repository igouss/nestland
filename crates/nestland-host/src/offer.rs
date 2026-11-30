use std::collections::BTreeSet;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fourcc(pub u32);

impl Fourcc {
    pub const XRGB8888: Fourcc = Fourcc::from_code(*b"XR24");
    pub const ARGB8888: Fourcc = Fourcc::from_code(*b"AR24");
    pub const XBGR8888: Fourcc = Fourcc::from_code(*b"XB24");
    pub const ABGR8888: Fourcc = Fourcc::from_code(*b"AB24");

    #[must_use]
    pub const fn from_code(code: [u8; 4]) -> Fourcc {
        Fourcc(u32::from_le_bytes(code))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Modifier(pub u64);

impl Modifier {
    pub const LINEAR: Modifier = Modifier(0);
    pub const I915_X_TILED: Modifier = Modifier(0x0100_0000_0000_0001);
    pub const I915_Y_TILED: Modifier = Modifier(0x0100_0000_0000_0002);
    pub const I915_Y_TILED_CCS: Modifier = Modifier(0x0100_0000_0000_0004);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FormatModifier {
    pub fourcc: Fourcc,
    pub modifier: Modifier,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DmabufOffer {
    main_device: DeviceId,
    formats: BTreeSet<FormatModifier>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferError {
    NoFormats,
}

impl fmt::Display for OfferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OfferError::NoFormats => f.write_str("the dma-buf offer lists no format/modifier pair"),
        }
    }
}

impl std::error::Error for OfferError {}

impl DmabufOffer {
    pub fn new(
        main_device: DeviceId,
        formats: impl IntoIterator<Item = FormatModifier>,
    ) -> Result<DmabufOffer, OfferError> {
        let formats: BTreeSet<FormatModifier> = formats.into_iter().collect();
        if formats.is_empty() {
            return Err(OfferError::NoFormats);
        }
        Ok(DmabufOffer { main_device, formats })
    }

    #[must_use]
    pub fn main_device(&self) -> DeviceId {
        self.main_device
    }

    pub fn formats(&self) -> impl Iterator<Item = FormatModifier> + '_ {
        self.formats.iter().copied()
    }

    #[must_use]
    pub fn accepts(&self, candidate: FormatModifier) -> bool {
        self.formats.contains(&candidate)
    }
}
