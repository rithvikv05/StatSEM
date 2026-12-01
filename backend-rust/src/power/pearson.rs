//! Integrate the exact bivariate-normal Pearson density on Fisher's z scale.
pub(super) struct Pearson {
    n: f64,
    centre: f64,
    scale: f64,
    rho: f64,
    mass: Vec<f64>,
    total: f64,
}
impl Pearson {
    pub(super) fn new(n: usize, rho: f64) -> Self {
        let mut law = Self {
            n: n as f64,
            centre: rho.atanh(),
            scale: ((n - 2) as f64).sqrt(),
            rho,
            mass: Vec::with_capacity(80),
            total: 0.0,
        };
        for i in -40..40 {
            let mass = law.integrate(i as f64, (i + 1) as f64);
            law.mass.push(mass);
            law.total += mass;
        }
        law
    }
    fn density(&self, u: f64) -> f64 {
        let d = u / self.scale;
        let z = self.centre + d;
        // log(cosh(d)) near zero without subtracting nearly equal numbers.
        let log_cosh = (2.0 * (d / 2.0).sinh().powi(2)).ln_1p();
        let base =
            (0.5 * (z.cosh().ln() - self.centre.cosh().ln()) - (self.n - 1.5) * log_cosh).exp();
        let arg = (1.0 + self.rho * z.tanh()) / 2.0;
        // 2F1(1/2,1/2;n-1/2;arg). Pfaff/near-one evaluations for low n
        // use an Euler integral to avoid slow series convergence.
        let hyper = if arg > 0.9 && self.n < 12.0 {
            let integrand = |theta: f64| {
                theta.cos().powf(2.0 * self.n - 3.0) / (1.0 - arg * theta.sin().powi(2)).sqrt()
            };
            let normalizer = |theta: f64| theta.cos().powf(2.0 * self.n - 3.0);
            let half = std::f64::consts::FRAC_PI_2;
            (0..8)
                .map(|i| {
                    gauss(
                        i as f64 * half / 8.0,
                        (i + 1) as f64 * half / 8.0,
                        integrand,
                    )
                })
                .sum::<f64>()
                / (0..8)
                    .map(|i| {
                        gauss(
                            i as f64 * half / 8.0,
                            (i + 1) as f64 * half / 8.0,
                            normalizer,
                        )
                    })
                    .sum::<f64>()
        } else {
            let (mut sum, mut term) = (1.0, 1.0);
            for i in 0..400 {
                let j = i as f64;
                term *= (j + 0.5).powi(2) * arg / ((self.n - 0.5 + j) * (j + 1.0));
                sum += term;
                if term < 1e-16 {
                    break;
                }
            }
            sum
        };
        base * hyper
    }
    fn integrate(&self, lo: f64, hi: f64) -> f64 {
        gauss(lo, hi, |u| self.density(u))
    }
    pub(super) fn tail(&self, x: f64, upper: bool) -> f64 {
        let u = (x.atanh() - self.centre) * self.scale;
        if u <= -40.0 {
            return if upper { 1.0 } else { 0.0 };
        }
        if u >= 40.0 {
            return if upper { 0.0 } else { 1.0 };
        }
        let lo = u.floor();
        let i = (lo as i32 + 40) as usize;
        let mass = if upper {
            self.integrate(u, lo + 1.0) + self.mass[i + 1..].iter().sum::<f64>()
        } else {
            self.mass[..i].iter().sum::<f64>() + self.integrate(lo, u)
        };
        (mass / self.total).clamp(0.0, 1.0)
    }
}

fn gauss(lo: f64, hi: f64, f: impl Fn(f64) -> f64) -> f64 {
    let mid = (lo + hi) / 2.0;
    let width = (hi - lo) / 2.0;
    [
        (0.1834346424956498, 0.3626837833783620),
        (0.5255324099163290, 0.3137066458778873),
        (0.7966664774136267, 0.2223810344533745),
        (0.9602898564975363, 0.1012285362903763),
    ]
    .iter()
    .map(|(x, w)| w * (f(mid - width * x) + f(mid + width * x)))
    .sum::<f64>()
        * width
}
