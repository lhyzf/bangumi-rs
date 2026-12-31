//! Transparent icon sources shared by GPUI and the Windows ICO.

macro_rules! masters {
    ($($pixels:literal => $file:literal),+ $(,)?) => {
        pub const LOGOS: &[(u32, &str, &[u8])] = &[
            $((
                $pixels,
                concat!("app-logo/", stringify!($pixels), ".png"),
                include_bytes!(concat!("../../../resources/icons/", $file)),
            ),)+
        ];
    };
}

masters! {
    16 => "Square44x44Logo.altform-unplated_targetsize-16.png",
    24 => "Square44x44Logo.targetsize-24_altform-unplated.png",
    32 => "Square44x44Logo.altform-unplated_targetsize-32.png",
    48 => "Square44x44Logo.altform-unplated_targetsize-48.png",
    256 => "Square44x44Logo.altform-unplated_targetsize-256.png",
}
