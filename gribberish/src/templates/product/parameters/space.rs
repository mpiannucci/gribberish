/// WMO space products (discipline 3). No WMO parameters are supported yet; NCEP's
/// local category 192 lives in [`super::ncep`].
pub fn space_category(category: u8) -> &'static str {
    match category {
        0 => "image format",
        1 => "quantitative",
        _ => "other",
    }
}
