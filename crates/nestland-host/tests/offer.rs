use nestland_host::offer::{DeviceId, DmabufOffer, FormatModifier, Fourcc, Modifier, OfferError};

const DEVICE: DeviceId = DeviceId(0xe280);
const XR24_LINEAR: FormatModifier = FormatModifier {
    fourcc: Fourcc::XRGB8888,
    modifier: Modifier::LINEAR,
};
const XR24_Y: FormatModifier = FormatModifier {
    fourcc: Fourcc::XRGB8888,
    modifier: Modifier::I915_Y_TILED,
};
const AR24_LINEAR: FormatModifier = FormatModifier {
    fourcc: Fourcc::ARGB8888,
    modifier: Modifier::LINEAR,
};

#[test]
fn an_offer_without_formats_is_refused() {
    assert_eq!(DmabufOffer::new(DEVICE, []), Err(OfferError::NoFormats));
}

#[test]
fn an_offer_of_one_accepts_it() {
    assert!(
        DmabufOffer::new(DEVICE, [XR24_LINEAR])
            .expect("offer")
            .accepts(XR24_LINEAR)
    );
}

#[test]
fn an_offer_rejects_another_modifier_of_the_same_fourcc() {
    assert!(!DmabufOffer::new(DEVICE, [XR24_LINEAR]).expect("offer").accepts(XR24_Y));
}

#[test]
fn an_offer_rejects_another_fourcc_with_the_same_modifier() {
    assert!(
        !DmabufOffer::new(DEVICE, [XR24_LINEAR])
            .expect("offer")
            .accepts(AR24_LINEAR)
    );
}

#[test]
fn an_offer_of_many_accepts_each() {
    assert!(
        DmabufOffer::new(DEVICE, [XR24_LINEAR, XR24_Y, AR24_LINEAR])
            .expect("offer")
            .accepts(XR24_Y)
    );
}

#[test]
fn an_offer_lists_each_pair_once() {
    assert_eq!(
        DmabufOffer::new(DEVICE, [XR24_Y, XR24_LINEAR, XR24_Y])
            .expect("offer")
            .formats()
            .collect::<Vec<FormatModifier>>(),
        vec![XR24_LINEAR, XR24_Y]
    );
}

#[test]
fn an_offer_keeps_its_main_device() {
    assert_eq!(
        DmabufOffer::new(DEVICE, [XR24_LINEAR]).expect("offer").main_device(),
        DEVICE
    );
}

#[test]
fn the_fourcc_code_is_little_endian() {
    assert_eq!(Fourcc::XRGB8888, Fourcc(0x3432_5258));
}

#[test]
fn an_empty_offer_explains_itself() {
    assert_eq!(
        OfferError::NoFormats.to_string(),
        "the dma-buf offer lists no format/modifier pair"
    );
}
