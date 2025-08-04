use super::*;

/// Capital allocation structure
#[derive(Debug, Clone)]
pub struct CapitalAllocation {
    pub strategy_id: Pubkey,
    pub amount: u64,
    pub allocation_type: AllocationType,
}

/// Strategy data for allocation calculations
#[derive(Debug, Clone)]
pub struct StrategyAllocationData {
    pub strategy_id: Pubkey,
    pub performance_score: u64,
    pub current_balance: u64,
    pub volatility_score: u32,
    pub protocol_type: ProtocolType,
    pub percentile_rank: u8,
}

/// Risk limits and fee configuration
#[derive(Debug, Clone)]
pub struct RiskLimits {
    pub max_single_strategy_bps: u64,
    pub min_single_strategy_bps: u64,
    pub platform_fee_bps: u64,
    pub manager_fee_bps: u64,
    pub risk_tolerance_bps: u64,
    pub platform_treasury: Pubkey,
    pub manager_treasury: Pubkey,
}

impl Default for RiskLimits {
    fn default() -> Self {
        RiskLimits {
            max_single_strategy_bps: MAX_SINGLE_STRATEGY_BPS,
            min_single_strategy_bps: MIN_SINGLE_STRATEGY_BPS,
            platform_fee_bps: PLATFORM_FEE_BPS,
            manager_fee_bps: MANAGER_FEE_BPS,
            risk_tolerance_bps: RISK_TOLERANCE_BPS,
            platform_treasury: Pubkey::default(),
            manager_treasury: Pubkey::default(),
        }
    }
}

/// Calculate optimal capital allocation across top-performing strategies
pub fn calculate_optimal_allocation(
    available_capital: u64,
    top_strategies: &[StrategyAllocationData],
    risk_limits: &RiskLimits,
) -> Result<Vec<CapitalAllocation>> {
    require!(available_capital > 0, RebalancerError::InsufficientBalance);
    require!(!top_strategies.is_empty(), RebalancerError::InvalidInputParameters);
    
    let mut allocations = Vec::new();
    let mut remaining_capital = available_capital;
    
    // STEP 1: Calculate and deduct fees first
    let (platform_fee, manager_fee) = calculate_fees(available_capital, risk_limits)?;
    
    if platform_fee > 0 && risk_limits.platform_treasury != Pubkey::default() {
        allocations.push(CapitalAllocation {
            strategy_id: risk_limits.platform_treasury,
            amount: platform_fee,
            allocation_type: AllocationType::PlatformFee,
        });
        remaining_capital = remaining_capital.safe_sub(platform_fee)?;
    }
    
    if manager_fee > 0 && risk_limits.manager_treasury != Pubkey::default() {
        allocations.push(CapitalAllocation {
            strategy_id: risk_limits.manager_treasury,
            amount: manager_fee,
            allocation_type: AllocationType::ManagerIncentive,
        });
        remaining_capital = remaining_capital.safe_sub(manager_fee)?;
    }
    
    // STEP 2: Calculate performance-weighted allocations
    let strategy_allocations = calculate_performance_weighted_allocations(
        remaining_capital,
        top_strategies,
        risk_limits,
    )?;
    
    allocations.extend(strategy_allocations);
    
    Ok(allocations)
}

/// Calculate platform and manager fees
fn calculate_fees(
    available_capital: u64,
    risk_limits: &RiskLimits,
) -> Result<(u64, u64)> {
    let platform_fee = calculate_percentage(available_capital, risk_limits.platform_fee_bps)?;
    let manager_fee = calculate_percentage(available_capital, risk_limits.manager_fee_bps)?;
    
    Ok((platform_fee, manager_fee))
}

