use rosu_pp::{Beatmap, Difficulty, any::DifficultyAttributes};

/// Calculates the effective Approach Rate (AR) after applying a BPM multiplier.
///
/// Mirrors `DifficultyCalculator.CalculateMultipliedAR` from the C# implementation,
/// searching in 0.1 AR increments across `[0.0, 11.0]` for the closest match.
pub fn calculate_multiplied_ar(original_ar: f64, bpm_multiplier: f64) -> f64 {
    if !bpm_multiplier.is_finite() || bpm_multiplier <= 0.0 {
        return original_ar.clamp(0.0, 11.0);
    }

    let new_bpm_ms = approach_rate_to_ms(original_ar) / bpm_multiplier;
    ms_to_approach_rate(new_bpm_ms).clamp(0.0, 11.0)
}

fn approach_rate_to_ms(approach_rate: f64) -> f64 {
    if approach_rate <= 5.0 {
        1800.0 - approach_rate * 120.0
    } else {
        1200.0 - (approach_rate - 5.0) * 150.0
    }
}

fn ms_to_approach_rate(ms: f64) -> f64 {
    let mut best_ar = 0.0;
    let mut smallest_diff = f64::INFINITY;

    for i in 0..=110 {
        let ar = i as f64 / 10.0;
        let diff = (approach_rate_to_ms(ar) - ms).abs();
        if diff < smallest_diff {
            smallest_diff = diff;
            best_ar = ar;
        }
    }

    best_ar
}

/// Calculates the effective Overall Difficulty (OD) after applying a BPM multiplier.
///
/// Mirrors `DifficultyCalculator.CalculateMultipliedOD` from the C# implementation,
/// rounding to one decimal place and clamping to `[0.0, 11.0]`.
pub fn calculate_multiplied_od(original_od: f64, bpm_multiplier: f64) -> f64 {
    if !bpm_multiplier.is_finite() || bpm_multiplier <= 0.0 {
        return original_od.clamp(0.0, 11.0);
    }

    let new_bpm_ms = overall_difficulty_to_ms(original_od) / bpm_multiplier;
    let new_bpm_od = ms_to_overall_difficulty(new_bpm_ms);
    ((new_bpm_od * 10.0).round() / 10.0).clamp(0.0, 11.0)
}

fn overall_difficulty_to_ms(od: f64) -> f64 {
    -6.0 * od + 79.5
}

fn ms_to_overall_difficulty(ms: f64) -> f64 {
    (79.5 - ms) / 6.0
}

/// Calculates `(stars, aim_stars, speed_stars)` in-process from raw `.osu` file bytes.
///
/// For osu!standard beatmaps, returns the total star rating alongside aim and speed ratings.
/// For other game modes (taiko, catch, mania), returns `(stars, 0.0, 0.0)`.
/// Returns `(0.0, 0.0, 0.0)` if parsing fails or the beatmap is flagged as suspicious.
pub fn calculate_star_rating(osu_bytes: &[u8]) -> (f64, f64, f64) {
    let Ok(map) = Beatmap::from_bytes(osu_bytes) else {
        return (0.0, 0.0, 0.0);
    };

    if map.hit_objects.is_empty() {
        return (0.0, 0.0, 0.0);
    }

    let Ok(attrs) = Difficulty::new().checked_calculate(&map) else {
        return (0.0, 0.0, 0.0);
    };

    match attrs {
        DifficultyAttributes::Osu(osu) => {
            if osu.stars.is_finite() && osu.aim.is_finite() && osu.speed.is_finite() {
                (osu.stars, osu.aim, osu.speed)
            } else {
                (0.0, 0.0, 0.0)
            }
        }
        other => {
            let stars = other.stars();
            if stars.is_finite() {
                (stars, 0.0, 0.0)
            } else {
                (0.0, 0.0, 0.0)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn multiplied_ar_common_cases() {
        assert!(approx_eq(calculate_multiplied_ar(9.0, 1.5), 10.3));
        assert!(approx_eq(calculate_multiplied_ar(10.0, 1.5), 11.0));
        assert!(approx_eq(calculate_multiplied_ar(9.0, 0.75), 7.7));
        assert!(approx_eq(calculate_multiplied_ar(5.0, 1.0), 5.0));
        assert!(approx_eq(calculate_multiplied_ar(0.0, 0.5), 0.0));
    }

    #[test]
    fn multiplied_ar_invalid_multiplier() {
        assert!(approx_eq(calculate_multiplied_ar(8.5, 0.0), 8.5));
        assert!(approx_eq(calculate_multiplied_ar(8.5, -1.5), 8.5));
        assert!(approx_eq(calculate_multiplied_ar(12.0, 0.0), 11.0));
    }

    #[test]
    fn multiplied_od_common_cases() {
        // (-6 * 8 + 79.5) / 1.5 = 21.0 -> (79.5 - 21.0) / 6 = 9.75 -> rounds to 9.8
        assert!(approx_eq(calculate_multiplied_od(8.0, 1.5), 9.8));
        // (-6 * 9 + 79.5) / (1 / 1.5) = 38.25 -> (79.5 - 38.25) / 6 = 6.875 -> rounds to 6.9
        assert!(approx_eq(calculate_multiplied_od(9.0, 1.0 / 1.5), 6.9));
        assert!(approx_eq(calculate_multiplied_od(10.0, 1.5), 11.0));
        assert!(approx_eq(calculate_multiplied_od(0.0, 0.5), 0.0));
        assert!(approx_eq(calculate_multiplied_od(7.0, 1.0), 7.0));
    }

    #[test]
    fn multiplied_od_invalid_multiplier() {
        assert!(approx_eq(calculate_multiplied_od(8.5, 0.0), 8.5));
        assert!(approx_eq(calculate_multiplied_od(8.5, -2.0), 8.5));
        assert!(approx_eq(calculate_multiplied_od(-1.0, 0.0), 0.0));
    }

    #[test]
    fn star_rating_minimal_osu_map() {
        let osu_data = b"\
osu file format v14

[General]
AudioFilename: audio.mp3
Mode: 0

[Difficulty]
HPDrainRate:5
CircleSize:4
OverallDifficulty:8
ApproachRate:9
SliderMultiplier:1.4
SliderTickRate:1

[TimingPoints]
0,500,4,2,0,100,1,0

[HitObjects]
64,192,1000,1,0,0:0:0:0:
192,192,1250,1,0,0:0:0:0:
320,192,1500,1,0,0:0:0:0:
448,192,1750,1,0,0:0:0:0:
320,96,2000,1,0,0:0:0:0:
192,288,2250,1,0,0:0:0:0:
";
        let (stars, aim, speed) = calculate_star_rating(osu_data);
        assert!(stars > 0.0, "expected positive stars, got {stars}");
        assert!(aim > 0.0, "expected positive aim stars, got {aim}");
        assert!(speed > 0.0, "expected positive speed stars, got {speed}");
    }

    #[test]
    fn star_rating_invalid_bytes_returns_zeros() {
        assert_eq!(calculate_star_rating(b""), (0.0, 0.0, 0.0));
        assert_eq!(calculate_star_rating(b"not a beatmap"), (0.0, 0.0, 0.0));
    }
}
