use super::*;

/// Calculate the composite performance score using weighted formula
/// Formula: (Normalized Yield × 45%) + (Normalized Balance × 35%) + (Normalized Inverse Volatility × 20%)
pub fn calculate_performance_score(
    yield_rate: u64,      // Annual yield in basis points (0-50000)
    balance: u64,         // Current capital allocated in lamports
    volatility: u32,      // Risk score 0-10000 (100.00% max)
) -> Result<u64> {
    // Normalize each metric to 0-10000 scale
    let normalized_yield = normalize_yield_rate(yield_rate)?;
    let normalized_balance = normalize_balance(balance)?;
    let normalized_inverse_volatility = normalize_inverse_volatility(volatility)?;
    
    // Apply weights to each component
    let yield_component = calculate_percentage(normalized_yield, YIELD_WEIGHT_BPS)?;
    let balance_component = calculate_percentage(normalized_balance, BALANCE_WEIGHT_BPS)?;
    let volatility_component = calculate_percentage(normalized_inverse_volatility, VOLATILITY_WEIGHT_BPS)?;
    
    // Sum all components for final score
    let performance_score = yield_component
        .safe_add(balance_component)?
        .safe_add(volatility_component)?;
    
    // Ensure score doesn't exceed maximum possible
    let max_possible_score = BASIS_POINTS_MAX;
    if performance_score > max_possible_score {
        return Ok(max_possible_score);
    }
    
    Ok(performance_score)
}

/// Normalize yield rate from 0-50000 basis points to 0-10000 scale
pub fn normalize_yield_rate(yield_rate: u64) -> Result<u64> {
    let capped_yield = yield_rate.min(MAX_YIELD_RATE_BPS);
    safe_mul_div(capped_yield, BASIS_POINTS_MAX, MAX_YIELD_RATE_BPS, Rounding::Down)
}

/// Normalize balance using logarithmic scaling for better distribution
/// Range: 0.1 SOL to 100 SOL mapped to 0-10000 scale
pub fn normalize_balance(balance: u64) -> Result<u64> {
    if balance == 0 {
        return Ok(0);
    }
    
    // Cap balance at maximum for normalization
    let capped_balance = balance.min(MAX_BALANCE_LAMPORTS);
    
    // Handle minimum threshold with linear scaling
    if capped_balance < MIN_BALANCE_LAMPORTS {
        // Linear scaling below minimum: 0 to MIN_BALANCE maps to 0 to 1000
        return safe_mul_div(capped_balance, 1000, MIN_BALANCE_LAMPORTS, Rounding::Down);
    }
    
    // Logarithmic scaling between minimum and maximum
    let log_balance = calculate_natural_log_scaled(capped_balance)?;
    let log_min = calculate_natural_log_scaled(MIN_BALANCE_LAMPORTS)?;
    let log_max = calculate_natural_log_scaled(MAX_BALANCE_LAMPORTS)?;
    
    if log_max <= log_min {
        return Ok(5000); // Return middle value if calculation fails
    }
    
    let normalized = log_balance
        .safe_sub(log_min)?
        .safe_mul(BASIS_POINTS_MAX)?
        .safe_div(log_max.safe_sub(log_min)?)?;
    
    Ok(normalized.min(BASIS_POINTS_MAX))
}

/// Calculate natural logarithm scaled by LOG_SCALE_FACTOR
/// This provides integer approximation of ln(x) * 1000
fn calculate_natural_log_scaled(value: u64) -> Result<u64> {
    if value == 0 {
        return Err(RebalancerError::DivisionByZero.into());
    }
    
    // Integer approximation of natural logarithm
    // Using the fact that ln(x) ≈ (x-1)/x for values close to 1
    // For larger values, we use bit manipulation for approximation
    
    let mut x = value;
    let mut result = 0u64;
    
    // Handle powers of 2 for efficiency
    while x >= 2 {
        x = x.safe_div(2)?;
        result = result.safe_add(693)?; // ln(2) ≈ 0.693, scaled by 1000
    }
    
    // Fine-tune using series approximation for remaining value
    if x > 1 {
        let remainder = x.safe_sub(1)?.safe_mul(LOG_SCALE_FACTOR)?.safe_div(x)?;
        result = result.safe_add(remainder)?;
    }
    
    Ok(result)
}

/// Normalize inverse volatility: 0-10000 volatility becomes 10000-0 inverse scale
pub fn normalize_inverse_volatility(volatility: u32) -> Result<u64> {
    let capped_volatility = volatility.min(MAX_VOLATILITY_SCORE);
    let volatility_u64 = capped_volatility as u64;
    BASIS_POINTS_MAX.safe_sub(volatility_u64)
}

/// Calculate average volatility across multiple strategies
pub fn calculate_average_volatility(volatility_scores: &[u32]) -> Result<u32> {
    require!(!volatility_scores.is_empty(), RebalancerError::InvalidInputParameters);
    
    let sum: u64 = volatility_scores
        .iter()
        .map(|&score| score as u64)
        .try_fold(0u64, |acc, score| acc.safe_add(score))?;
    
    let average = sum.safe_div(volatility_scores.len() as u64)?;
    
    u32::try_from(average).map_err(|_| RebalancerError::MathematicalOverflow.into())
}

/// Validate performance score components
pub fn validate_performance_inputs(
    yield_rate: u64,
    balance: u64,
    volatility: u32,
) -> Result<()> {
    require!(yield_rate <= MAX_YIELD_RATE_BPS, RebalancerError::ExcessiveYieldRate);
    require!(volatility <= MAX_VOLATILITY_SCORE, RebalancerError::InvalidVolatilityScore);
    require!(balance < u64::MAX / 1000, RebalancerError::BalanceOverflow);
    Ok(())
}

