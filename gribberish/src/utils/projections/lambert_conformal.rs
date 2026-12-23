//! Lambert conformal conic, the projection of GRIB2 grid definition template 3.30.
//!
//! `mappers` provides this projection, but works out everything that depends only on the
//! grid again for every point. This wraps it with an inverse that keeps those terms, and
//! that skips the ellipsoidal correction on the spherical earth most models use. The
//! results are the same to the last bit.

use mappers::{projections::LambertConformalConic, Ellipsoid, Projection, ProjectionError};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

#[derive(Debug, Copy, Clone, PartialEq, PartialOrd)]
pub struct LambertConformal {
    projection: LambertConformalConic,
    /// Reference longitude in radians
    lambda_0: f64,
    /// Cone constant
    n: f64,
    n_inverse: f64,
    n_sign: f64,
    /// Radius of the parallel through the reference latitude
    rho_0: f64,
    /// Semi-major axis times Snyder's `F`
    a_f: f64,
    /// Coefficients of the series for geodetic latitude, or `None` for a sphere
    series: Option<[f64; 4]>,
}

impl LambertConformal {
    /// Takes the same arguments as [`LambertConformalConic::new`], in degrees.
    pub fn new(
        ref_lon: f64,
        ref_lat: f64,
        std_par_1: f64,
        std_par_2: f64,
        ellipsoid: Ellipsoid,
    ) -> Result<Self, ProjectionError> {
        // Validates the arguments as well
        let projection =
            LambertConformalConic::new(ref_lon, ref_lat, std_par_1, std_par_2, ellipsoid)?;

        // Snyder's equations 15-9, 14-15, 15-8, 15-10 and 15-7
        let e = ellipsoid.E;
        let t = |phi: f64| {
            (FRAC_PI_4 - 0.5 * phi).tan()
                / ((1.0 - e * phi.sin()) / (1.0 + e * phi.sin())).powf(e / 2.0)
        };
        let m = |phi: f64| phi.cos() / (1.0 - (e.powi(2) * phi.sin().powi(2))).sqrt();
        let [phi_0, phi_1, phi_2] = [ref_lat, std_par_1, std_par_2].map(f64::to_radians);
        let (m_1, t_1) = (m(phi_1), t(phi_1));
        // GRIB stores these in millionths of a degree
        let n = if (std_par_1 - std_par_2).abs() < 1e-9 {
            phi_1.sin()
        } else {
            (m_1.ln() - m(phi_2).ln()) / (t_1.ln() - t(phi_2).ln())
        };
        let big_f = m_1 / (n * t_1.powf(n));
        let a_f = ellipsoid.A * big_f;

        // Equation 3-5
        let series = (e != 0.0).then(|| {
            let [e2, e4, e6, e8] = [2, 4, 6, 8].map(|power| e.powi(power));
            let a = (e2 / 2.0) + 5.0 * (e4 / 24.0) + (e6 / 12.0) + 13.0 * (e8 / 360.0);
            let b = 7.0 * (e4 / 48.0) + 29.0 * (e6 / 240.0) + 811.0 * (e8 / 11520.0);
            let c = 7.0 * (e6 / 120.0) + 81.0 * (e8 / 1120.0);
            let d = 4279.0 * (e8 / 161_280.0);
            [a - c, 2.0 * b - 4.0 * d, 4.0 * c, 8.0 * d]
        });

        Ok(LambertConformal {
            projection,
            lambda_0: ref_lon.to_radians(),
            n,
            n_inverse: 1.0 / n,
            n_sign: n.signum(),
            rho_0: a_f * t(phi_0).powf(n),
            a_f,
            series,
        })
    }
}

impl Projection for LambertConformal {
    #[inline]
    fn project_unchecked(&self, lon: f64, lat: f64) -> (f64, f64) {
        self.projection.project_unchecked(lon, lat)
    }

    #[inline]
    fn inverse_project_unchecked(&self, x: f64, y: f64) -> (f64, f64) {
        let sign = self.n_sign;
        let dy = self.rho_0 - y;
        let rho = sign * (x * x + dy * dy).sqrt();
        let theta = ((x * sign) / (self.rho_0 * sign - y * sign)).atan();
        let t = (rho / self.a_f).powf(self.n_inverse);

        let lambda = (theta / self.n) + self.lambda_0;
        let chi = FRAC_PI_2 - 2.0 * t.atan();
        let phi = match self.series {
            None => chi,
            Some([a, b, c, d]) => {
                let (sin, cos) = ((2.0 * chi).sin(), (2.0 * chi).cos());
                chi + (sin * (a + (cos * (b + (cos * (c + (d * cos)))))))
            }
        };
        (lambda.to_degrees(), phi.to_degrees())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inverse_is_identical_to_mappers() {
        let sphere = Ellipsoid {
            A: 6_371_229.0,
            B: 6_371_229.0,
            E: 0.0,
            F: 0.0,
        };
        for ellipsoid in [sphere, Ellipsoid::WGS84] {
            for (lon_0, lat_0, lat_1, lat_2) in [
                (-97.5, 38.5, 38.5, 38.5),
                (-95.0, 25.0, 25.0, 60.0),
                (10.0, -40.0, -30.0, -50.0),
            ] {
                let reference =
                    LambertConformalConic::new(lon_0, lat_0, lat_1, lat_2, ellipsoid).unwrap();
                let projection =
                    LambertConformal::new(lon_0, lat_0, lat_1, lat_2, ellipsoid).unwrap();
                for i in -20..=20 {
                    for j in -20..=20 {
                        let (x, y) = (i as f64 * 123_456.7, j as f64 * 98_765.4);
                        assert_eq!(
                            projection.inverse_project_unchecked(x, y),
                            reference.inverse_project_unchecked(x, y),
                            "({x}, {y})"
                        );
                    }
                }
            }
        }
        assert!(LambertConformal::new(0.0, 0.0, 30.0, -30.0, sphere).is_err());
    }
}