/// Calculate performance-weighted allocations with risk adjustments
fn calculate_performance_weighted_allocations(
    available_capital: u64,
    strategies: &[StrategyAllocationData],
    risk_limits: &RiskLimits,
) -> Result<Vec<CapitalAllocation>> {
    let mut allocations = Vec::new();
    let mut remaining_capital = available_capital;
    
    // Calculate total performance score for weighting
    let total_performance_score: u128 = strategies
        .iter()
        .map(|s| s.performance_score as u128)
        .sum();
    
    require!(total_performance_score > 0, RebalancerError::InvalidPerformanceScore);
    
    // Process strategies in order of performance
    for (index, strategy) in strategies.iter().enumerate() {
        if remaining_capital == 0 {
            break;
        }
        
        // Calculate base allocation based on performance score
        let base_allocation = safe_mul_div(
            remaining_capital,
            strategy.performance_score,
            total_performance_score as u64,
            Rounding::Down,
        )?;
        
        // Apply diversification limits
        let max_allocation = calculate_percentage(available_capital, risk_limits.max_single_strategy_bps)?;
        let min_allocation = calculate_percentage(available_capital, risk_limits.min_single_strategy_bps)?;
        
        let mut allocation_amount = base_allocation.min(max_allocation);
        
        // Skip if below minimum threshold
        if allocation_amount < min_allocation {
            continue;
        }
        
        // Apply protocol-specific minimum requirements
        let protocol_minimum = get_protocol_minimum_balance(&strategy.protocol_type)?;
        if allocation_amount < protocol_minimum {
            continue;
        }
        
        // Apply risk adjustment based on volatility
        let risk_adjustment = calculate_risk_adjustment(strategy.volatility_score, risk_limits)?;
        allocation_amount = safe_mul_div(
            allocation_amount,
            risk_adjustment as u64,
            BASIS_POINTS_MAX,
            Rounding::Down,
        )?;
        
        // Ensure we don't over-allocate
        allocation_amount = allocation_amount.min(remaining_capital);
        
        if allocation_amount > 0 {
            let allocation_type = determine_allocation_type(index, strategy.percentile_rank);
            
            allocations.push(CapitalAllocation {
                strategy_id: strategy.strategy_id,
                amount: allocation_amount,
                allocation_type,
            });
            
            remaining_capital = remaining_capital.safe_sub(allocation_amount)?;
        }
    }
    
    // Redistribute remaining dust to top performer
    if remaining_capital > 1_000_000 && !allocations.is_empty() { // 0.001 SOL threshold
        redistribute_dust_to_top_performer(&mut allocations, remaining_capital)?;
    }
    
    Ok(allocations)
}

/// Calculate risk adjustment multiplier based on volatility
pub fn calculate_risk_adjustment(
    volatility_score: u32,
    risk_limits: &RiskLimits,
) -> Result<u32> {
    // Lower volatility = higher allocation multiplier
    // Higher volatility = lower allocation multiplier
    let volatility_percentage = volatility_score.min(BASIS_POINTS_MAX as u32);
    let inverse_volatility = (BASIS_POINTS_MAX as u32).safe_sub(volatility_percentage)?;
    
    // Scale to risk multiplier range
    let risk_multiplier = MIN_RISK_MULTIPLIER.safe_add(
        safe_mul_div(
            inverse_volatility as u64,
            (MAX_RISK_MULTIPLIER - MIN_RISK_MULTIPLIER) as u64,
            BASIS_POINTS_MAX,
            Rounding::Down,
        )? as u32
    )?;
    
    // Apply portfolio risk tolerance
    let adjusted_multiplier = safe_mul_div(
        risk_multiplier as u64,
        risk_limits.risk_tolerance_bps,
        BASIS_POINTS_MAX,
        Rounding::Down,
    )? as u32;
    
    Ok(adjusted_multiplier.min(MAX_RISK_MULTIPLIER))
}

/// Get protocol-specific minimum balance requirements
fn get_protocol_minimum_balance(protocol_type: &ProtocolType) -> Result<u64> {
    match protocol_type {
        ProtocolType::StableLending { .. } => Ok(100_000_000),     // 0.1 SOL
        ProtocolType::YieldFarming { .. } => Ok(500_000_000),     // 0.5 SOL
        ProtocolType::LiquidStaking { .. } => Ok(1_000_000_000),  // 1 SOL
    }
}

/// Determine allocation type based on strategy ranking
fn determine_allocation_type(index: usize, percentile_rank: u8) -> AllocationType {
    match index {
        0..=2 => AllocationType::TopPerformer,       // Top 3 strategies
        _ if percentile_rank >= 75 => AllocationType::TopPerformer, // Top quartile
        _ => AllocationType::RiskDiversification,    // Others for diversification
    }
}

/// Redistribute remaining dust amount to top performer
fn redistribute_dust_to_top_performer(
    allocations: &mut [CapitalAllocation],
    dust_amount: u64,
) -> Result<()> {
    // Find first top performer allocation
    if let Some(top_allocation) = allocations.iter_mut()
        .find(|a| matches!(a.allocation_type, AllocationType::TopPerformer)) {
        top_allocation.amount = top_allocation.amount.safe_add(dust_amount)?;
    }
    
    Ok(())
}

/// Validate allocation constraints and totals
pub fn validate_allocations(
    allocations: &[CapitalAllocation],
    available_capital: u64,
) -> Result<()> {
    let mut total_allocated = 0u64;
    let mut strategy_ids = std::collections::HashSet::new();
    
    for allocation in allocations {
        // Check for duplicate strategies
        require!(
            strategy_ids.insert(allocation.strategy_id),
            RebalancerError::DuplicateStrategy
        );
        
        // Validate allocation amount
        require!(allocation.amount > 0, RebalancerError::InsufficientBalance);
        require!(
            allocation.amount < u64::MAX / 1000,
            RebalancerError::BalanceOverflow
        );
        
        total_allocated = total_allocated.safe_add(allocation.amount)?;
    }
    
    // Total should not exceed available capital
    require!(
        total_allocated <= available_capital,
        RebalancerError::AllocationTotalExceeded
    );
    
    Ok(())
}

