//! The WorldState/constant comparison and Boolean OR operators used by the BG widgets.
//! Opcode definitions: TrinityCore a352b1fa, DBCEnums.h and ConditionMgr.cpp.

#[derive(Debug)]
pub(super) struct Expression(Vec<Comparison>);

#[derive(Debug)]
struct Comparison {
    state: u32,
    operator: Operator,
    constant: i32,
}

#[derive(Debug)]
enum Operator {
    Equal,
    GreaterOrEqual,
}

impl Expression {
    pub(super) fn decode(hex: &str) -> Result<Self, String> {
        if !hex.is_ascii() || hex.len() % 2 != 0 {
            return Err("invalid expression hex".into());
        }
        let data = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("invalid expression hex: {error}"))?;
        let Some((enabled, mut bytes)) = data.split_first() else {
            return Err("missing expression header".into());
        };
        if *enabled != 1 {
            return Err(format!("unsupported expression header: {enabled}"));
        }
        let mut comparisons = Vec::new();
        loop {
            let (comparison, logic, rest) = decode_comparison(bytes)?;
            comparisons.push(comparison);
            match logic {
                0 if rest.iter().all(|byte| *byte == 0) => return Ok(Self(comparisons)),
                2 => bytes = rest,
                _ => {
                    return Err(format!(
                        "unsupported expression logic: {logic}, trailing {rest:?}"
                    ));
                }
            }
        }
    }

    pub(super) fn evaluate(&self, world_state: &impl Fn(u32) -> Option<i32>) -> Option<i32> {
        let mut all_known = true;
        for comparison in &self.0 {
            let Some(value) = world_state(comparison.state) else {
                all_known = false;
                continue;
            };
            let matches = match comparison.operator {
                Operator::Equal => value == comparison.constant,
                Operator::GreaterOrEqual => value >= comparison.constant,
            };
            if matches {
                return Some(1);
            }
        }
        all_known.then_some(0)
    }
}

fn decode_comparison(bytes: &[u8]) -> Result<(Comparison, u8, &[u8]), String> {
    let [
        2,
        s0,
        s1,
        s2,
        s3,
        0,
        operator,
        1,
        c0,
        c1,
        c2,
        c3,
        0,
        logic,
        ref rest @ ..,
    ] = *bytes
    else {
        return Err(format!(
            "unsupported expression operand or arithmetic: {bytes:?}"
        ));
    };
    let operator = match operator {
        1 => Operator::Equal,
        6 => Operator::GreaterOrEqual,
        _ => return Err(format!("unsupported expression comparison: {operator}")),
    };
    let state = u32::from_le_bytes([s0, s1, s2, s3]);
    let constant = i32::from_le_bytes([c0, c1, c2, c3]);
    Ok((
        Comparison {
            state,
            operator,
            constant,
        },
        logic,
        rest,
    ))
}

#[cfg(test)]
mod tests {
    use super::Expression;

    #[test]
    fn deephaul_player_condition_expression_13915_needs_the_exact_live_world_state() {
        let expression = Expression::decode("0102AC1E0000000101010000000000").unwrap();
        assert_eq!(expression.evaluate(&|_| None), None);
        assert_eq!(
            expression.evaluate(&|id| (id == 7852).then_some(0)),
            Some(0)
        );
        assert_eq!(
            expression.evaluate(&|id| (id == 7852).then_some(1)),
            Some(1)
        );
    }

    #[test]
    fn unsupported_expression_comparison_is_rejected() {
        let error = Expression::decode("0102AC1E0000000301010000000000").unwrap_err();
        assert_eq!(error, "unsupported expression comparison: 3");
    }
}
