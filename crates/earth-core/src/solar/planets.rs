use std::f64::consts::TAU;

use glam::{DMat3, DVec3};

use super::{ASTRONOMICAL_UNIT_M, Body};

pub(super) struct Elements {
    base: [f64; 6],
    rate: [f64; 6],
}

pub(super) const PLANETS: [(Body, Elements); 8] = [
    (
        Body::Mercury,
        Elements {
            base: [
                0.38709927,
                0.20563593,
                7.00497902,
                252.25032350,
                77.45779628,
                48.33076593,
            ],
            rate: [
                0.00000037,
                0.00001906,
                -0.00594749,
                149472.67411175,
                0.16047689,
                -0.12534081,
            ],
        },
    ),
    (
        Body::Venus,
        Elements {
            base: [
                0.72333566,
                0.00677672,
                3.39467605,
                181.97909950,
                131.60246718,
                76.67984255,
            ],
            rate: [
                0.00000390,
                -0.00004107,
                -0.00078890,
                58517.81538729,
                0.00268329,
                -0.27769418,
            ],
        },
    ),
    (
        Body::Earth,
        Elements {
            base: [
                1.00000261,
                0.01671123,
                -0.00001531,
                100.46457166,
                102.93768193,
                0.0,
            ],
            rate: [
                0.00000562,
                -0.00004392,
                -0.01294668,
                35999.37244981,
                0.32327364,
                0.0,
            ],
        },
    ),
    (
        Body::Mars,
        Elements {
            base: [
                1.52371034,
                0.09339410,
                1.84969142,
                -4.55343205,
                -23.94362959,
                49.55953891,
            ],
            rate: [
                0.00001847,
                0.00007882,
                -0.00813131,
                19140.30268499,
                0.44441088,
                -0.29257343,
            ],
        },
    ),
    (
        Body::Jupiter,
        Elements {
            base: [
                5.20288700,
                0.04838624,
                1.30439695,
                34.39644051,
                14.72847983,
                100.47390909,
            ],
            rate: [
                -0.00011607,
                -0.00013253,
                -0.00183714,
                3034.74612775,
                0.21252668,
                0.20469106,
            ],
        },
    ),
    (
        Body::Saturn,
        Elements {
            base: [
                9.53667594,
                0.05386179,
                2.48599187,
                49.95424423,
                92.59887831,
                113.66242448,
            ],
            rate: [
                -0.00125060,
                -0.00050991,
                0.00193609,
                1222.49362201,
                -0.41897216,
                -0.28867794,
            ],
        },
    ),
    (
        Body::Uranus,
        Elements {
            base: [
                19.18916464,
                0.04725744,
                0.77263783,
                313.23810451,
                170.95427630,
                74.01692503,
            ],
            rate: [
                -0.00196176,
                -0.00004397,
                -0.00242939,
                428.48202785,
                0.40805281,
                0.04240589,
            ],
        },
    ),
    (
        Body::Neptune,
        Elements {
            base: [
                30.06992276,
                0.00859048,
                1.77004347,
                -55.12002969,
                44.96476227,
                131.78422574,
            ],
            rate: [
                0.00026291,
                0.00005105,
                0.00035372,
                218.45945325,
                -0.32241464,
                -0.00508664,
            ],
        },
    ),
];

impl Elements {
    pub(super) fn position(&self, centuries: f64, eccentric_anomaly_offset: f64) -> DVec3 {
        let [
            semi_major,
            eccentricity,
            inclination,
            mean_longitude,
            perihelion,
            node,
        ] = std::array::from_fn(|i| self.base[i] + self.rate[i] * centuries);
        let mean_anomaly = (mean_longitude - perihelion).to_radians().rem_euclid(TAU);
        let mut eccentric_anomaly = mean_anomaly + eccentricity * mean_anomaly.sin();
        for _ in 0..8 {
            eccentric_anomaly -=
                (eccentric_anomaly - eccentricity * eccentric_anomaly.sin() - mean_anomaly)
                    / (1.0 - eccentricity * eccentric_anomaly.cos());
        }
        let (sin_e, cos_e) = (eccentric_anomaly + eccentric_anomaly_offset).sin_cos();
        let in_plane = DVec3::new(
            semi_major * (cos_e - eccentricity),
            semi_major * (1.0 - eccentricity * eccentricity).sqrt() * sin_e,
            0.0,
        );
        DMat3::from_rotation_z(node.to_radians())
            * DMat3::from_rotation_x(inclination.to_radians())
            * DMat3::from_rotation_z((perihelion - node).to_radians())
            * in_plane
            * ASTRONOMICAL_UNIT_M
    }
}
