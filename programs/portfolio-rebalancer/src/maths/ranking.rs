use super::*;

/// Ranking and percentile calculation utilities
#[derive(Debug, Clone)]
pub struct StrategyRankingData {
    pub strategy_id: Pubkey,
    pub performance_score: u64,
    pub current_balance: u64,
    pub volatility_score: u32,
    pub percentile_rank: u8,
}

impl StrategyRankingData {
    pub fn new(
        strategy_id: Pubkey,
        performance_score: u64,
        current_balance: u64,
        volatility_score: u32,
    ) -> Self {
        Self {
            strategy_id,
            performance_score,
            current_balance,
            volatility_score,
            percentile_rank: 0, // Will be calculated
        }
    }
}

/// Calculate percentile rankings for all strategies and identify underperformers
pub fn calculate_percentile_rankings(
    strategies: &mut [StrategyRankingData],
    rebalance_threshold: u8,
) -> Result<Vec<Pubkey>> {
    require!(!strategies.is_empty(), RebalancerError::InvalidInputParameters);
    
    // Sort strategies by performance score (descending - highest first)
    sort_strategies_by_performance(strategies)?;
    
    // Assign percentile ranks
    assign_percentile_ranks(strategies)?;
    
    // Identify underperformers based on threshold
    let underperformers = identify_underperformers(strategies, rebalance_threshold)?;
    
    Ok(underperformers)
}

/// Sort strategies by performance score with comprehensive tie-breaking
fn sort_strategies_by_performance(strategies: &mut [StrategyRankingData]) -> Result<()> {
    strategies.sort_by(|a, b| {
        // Primary: Performance score (descending - highest first)
        b.performance_score.cmp(&a.performance_score)
            // Tiebreaker 1: Higher balance wins
            .then(b.current_balance.cmp(&a.current_balance))
            // Tiebreaker 2: Lower volatility wins (more stable)
            .then(a.volatility_score.cmp(&b.volatility_score))
            // Tiebreaker 3: Strategy ID for deterministic results
            .then(a.strategy_id.cmp(&b.strategy_id))
    });
    
    Ok(())
}

/// Assign percentile ranks to sorted strategies
fn assign_percentile_ranks(strategies: &mut [StrategyRankingData]) -> Result<()> {
    let total_strategies = strategies.len();
    
    for (index, strategy) in strategies.iter_mut().enumerate() {
        strategy.percentile_rank = if total_strategies == 1 {
            50u8 // Single strategy gets median rank
        } else {
            // Percentile formula: ((total - 1 - index) / (total - 1)) * 100
            // where index 0 = highest score (100th percentile)
            let rank_from_bottom = total_strategies.safe_sub(1)?.safe_sub(index)?;
            let total_minus_one = total_strategies.safe_sub(1)?;
            
            let percentile = rank_from_bottom
                .safe_mul(100)?
                .safe_div(total_minus_one)?;
            
            percentile as u8
        };
    }
    
    Ok(())
}

/// Identify strategies that fall below the rebalance threshold
fn identify_underperformers(
    strategies: &[StrategyRankingData],
    rebalance_threshold: u8,
) -> Result<Vec<Pubkey>> {
    let total_strategies = strategies.len();
    let mut underperformers = Vec::new();
    
    // Calculate how many strategies should be rebalanced
    let threshold_count = if total_strategies <= 4 {
        // For small portfolios, only rebalance if rank is bottom 25%
        if rebalance_threshold >= 25 {
            1 // At most 1 strategy for very small portfolios
        } else {
            0 // No rebalancing for very small thresholds
        }
    } else {
        // For larger portfolios, use configured threshold percentage
        let calculated_count = total_strategies
            .safe_mul(rebalance_threshold as usize)?
            .safe_div(100)?;
        calculated_count.max(1) // At least 1 strategy if threshold > 0
    };
    
    // Identify strategies in bottom threshold percentage
    let start_index = total_strategies.safe_sub(threshold_count)?;
    
    for strategy in &strategies[start_index..] {
        // Additional validation: ensure strategy has meaningful balance
        if strategy.current_balance >= 50_000_000 { // 0.05 SOL minimum
            underperformers.push(strategy.strategy_id);
        }
    }
    
    Ok(underperformers)
}

/// Calculate dynamic rebalancing threshold based on portfolio volatility
pub fn calculate_dynamic_threshold(
    strategies: &[StrategyRankingData],
) -> Result<u8> {
    require!(!strategies.is_empty(), RebalancerError::InvalidInputParameters);
    
    // Calculate average volatility across all strategies
    let volatility_scores: Vec<u32> = strategies
        .iter()
        .map(|s| s.volatility_score)
        .collect();
    
    let average_volatility = calculate_average_volatility(&volatility_scores)?;
    
    // Dynamic threshold formula: Base(15%) + (AvgVolatility/100 * 20%)
    // Range: 10% minimum, 40% maximum
    const BASE_THRESHOLD: u8 = 15;
    const VOLATILITY_MULTIPLIER: u32 = 20;
    const MIN_THRESHOLD: u8 = 10;
    const MAX_THRESHOLD: u8 = 40;
    
    let volatility_adjustment = average_volatility
        .safe_mul(VOLATILITY_MULTIPLIER)?
        .safe_div(100)?; // Convert volatility percentage to adjustment
    
    let dynamic_threshold = (BASE_THRESHOLD as u32)
        .safe_add(volatility_adjustment)?;
    
    // Clamp to valid range
    let clamped_threshold = dynamic_threshold
        .max(MIN_THRESHOLD as u32)
        .min(MAX_THRESHOLD as u32);
    
    Ok(clamped_threshold as u8)
}