/// Portfolio rebalancing plan structure
#[derive(Debug, Clone)]
pub struct RebalancingPlan {
    pub extraction_targets: Vec<Pubkey>,
    pub total_to_extract: u64,
    pub redistribution_plan: Vec<CapitalAllocation>,
    pub estimated_fees: u64,
    pub expected_improvement: u64,
}

/// Generate complete rebalancing plan
pub fn generate_rebalancing_plan(
    underperformers: &[StrategyAllocationData],
    top_performers: &[StrategyAllocationData],
    risk_limits: &RiskLimits,
) -> Result<RebalancingPlan> {
    require!(!underperformers.is_empty(), RebalancerError::InvalidInputParameters);
    require!(!top_performers.is_empty(), RebalancerError::InvalidInputParameters);
    
    // Calculate total extractable capital
    let total_to_extract = calculate_total_extractable_capital(underperformers)?;
    
    // Generate redistribution plan
    let redistribution_plan = calculate_optimal_allocation(
        total_to_extract,
        top_performers,
        risk_limits,
    )?;
    
    // Estimate total fees
    let estimated_fees = calculate_total_estimated_fees(total_to_extract, risk_limits)?;
    
    // Calculate expected improvement
    let expected_improvement = calculate_expected_improvement(top_performers)?;
    
    Ok(RebalancingPlan {
        extraction_targets: underperformers.iter().map(|s| s.strategy_id).collect(),
        total_to_extract,
        redistribution_plan,
        estimated_fees,
        expected_improvement,
    })
}

/// Calculate total extractable capital from underperformers
fn calculate_total_extractable_capital(
    underperformers: &[StrategyAllocationData],
) -> Result<u64> {
    underperformers
        .iter()
        .try_fold(0u64, |acc, strategy| {
            // Keep rent minimum for each strategy
            let extractable = strategy.current_balance.saturating_sub(10_000_000);
            acc.safe_add(extractable)
        })
}

/// Calculate total estimated fees for rebalancing
fn calculate_total_estimated_fees(
    capital_amount: u64,
    risk_limits: &RiskLimits,
) -> Result<u64> {
    let platform_fee = calculate_percentage(capital_amount, risk_limits.platform_fee_bps)?;
    let manager_fee = calculate_percentage(capital_amount, risk_limits.manager_fee_bps)?;
    let estimated_protocol_fees = calculate_percentage(capital_amount, 200)?; // 2% estimated
    
    platform_fee.safe_add(manager_fee)?.safe_add(estimated_protocol_fees)
}

