/// The GRIB2 packing equation `Y = (R + X * 2^E) * 10^-D`.
#[derive(Clone, Copy, Debug)]
pub struct Scaling {
    binary: f64,
    decimal: f64,
    reference: f64,
}

impl Scaling {
    pub fn new(binary_scale_factor: i16, decimal_scale_factor: i16, reference_value: f32) -> Self {
        Scaling {
            binary: 2_f64.powi(binary_scale_factor as i32),
            decimal: 10_f64.powi(-(decimal_scale_factor as i32)),
            reference: reference_value as f64,
        }
    }

    #[inline(always)]
    pub fn apply(self, packed: f64) -> f64 {
        (packed * self.binary + self.reference) * self.decimal
    }
}