/// Calculate average volatility across strategies
fn calculate_average_volatility(volatility_scores: &[u32]) -> Result<u32> {
    require!(!volatility_scores.is_empty(), RebalancerError::InvalidInputParameters);
    
    let sum: u64 = volatility_scores
        .iter()
        .map(|&score| score as u64)
        .try_fold(0u64, |acc, score| acc.safe_add(score))?;
    
    let average = sum.safe_div(volatility_scores.len() as u64)?;
    
    u32::try_from(average).map_err(|_| RebalancerError::MathematicalOverflow.into())
}

/// Determine if a strategy should be rebalanced based on its rank and balance
pub fn should_rebalance_strategy(
    strategy: &StrategyRankingData,
    portfolio_threshold: u8,
) -> bool {
    // Strategy qualifies for rebalancing if:
    // 1. It's in the bottom percentile based on portfolio threshold
    // 2. It has sufficient balance to make rebalancing worthwhile
    // 3. Performance justifies the rebalancing cost
    
    if strategy.current_balance < 50_000_000 { // 0.05 SOL minimum threshold
        return false;
    }
    
    // Check if strategy is in bottom percentile
    strategy.percentile_rank < portfolio_threshold
}

/// Ranking statistics for portfolio analysis
#[derive(Debug)]
pub struct RankingStatistics {
    pub total_strategies: usize,
    pub top_performer_score: u64,
    pub bottom_performer_score: u64,
    pub average_score: u64,
    pub median_score: u64,
    pub score_spread: u64,
    pub strategies_to_rebalance: usize,
}

/// Calculate comprehensive ranking statistics
pub fn calculate_ranking_statistics(
    strategies: &[StrategyRankingData],
    rebalance_threshold: u8,
) -> Result<RankingStatistics> {
    require!(!strategies.is_empty(), RebalancerError::InvalidInputParameters);
    
    let total_strategies = strategies.len();
    
    // Scores are already sorted (highest first)
    let top_performer_score = strategies[0].performance_score;
    let bottom_performer_score = strategies[total_strategies - 1].performance_score;
    
    // Calculate average score
    let total_score: u64 = strategies
        .iter()
        .map(|s| s.performance_score)
        .try_fold(0u64, |acc, score| acc.safe_add(score))?;
    
    let average_score = total_score.safe_div(total_strategies as u64)?;
    
    // Calculate median score
    let median_score = if total_strategies % 2 == 0 {
        let mid1 = strategies[total_strategies / 2 - 1].performance_score;
        let mid2 = strategies[total_strategies / 2].performance_score;
        mid1.safe_add(mid2)?.safe_div(2)?
    } else {
        strategies[total_strategies / 2].performance_score
    };
    
    // Calculate score spread (range)
    let score_spread = top_performer_score.safe_sub(bottom_performer_score)?;
    
    // Count strategies that would be rebalanced
    let strategies_to_rebalance = strategies
        .iter()
        .filter(|s| should_rebalance_strategy(s, rebalance_threshold))
        .count();
    
    Ok(RankingStatistics {
        total_strategies,
        top_performer_score,
        bottom_performer_score,
        average_score,
        median_score,
        score_spread,
        strategies_to_rebalance,
    })
}

