//! Belopp i hela kronor, som K2 punkt 3.9 kräver, utan att summorna slutar
//! stämma.
//!
//! Avrundas varje post för sig kan balansräkningens två sidor skilja några
//! kronor fast de är lika i öre. Här avrundas i stället den löpande summan:
//! post nummer k blir `avrunda(summan av post 1..k) − avrunda(summan av post
//! 1..k−1)`. Varje post hamnar högst en krona från sitt eget avrundade värde,
//! och summan av de avrundade posterna är alltid den avrundade summan.

/// Öre till hela kronor, avrundat bort från noll vid exakt 50 öre.
pub fn round_kr(ore: i64) -> i64 {
    let whole = ore / 100;
    let rest = ore % 100;
    if rest >= 50 {
        whole + 1
    } else if rest <= -50 {
        whole - 1
    } else {
        whole
    }
}

/// Posterna i hela kronor, avrundade via den löpande summan.
pub fn allocate(values_ore: &[i64]) -> Vec<i64> {
    let mut out = Vec::with_capacity(values_ore.len());
    let mut sum = 0_i64;
    let mut rounded_before = 0_i64;
    for v in values_ore {
        sum += v;
        let rounded = round_kr(sum);
        out.push(rounded - rounded_before);
        rounded_before = rounded;
    }
    out
}

/// Som [`allocate`], men posten på plats `fixed` får ett givet belopp i
/// kronor (till exempel årets resultat ur resultaträkningen). De övriga
/// posterna fördelar resten så att summan blir den avrundade summan; en
/// skillnad på någon krona läggs på den största av dem.
pub fn allocate_with_fixed(values_ore: &[i64], fixed: usize, fixed_kr: i64) -> Vec<i64> {
    let target = round_kr(values_ore.iter().sum::<i64>()) - fixed_kr;
    let others: Vec<i64> = values_ore
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != fixed)
        .map(|(_, v)| *v)
        .collect();
    let mut rounded = allocate(&others);
    let diff = target - rounded.iter().sum::<i64>();
    if diff != 0
        && let Some(i) = (0..rounded.len()).max_by_key(|i| others[*i].abs())
    {
        rounded[i] += diff;
    }
    let mut out = Vec::with_capacity(values_ore.len());
    let mut it = rounded.into_iter();
    for i in 0..values_ore.len() {
        if i == fixed {
            out.push(fixed_kr);
        } else {
            out.push(it.next().unwrap_or(0));
        }
    }
    out
}

/// Ett belopp i hela kronor med mellanrum mellan tusentalen och minustecken,
/// till exempel "−25 000".
pub fn kr_text(kr: i64) -> String {
    let digits = kr.unsigned_abs().to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push('\u{a0}');
        }
        grouped.push(c);
    }
    if kr < 0 {
        format!("\u{2212}{grouped}")
    } else {
        grouped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_half_away_from_zero() {
        assert_eq!(round_kr(149), 1);
        assert_eq!(round_kr(150), 2);
        assert_eq!(round_kr(-150), -2);
        assert_eq!(round_kr(-149), -1);
    }

    #[test]
    fn the_sum_of_rounded_posts_is_the_rounded_sum() {
        // Tre poster på 0,50 kr: var för sig 1 + 1 + 1 = 3, men summan 1,50 blir 2.
        let posts = [50, 50, 50];
        let r = allocate(&posts);
        assert_eq!(r.iter().sum::<i64>(), round_kr(150));
        assert!(r.iter().all(|k| (0..=1).contains(k)));
        let mixed = [123_456, -78_951, 1_049, 99];
        assert_eq!(
            allocate(&mixed).iter().sum::<i64>(),
            round_kr(mixed.iter().sum())
        );
    }

    #[test]
    fn a_fixed_post_keeps_its_amount() {
        let posts = [2_500_049, 49, 1_250_149];
        let r = allocate_with_fixed(&posts, 2, 12_502);
        assert_eq!(r[2], 12_502);
        assert_eq!(r.iter().sum::<i64>(), round_kr(posts.iter().sum()));
    }

    #[test]
    fn amounts_as_text() {
        assert_eq!(kr_text(0), "0");
        assert_eq!(kr_text(25_000), "25\u{a0}000");
        assert_eq!(kr_text(-1_234_567), "\u{2212}1\u{a0}234\u{a0}567");
    }
}
