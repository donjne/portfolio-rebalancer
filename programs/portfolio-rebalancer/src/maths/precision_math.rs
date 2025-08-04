use super::*;

/// Rounding modes for financial calculations
#[derive(PartialEq, Clone, Copy)]
pub enum Rounding {
    Up,
    Down,
}

/// Safe multiplication with division for precise calculations
/// Formula: (x * y) / denominator
pub fn safe_mul_div(
    x: u64,
    y: u64,
    denominator: u64,
    rounding: Rounding,
) -> Result<u64> {
    require!(denominator > 0, RebalancerError::DivisionByZero);
    
    // Use u128 to prevent overflow in multiplication
    let x_u128 = x as u128;
    let y_u128 = y as u128;
    let denominator_u128 = denominator as u128;
    
    let product = x_u128.safe_mul(y_u128)?;
    
    let result = match rounding {
        Rounding::Up => {
            // Ceiling division: (a + b - 1) / b
            product.safe_add(denominator_u128)?
                .safe_sub(1u128)?
                .safe_div(denominator_u128)?
        },
        Rounding::Down => {
            product.safe_div(denominator_u128)?
        }
    };
    
    // Convert back to u64 with overflow check
    u64::try_from(result).map_err(|_| RebalancerError::MathematicalOverflow.into())
}

/// Convert percentage to basis points
pub fn percentage_to_bps(percentage: u64) -> Result<u64> {
    require!(percentage <= 100, RebalancerError::InvalidPercentage);
    percentage.safe_mul(100) // 1% = 100 basis points
}

/// Convert basis points to percentage (with precision)
pub fn bps_to_percentage(bps: u64) -> Result<u64> {
    require!(bps <= BASIS_POINTS_MAX, RebalancerError::InvalidPercentage);
    bps.safe_div(100)
}

/// Calculate percentage of a value using basis points
pub fn calculate_percentage(value: u64, bps: u64) -> Result<u64> {
    require!(bps <= BASIS_POINTS_MAX, RebalancerError::InvalidPercentage);
    safe_mul_div(value, bps, BASIS_POINTS_MAX, Rounding::Down)
}

/// Normalize value to a specific scale (0 to max_scale)
pub fn normalize_to_scale(
    value: u64,
    min_value: u64,
    max_value: u64,
    max_scale: u64,
) -> Result<u64> {
    require!(max_value > min_value, RebalancerError::InvalidInputParameters);
    require!(value >= min_value && value <= max_value, RebalancerError::CalculationOutOfBounds);
    
    if max_value == min_value {
        return Ok(max_scale.safe_div(2)?); // Return middle value
    }
    
    let adjusted_value = value.safe_sub(min_value)?;
    let range = max_value.safe_sub(min_value)?;
    
    safe_mul_div(adjusted_value, max_scale, range, Rounding::Down)
}

/// Calculate weighted average of multiple values
pub struct WeightedValue {
    pub value: u64,
    pub weight: u64,
}

pub fn calculate_weighted_average(values: &[WeightedValue]) -> Result<u64> {
    require!(!values.is_empty(), RebalancerError::InvalidInputParameters);
    
    let mut total_weighted_sum = 0u128;
    let mut total_weight = 0u128;
    
    for item in values {
        let weighted_value = (item.value as u128).safe_mul(item.weight as u128)?;
        total_weighted_sum = total_weighted_sum.safe_add(weighted_value)?;
        total_weight = total_weight.safe_add(item.weight as u128)?;
    }
    
    require!(total_weight > 0, RebalancerError::DivisionByZero);
    
    let result = total_weighted_sum.safe_div(total_weight)?;
    u64::try_from(result).map_err(|_| RebalancerError::MathematicalOverflow.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_safe_mul_div() {
        // Basic calculation: (100 * 50) / 10 = 500
        assert_eq!(safe_mul_div(100, 50, 10, Rounding::Down).unwrap(), 500);
        
        // Rounding up: (100 * 33) / 100 = 33.0 -> 33 (down), 34 (up)
        assert_eq!(safe_mul_div(100, 33, 100, Rounding::Down).unwrap(), 33);
        assert_eq!(safe_mul_div(100, 33, 100, Rounding::Up).unwrap(), 34);
    }

    #[test]
    fn test_percentage_calculations() {
        // 25% of 1000 should be 250
        assert_eq!(calculate_percentage(1000, 2500).unwrap(), 250);
        
        // 100% of 1000 should be 1000
        assert_eq!(calculate_percentage(1000, 10000).unwrap(), 1000);
        
        // 0% of 1000 should be 0
        assert_eq!(calculate_percentage(1000, 0).unwrap(), 0);
    }

    #[test]
    fn test_normalization() {
        // Normalize 75 in range [0, 100] to scale [0, 10000]
        assert_eq!(normalize_to_scale(75, 0, 100, 10000).unwrap(), 7500);
        
        // Normalize 50 in range [0, 100] to scale [0, 10000] (middle)
        assert_eq!(normalize_to_scale(50, 0, 100, 10000).unwrap(), 5000);
    }

    #[test]
    fn test_weighted_average() {
        let values = vec![
            WeightedValue { value: 100, weight: 3 },
            WeightedValue { value: 200, weight: 2 },
            WeightedValue { value: 300, weight: 1 },
        ];
        
        // (100*3 + 200*2 + 300*1) / (3+2+1) = 1000/6 = 166
        assert_eq!(calculate_weighted_average(&values).unwrap(), 166);
    }
}