/// Calculate expected performance improvement
pub fn calculate_expected_improvement(
    top_performers: &[StrategyAllocationData],
) -> Result<u64> {
    if top_performers.is_empty() {
        return Ok(0);
    }
    
    let average_top_score = top_performers
        .iter()
        .map(|s| s.performance_score)
        .sum::<u64>()
        .safe_div(top_performers.len() as u64)?;
    
    // Estimate 10-20% performance improvement from rebalancing
    calculate_percentage(average_top_score, 1500) // 15% improvement
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_strategies() -> Vec<StrategyAllocationData> {
        vec![
            StrategyAllocationData {
                strategy_id: Pubkey::new_unique(),
                performance_score: 8000,
                current_balance: 5_000_000_000,
                volatility_score: 2000,
                protocol_type: ProtocolType::StableLending {
                    pool_id: Pubkey::new_unique(),
                    utilization: 7500,
                    reserve_address: Pubkey::new_unique(),
                },
                percentile_rank: 90,
            },
            StrategyAllocationData {
                strategy_id: Pubkey::new_unique(),
                performance_score: 7000,
                current_balance: 3_000_000_000,
                volatility_score: 3000,
                protocol_type: ProtocolType::YieldFarming {
                    pair_id: Pubkey::new_unique(),
                    reward_multiplier: 3,
                    token_a_mint: Pubkey::new_unique(),
                    token_b_mint: Pubkey::new_unique(),
                    fee_tier: 300,
                },
                percentile_rank: 85,
            },
            StrategyAllocationData {
                strategy_id: Pubkey::new_unique(),
                performance_score: 6000,
                current_balance: 2_000_000_000,
                volatility_score: 4000,
                protocol_type: ProtocolType::LiquidStaking {
                    validator_id: Pubkey::new_unique(),
                    commission: 500,
                    stake_pool: Pubkey::new_unique(),
                    unstake_delay: 10,
                },
                percentile_rank: 80,
            },
        ]
    }

    #[test]
    fn test_optimal_allocation() {
        let strategies = create_test_strategies();
        let risk_limits = RiskLimits::default();
        let available_capital = 10_000_000_000u64; // 10 SOL
        
        let allocations = calculate_optimal_allocation(
            available_capital,
            &strategies,
            &risk_limits,
        ).unwrap();
        
        // Should have allocations for strategies plus fees
        assert!(!allocations.is_empty());
        
        // Validate total doesn't exceed available capital
        let total: u64 = allocations.iter().map(|a| a.amount).sum();
        assert!(total <= available_capital);
        
        println!("Total allocations: {} strategies, {} total amount", 
                 allocations.len(), total);
        
        // Check fee allocations exist (if treasury addresses were set)
        let has_platform_fee = allocations.iter()
            .any(|a| matches!(a.allocation_type, AllocationType::PlatformFee));
        let has_manager_fee = allocations.iter()
            .any(|a| matches!(a.allocation_type, AllocationType::ManagerIncentive));
        
        println!("Fee allocations - Platform: {}, Manager: {}", 
                 has_platform_fee, has_manager_fee);
    }
    
    #[test]
    fn test_risk_adjustment() {
        let risk_limits = RiskLimits::default();
        
        // Low volatility should get higher allocation
        let low_vol_adjustment = calculate_risk_adjustment(1000, &risk_limits).unwrap(); // 10%
        let high_vol_adjustment = calculate_risk_adjustment(8000, &risk_limits).unwrap(); // 80%
        
        assert!(low_vol_adjustment > high_vol_adjustment);
        assert!(low_vol_adjustment <= MAX_RISK_MULTIPLIER);
        assert!(high_vol_adjustment >= MIN_RISK_MULTIPLIER);
        
        println!("Risk adjustments - Low vol: {}, High vol: {}", 
                 low_vol_adjustment, high_vol_adjustment);
    }
    
    #[test]
    fn test_rebalancing_plan() {
        let top_performers = create_test_strategies();
        let underperformers = vec![
            StrategyAllocationData {
                strategy_id: Pubkey::new_unique(),
                performance_score: 2000,
                current_balance: 2_000_000_000,
                volatility_score: 8000,
                protocol_type: ProtocolType::StableLending {
                    pool_id: Pubkey::new_unique(),
                    utilization: 5000,
                    reserve_address: Pubkey::new_unique(),
                },
                percentile_rank: 15,
            }
        ];
        
        let risk_limits = RiskLimits::default();
        let plan = generate_rebalancing_plan(
            &underperformers,
            &top_performers,
            &risk_limits,
        ).unwrap();
        
        assert!(!plan.extraction_targets.is_empty());
        assert!(!plan.redistribution_plan.is_empty());
        assert!(plan.total_to_extract > 0);
        assert!(plan.estimated_fees > 0);
        
        println!("Rebalancing plan:");
        println!("  Extraction targets: {}", plan.extraction_targets.len());
        println!("  Total to extract: {}", plan.total_to_extract);
        println!("  Redistribution plans: {}", plan.redistribution_plan.len());
        println!("  Estimated fees: {}", plan.estimated_fees);
        println!("  Expected improvement: {}", plan.expected_improvement);
    }
    
    #[test]
    fn test_allocation_validation() {
        let allocations = vec![
            CapitalAllocation {
                strategy_id: Pubkey::new_unique(),
                amount: 1_000_000_000,
                allocation_type: AllocationType::TopPerformer,
            },
            CapitalAllocation {
                strategy_id: Pubkey::new_unique(),
                amount: 500_000_000,
                allocation_type: AllocationType::RiskDiversification,
            },
        ];
        
        // Should pass validation
        validate_allocations(&allocations, 2_000_000_000).unwrap();
        
        // Should fail if total exceeds available
        assert!(validate_allocations(&allocations, 1_000_000_000).is_err());
        
        println!("Allocation validation tests passed");
    }
    
    #[test]
    fn test_fee_calculations() {
        let capital = 10_000_000_000u64; // 10 SOL
        let risk_limits = RiskLimits::default();
        
        let (platform_fee, manager_fee) = calculate_fees(capital, &risk_limits).unwrap();
        
        // Platform fee: 0.5% = 0.05 SOL
        assert_eq!(platform_fee, 50_000_000);
        // Manager fee: 1.5% = 0.15 SOL
        assert_eq!(manager_fee, 150_000_000);
        
        println!("Fee calculations - Platform: {}, Manager: {}", 
                 platform_fee, manager_fee);
    }
}