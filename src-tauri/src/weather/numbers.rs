//! Spellout de números enteros en español neutro (sin voseo, sin
//! rioplatense) para uso en TTS. Cubre el rango `-50..=50` que
//! representa climas terrestres normales.
//!
//! Ejemplos:
//!   -5  → "menos cinco"
//!    0  → "cero"
//!   20  → "veinte"
//!   21  → "veintiuno"
//!   30  → "treinta"
//!   45  → "cuarenta y cinco"

/// Devuelve el número en palabras en español neutro.
/// Para números fuera de `[-50, 50]`, devuelve el número como string
/// decimal (la TTS suele leerlo bien como fallback).
pub fn spellout(n: i32) -> String {
    if n < -50 || n > 50 {
        return n.to_string();
    }
    if n < 0 {
        return format!("menos {}", spellout_positive(-n));
    }
    spellout_positive(n)
}

fn spellout_positive(n: i32) -> String {
    debug_assert!(n >= 0 && n <= 50);
    match n {
        0 => "cero".into(),
        1 => "uno".into(),
        2 => "dos".into(),
        3 => "tres".into(),
        4 => "cuatro".into(),
        5 => "cinco".into(),
        6 => "seis".into(),
        7 => "siete".into(),
        8 => "ocho".into(),
        9 => "nueve".into(),
        10 => "diez".into(),
        11 => "once".into(),
        12 => "doce".into(),
        13 => "trece".into(),
        14 => "catorce".into(),
        15 => "quince".into(),
        16 => "dieciséis".into(),
        17 => "diecisiete".into(),
        18 => "dieciocho".into(),
        19 => "diecinueve".into(),
        20 => "veinte".into(),
        21 => "veintiuno".into(),
        22 => "veintidós".into(),
        23 => "veintitrés".into(),
        24 => "veinticuatro".into(),
        25 => "veinticinco".into(),
        26 => "veintiséis".into(),
        27 => "veintisiete".into(),
        28 => "veintiocho".into(),
        29 => "veintinueve".into(),
        30 => "treinta".into(),
        31..=39 => format!("treinta y {}", spellout_positive(n - 30)),
        40 => "cuarenta".into(),
        41..=49 => format!("cuarenta y {}", spellout_positive(n - 40)),
        50 => "cincuenta".into(),
        _ => unreachable!("fuera de rango: {}", n),
    }
}

/// Construye la frase de anuncio del clima en español neutro.
/// Formato: "La temperatura en {ciudad} es de {N} grados".
/// Para temperaturas negativas, "es de menos N grados".
pub fn build_phrase(city: &str, temp_c: f64) -> String {
    let rounded = temp_c.round() as i32;
    let words = spellout(rounded);
    format!("La temperatura en {city} es de {words} grados")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellout_zero_and_units() {
        assert_eq!(spellout(0), "cero");
        assert_eq!(spellout(1), "uno");
        assert_eq!(spellout(5), "cinco");
        assert_eq!(spellout(9), "nueve");
    }

    #[test]
    fn spellout_teens() {
        assert_eq!(spellout(10), "diez");
        assert_eq!(spellout(11), "once");
        assert_eq!(spellout(15), "quince");
        assert_eq!(spellout(16), "dieciséis");
        assert_eq!(spellout(19), "diecinueve");
    }

    #[test]
    fn spellout_tens() {
        assert_eq!(spellout(20), "veinte");
        assert_eq!(spellout(21), "veintiuno");
        assert_eq!(spellout(22), "veintidós");
        assert_eq!(spellout(29), "veintinueve");
        assert_eq!(spellout(30), "treinta");
        assert_eq!(spellout(40), "cuarenta");
        assert_eq!(spellout(50), "cincuenta");
    }

    #[test]
    fn spellout_compound_tens() {
        assert_eq!(spellout(32), "treinta y dos");
        assert_eq!(spellout(45), "cuarenta y cinco");
        assert_eq!(spellout(49), "cuarenta y nueve");
        assert_eq!(spellout(39), "treinta y nueve");
    }

    #[test]
    fn spellout_negatives() {
        assert_eq!(spellout(-1), "menos uno");
        assert_eq!(spellout(-5), "menos cinco");
        assert_eq!(spellout(-15), "menos quince");
        assert_eq!(spellout(-20), "menos veinte");
        assert_eq!(spellout(-25), "menos veinticinco");
        assert_eq!(spellout(-30), "menos treinta");
        assert_eq!(spellout(-50), "menos cincuenta");
    }

    #[test]
    fn spellout_out_of_range_falls_back() {
        // Fuera de [-50, 50] devuelve el número como string.
        assert_eq!(spellout(100), "100");
        assert_eq!(spellout(-100), "-100");
        assert_eq!(spellout(51), "51");
    }

    #[test]
    fn build_phrase_basic() {
        assert_eq!(
            build_phrase("Santiago", 20.0),
            "La temperatura en Santiago es de veinte grados"
        );
    }

    #[test]
    fn build_phrase_negative() {
        assert_eq!(
            build_phrase("Valparaíso", -5.0),
            "La temperatura en Valparaíso es de menos cinco grados"
        );
    }

    #[test]
    fn build_phrase_zero() {
        assert_eq!(
            build_phrase("Concepción", 0.4),
            "La temperatura en Concepción es de cero grados"
        );
    }

    #[test]
    fn build_phrase_rounds() {
        // 19.6 redondea a 20 → "veinte"
        assert_eq!(
            build_phrase("Ancud", 19.6),
            "La temperatura en Ancud es de veinte grados"
        );
        // 20.4 redondea a 20 → "veinte"
        assert_eq!(
            build_phrase("Arica", 20.4),
            "La temperatura en Arica es de veinte grados"
        );
    }
}