/// Validate ranking consistency and detect anomalies
pub fn validate_ranking_consistency(strategies: &[StrategyRankingData]) -> Result<()> {
    if strategies.is_empty() {
        return Ok(());
    }
    
    // Verify strategies are properly sorted
    for i in 1..strategies.len() {
        let prev = &strategies[i - 1];
        let curr = &strategies[i];
        
        // Performance score should be non-increasing
        require!(
            prev.performance_score >= curr.performance_score,
            RebalancerError::InvalidInputParameters
        );
        
        // Percentile ranks should be non-increasing
        require!(
            prev.percentile_rank >= curr.percentile_rank,
            RebalancerError::InvalidInputParameters
        );
    }
    
    // Verify percentile ranks are in valid range
    for strategy in strategies {
        require!(
            strategy.percentile_rank <= 100,
            RebalancerError::CalculationOutOfBounds
        );
    }
    
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_strategies() -> Vec<StrategyRankingData> {
        vec![
            StrategyRankingData::new(
                Pubkey::new_unique(),
                8000, // High score
                5_000_000_000, // 5 SOL
                2000, // Low volatility
            ),
            StrategyRankingData::new(
                Pubkey::new_unique(),
                6000, // Medium score
                2_000_000_000, // 2 SOL
                4000, // Medium volatility
            ),
            StrategyRankingData::new(
                Pubkey::new_unique(),
                4000, // Low score
                1_000_000_000, // 1 SOL
                6000, // High volatility
            ),
            StrategyRankingData::new(
                Pubkey::new_unique(),
                2000, // Lowest score
                500_000_000, // 0.5 SOL
                8000, // Very high volatility
            ),
        ]
    }

    #[test]
    fn test_percentile_ranking() {
        let mut strategies = create_test_strategies();
        let underperformers = calculate_percentile_rankings(&mut strategies, 25).unwrap();
        
        // Verify ranking order (highest score = highest percentile)
        assert!(strategies[0].percentile_rank > strategies[1].percentile_rank);
        assert!(strategies[1].percentile_rank > strategies[2].percentile_rank);
        assert!(strategies[2].percentile_rank > strategies[3].percentile_rank);
        
        // With 25% threshold, bottom 1 strategy should be identified
        assert_eq!(underperformers.len(), 1);
        assert_eq!(underperformers[0], strategies[3].strategy_id);
        
        println!("Percentile ranking test passed");
    }
    
    #[test]
    fn test_sorting_with_ties() {
        let mut strategies = vec![
            StrategyRankingData::new(
                Pubkey::new_unique(),
                5000, // Same score
                2_000_000_000, // Higher balance
                3000,
            ),
            StrategyRankingData::new(
                Pubkey::new_unique(),
                5000, // Same score
                1_000_000_000, // Lower balance
                3000,
            ),
        ];
        
        calculate_percentile_rankings(&mut strategies, 50).unwrap();
        
        // Higher balance should win the tiebreaker
        assert!(strategies[0].percentile_rank > strategies[1].percentile_rank);
        assert_eq!(strategies[0].current_balance, 2_000_000_000);
        
        println!("Tie-breaking test passed");
    }
    
    #[test]
    fn test_dynamic_threshold() {
        let strategies = vec![
            StrategyRankingData::new(Pubkey::new_unique(), 8000, 1_000_000_000, 2000), // 20% vol
            StrategyRankingData::new(Pubkey::new_unique(), 6000, 1_000_000_000, 5000), // 50% vol
            StrategyRankingData::new(Pubkey::new_unique(), 4000, 1_000_000_000, 8000), // 80% vol
        ];
        
        let dynamic_threshold = calculate_dynamic_threshold(&strategies).unwrap();
        
        // Average volatility: (20 + 50 + 80) / 3 = 50%
        // Dynamic threshold: 15 + (50/100 * 20) = 15 + 10 = 25%
        assert_eq!(dynamic_threshold, 25);
        
        println!("Dynamic threshold test passed: {}", dynamic_threshold);
    }
    
    #[test]
    fn test_edge_cases() {
        // Single strategy
        let mut single_strategy = vec![
            StrategyRankingData::new(Pubkey::new_unique(), 5000, 1_000_000_000, 3000)
        ];
        
        let underperformers = calculate_percentile_rankings(&mut single_strategy, 25).unwrap();
        assert_eq!(single_strategy[0].percentile_rank, 50); // Median rank
        assert_eq!(underperformers.len(), 0); // No rebalancing for single strategy
        
        // Very small balances should not be rebalanced
        let mut small_balance_strategies = vec![
            StrategyRankingData::new(Pubkey::new_unique(), 8000, 1_000_000_000, 2000),
            StrategyRankingData::new(Pubkey::new_unique(), 2000, 10_000_000, 8000), // 0.01 SOL
        ];
        
        let underperformers = calculate_percentile_rankings(&mut small_balance_strategies, 50).unwrap();
        assert_eq!(underperformers.len(), 0); // Small balance filtered out
        
        println!("Edge cases test passed");
    }
    
    #[test]
    fn test_ranking_statistics() {
        let mut strategies = create_test_strategies();
        calculate_percentile_rankings(&mut strategies, 25).unwrap();
        
        let stats = calculate_ranking_statistics(&strategies, 25).unwrap();
        
        assert_eq!(stats.total_strategies, 4);
        assert_eq!(stats.top_performer_score, 8000);
        assert_eq!(stats.bottom_performer_score, 2000);
        assert_eq!(stats.score_spread, 6000);
        assert!(stats.strategies_to_rebalance > 0);
        
        println!("Statistics: {:?}", stats);
    }
    
    #[test]
    fn test_validation() {
        let mut strategies = create_test_strategies();
        calculate_percentile_rankings(&mut strategies, 25).unwrap();
        
        // Should pass validation
        validate_ranking_consistency(&strategies).unwrap();
        
        // Manually corrupt ranking to test validation failure
        strategies[0].percentile_rank = 10; // Should be higher than subsequent ranks
        assert!(validate_ranking_consistency(&strategies).is_err());
        
        println!("Validation test passed");
    }
}