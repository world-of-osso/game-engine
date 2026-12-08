const SOURCE_PLANES: &[i16] = include!("priorities.in");

pub(super) fn render_priority(plane: i16) -> Result<i32, String> {
    map_rank(SOURCE_PLANES, plane).ok_or_else(|| {
        format!(
            "Ribbon priority {plane} absent from census; regenerate with scripts/census_ribbon_priorities.py"
        )
    })
}

fn map_rank(planes: &[i16], plane: i16) -> Option<i32> {
    let rank = planes.binary_search(&plane).ok()?;
    let higher_planes = planes.len() - rank - 1;
    // Leave one distinct Godot slot for each lower and higher source rank. Both
    // ends of the interval increase strictly with rank, as does the source value.
    let first_slot = i32::from(i8::MIN) + rank as i32;
    let last_slot = i32::from(i8::MAX) - higher_planes as i32;
    Some(i32::from(plane).max(first_slot).min(last_slot))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ribbon_priority_rank_preserves_boundaries_and_signed_extremes() {
        let planes = [i16::MIN, -3, 0, 127, 128, 135, i16::MAX];
        let slots = planes.map(|plane| map_rank(&planes, plane).unwrap());
        assert_eq!(slots, [-128, -3, 0, 124, 125, 126, 127]);
        assert_eq!(map_rank(&planes, 129), None);
    }

    #[test]
    fn ribbon_priority_census_keeps_dark_harvest_and_rejects_unknown_planes() {
        let slots: Vec<_> = SOURCE_PLANES
            .iter()
            .map(|&plane| render_priority(plane).unwrap())
            .collect();
        assert!(slots.iter().all(|slot| (-128..=127).contains(slot)));
        assert!(slots.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(render_priority(0), Ok(0));
        assert!(render_priority(125).unwrap() < render_priority(135).unwrap());
        assert!(render_priority(128).unwrap_err().contains("128"));
    }
}