/// Performance scoring for batch operations
pub struct StrategyPerformanceInput {
    pub yield_rate: u64,
    pub balance: u64,
    pub volatility: u32,
}

pub struct StrategyPerformanceOutput {
    pub performance_score: u64,
    pub normalized_yield: u64,
    pub normalized_balance: u64,
    pub normalized_volatility: u64,
}

/// Calculate performance scores for multiple strategies
pub fn calculate_batch_performance_scores(
    strategies: &[StrategyPerformanceInput],
) -> Result<Vec<StrategyPerformanceOutput>> {
    let mut results = Vec::with_capacity(strategies.len());
    
    for strategy in strategies {
        validate_performance_inputs(
            strategy.yield_rate,
            strategy.balance,
            strategy.volatility,
        )?;
        
        let normalized_yield = normalize_yield_rate(strategy.yield_rate)?;
        let normalized_balance = normalize_balance(strategy.balance)?;
        let normalized_volatility = normalize_inverse_volatility(strategy.volatility)?;
        
        let performance_score = calculate_performance_score(
            strategy.yield_rate,
            strategy.balance,
            strategy.volatility,
        )?;
        
        results.push(StrategyPerformanceOutput {
            performance_score,
            normalized_yield,
            normalized_balance,
            normalized_volatility,
        });
    }
    
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_performance_score_calculation() {
        // Test case 1: High yield, high balance, low volatility (best case)
        let score1 = calculate_performance_score(
            20000,        // 200% yield
            50_000_000_000, // 50 SOL
            1000,         // 10% volatility
        ).unwrap();
        
        // Test case 2: Low yield, low balance, high volatility (worst case)
        let score2 = calculate_performance_score(
            500,          // 5% yield
            100_000_000,  // 0.1 SOL
            9000,         // 90% volatility
        ).unwrap();
        
        // Score1 should be significantly higher than Score2
        assert!(score1 > score2);
        assert!(score1 <= BASIS_POINTS_MAX);
        assert!(score2 <= BASIS_POINTS_MAX);
        
        println!("High performance score: {}, Low performance score: {}", score1, score2);
    }
    
    #[test]
    fn test_normalization_functions() {
        // Test yield normalization
        let norm_yield_max = normalize_yield_rate(50000).unwrap(); // 500% -> should be 10000
        let norm_yield_half = normalize_yield_rate(25000).unwrap(); // 250% -> should be 5000
        assert_eq!(norm_yield_max, 10000);
        assert_eq!(norm_yield_half, 5000);
        
        // Test volatility normalization (inverse)
        let norm_vol_min = normalize_inverse_volatility(0).unwrap(); // 0% vol -> 10000 score
        let norm_vol_max = normalize_inverse_volatility(10000).unwrap(); // 100% vol -> 0 score
        assert_eq!(norm_vol_min, 10000);
        assert_eq!(norm_vol_max, 0);
        
        println!("Normalization tests passed");
    }
    
    #[test]
    fn test_balance_normalization() {
        // Test minimum balance
        let norm_min = normalize_balance(100_000_000).unwrap(); // 0.1 SOL
        let norm_max = normalize_balance(100_000_000_000).unwrap(); // 100 SOL
        
        assert!(norm_min < norm_max);
        assert!(norm_min > 0);
        assert!(norm_max <= BASIS_POINTS_MAX);
        
        println!("Balance normalization: min={}, max={}", norm_min, norm_max);
    }
    
    #[test]
    fn test_edge_cases() {
        // Zero balance
        let score_zero = calculate_performance_score(10000, 0, 5000).unwrap();
        assert!(score_zero < BASIS_POINTS_MAX);
        
        // Maximum values
        let score_max = calculate_performance_score(50000, 100_000_000_000, 0).unwrap();
        assert_eq!(score_max, BASIS_POINTS_MAX);
        
        // Minimum values  
        let score_min = calculate_performance_score(0, 100_000_000, 10000).unwrap();
        assert!(score_min < 5000);
        
        println!("Edge case tests passed");
    }
    
    #[test]
    fn test_weighted_formula() {
        // Test that weights sum to 100%
        assert_eq!(YIELD_WEIGHT_BPS + BALANCE_WEIGHT_BPS + VOLATILITY_WEIGHT_BPS, BASIS_POINTS_MAX);
        
        // Test component calculations
        let yield_component = calculate_percentage(10000, YIELD_WEIGHT_BPS).unwrap();
        let balance_component = calculate_percentage(10000, BALANCE_WEIGHT_BPS).unwrap();
        let vol_component = calculate_percentage(10000, VOLATILITY_WEIGHT_BPS).unwrap();
        
        assert_eq!(yield_component, 4500);   // 45%
        assert_eq!(balance_component, 3500); // 35%
        assert_eq!(vol_component, 2000);     // 20%
        
        println!("Weighted formula tests passed");
    }
    
    #[test]
    fn test_average_volatility() {
        let volatilities = vec![2000, 4000, 6000, 8000];
        let average = calculate_average_volatility(&volatilities).unwrap();
        assert_eq!(average, 5000); // Should be 50%
        
        println!("Average volatility: {}", average);
    }
    
    #[test]
    fn test_batch_scoring() {
        let strategies = vec![
            StrategyPerformanceInput {
                yield_rate: 15000,
                balance: 5_000_000_000,
                volatility: 2000,
            },
            StrategyPerformanceInput {
                yield_rate: 8000,
                balance: 1_000_000_000,
                volatility: 5000,
            },
        ];
        
        let results = calculate_batch_performance_scores(&strategies).unwrap();
        assert_eq!(results.len(), 2);
        assert!(results[0].performance_score > results[1].performance_score);
        
        println!("Batch scoring completed successfully");
    }
}