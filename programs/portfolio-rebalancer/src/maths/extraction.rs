use super::*;

/// Capital extraction results for different protocol types
#[derive(Debug, Clone)]
pub struct ExtractionResult {
    pub extracted_amount: u64,
    pub extraction_type: ExtractionType,
    pub fees_paid: u64,
    pub slippage_impact: u64,
    pub remaining_balance: u64,
}

#[derive(Debug, Clone)]
pub enum ExtractionType {
    NoExtraction,
    LendingWithdrawal,
    LiquidityWithdrawal,
    StakingUnstake,
}

/// Extract capital from a strategy based on its protocol type
pub fn extract_capital_from_strategy(
    protocol_type: &ProtocolType,
    current_balance: u64,
    token_a_amount: u64,
    token_b_amount: u64,
    lp_tokens: u64,
    platform_controlled_lp: u64,
) -> Result<ExtractionResult> {
    match protocol_type {
        ProtocolType::StableLending { .. } => {
            extract_from_lending(current_balance)
        },
        ProtocolType::YieldFarming { .. } => {
            extract_from_yield_farming(
                current_balance,
                token_a_amount,
                token_b_amount,
                lp_tokens,
                platform_controlled_lp,
            )
        },
        ProtocolType::LiquidStaking { commission, .. } => {
            extract_from_staking(current_balance, *commission)
        },
    }
}

/// STABLE LENDING EXTRACTION (Simple Balance Withdrawal)
pub fn extract_from_lending(current_balance: u64) -> Result<ExtractionResult> {
    // Calculate withdrawal amount (keep rent reserve)
    let extraction_amount = if current_balance > RENT_RESERVE_LAMPORTS {
        current_balance.safe_sub(RENT_RESERVE_LAMPORTS)?
    } else {
        0u64
    };
    
    // Check minimum extraction threshold
    if extraction_amount < MIN_EXTRACTION_LAMPORTS {
        return Ok(ExtractionResult {
            extracted_amount: 0,
            extraction_type: ExtractionType::NoExtraction,
            fees_paid: 0,
            slippage_impact: 0,
            remaining_balance: current_balance,
        });
    }
    
    let remaining_balance = current_balance.safe_sub(extraction_amount)?;
    
    Ok(ExtractionResult {
        extracted_amount: extraction_amount,
        extraction_type: ExtractionType::LendingWithdrawal,
        fees_paid: 0, // No fees for simple withdrawal
        slippage_impact: 0, // No slippage for lending withdrawal
        remaining_balance,
    })
}

pub fn extract_from_yield_farming(
    current_balance: u64,
    token_a_amount: u64,
    token_b_amount: u64,
    lp_tokens: u64,
    platform_controlled_lp: u64,
) -> Result<ExtractionResult> {
    require!(lp_tokens > 0, RebalancerError::InsufficientBalance);
    require!(platform_controlled_lp > 0, RebalancerError::InsufficientBalance);
    require!(platform_controlled_lp <= lp_tokens, RebalancerError::CalculationOutOfBounds);
    
    // CONSTANT PRODUCT AMM MATHS (x * y = k)
    let withdrawal_percentage = calculate_lp_withdrawal_percentage(
        platform_controlled_lp,
        lp_tokens,
    )?;
    
    // Calculate proportional withdrawal amounts
    let token_a_withdrawal = calculate_proportional_withdrawal(
        token_a_amount,
        withdrawal_percentage,
    )?;
    
    let token_b_withdrawal = calculate_proportional_withdrawal(
        token_b_amount,
        withdrawal_percentage,
    )?;
    
    // Apply slippage protection
    let (token_a_after_slippage, slippage_a) = apply_slippage_protection(
        token_a_withdrawal,
        SLIPPAGE_TOLERANCE_BPS,
    )?;
    
    let (token_b_after_slippage, slippage_b) = apply_slippage_protection(
        token_b_withdrawal,
        SLIPPAGE_TOLERANCE_BPS,
    )?;
    
    let total_slippage = slippage_a.safe_add(slippage_b)?;
    
    // Calculate protocol fees
    let total_before_fees = token_a_after_slippage.safe_add(token_b_after_slippage)?;
    let protocol_fees = calculate_percentage(total_before_fees, PROTOCOL_FEE_BPS)?;
    
    // Final extraction amount
    let extracted_amount = total_before_fees.safe_sub(protocol_fees)?;
    
    // Check minimum extraction threshold
    if extracted_amount < MIN_EXTRACTION_LAMPORTS {
        return Ok(ExtractionResult {
            extracted_amount: 0,
            extraction_type: ExtractionType::NoExtraction,
            fees_paid: 0,
            slippage_impact: 0,
            remaining_balance: current_balance,
        });
    }
    
    let remaining_balance = current_balance.safe_sub(extracted_amount)?;
    
    Ok(ExtractionResult {
        extracted_amount,
        extraction_type: ExtractionType::LiquidityWithdrawal,
        fees_paid: protocol_fees,
        slippage_impact: total_slippage,
        remaining_balance,
    })
}

/// Calculate LP token withdrawal percentage
fn calculate_lp_withdrawal_percentage(
    platform_lp_tokens: u64,
    total_lp_tokens: u64,
) -> Result<u64> {
    require!(total_lp_tokens > 0, RebalancerError::DivisionByZero);
    
    // Calculate percentage in basis points
    safe_mul_div(
        platform_lp_tokens,
        BASIS_POINTS_MAX,
        total_lp_tokens,
        Rounding::Down,
    )
}

/// Calculate proportional withdrawal from token reserves
fn calculate_proportional_withdrawal(
    token_amount: u64,
    withdrawal_percentage_bps: u64,
) -> Result<u64> {
    calculate_percentage(token_amount, withdrawal_percentage_bps)
}

/// Apply slippage protection to withdrawal amount
fn apply_slippage_protection(
    amount: u64,
    slippage_tolerance_bps: u64,
) -> Result<(u64, u64)> {
    let slippage_amount = calculate_percentage(amount, slippage_tolerance_bps)?;
    let amount_after_slippage = amount.safe_sub(slippage_amount)?;
    Ok((amount_after_slippage, slippage_amount))
}

/// LIQUID STAKING EXTRACTION (Unstaking with Epoch Delays)
pub fn extract_from_staking(
    current_balance: u64,
    validator_commission_bps: u16,
) -> Result<ExtractionResult> {
    let staked_amount = current_balance;
    
    // Check minimum extraction threshold
    if staked_amount < MIN_EXTRACTION_LAMPORTS {
        return Ok(ExtractionResult {
            extracted_amount: 0,
            extraction_type: ExtractionType::NoExtraction,
            fees_paid: 0,
            slippage_impact: 0,
            remaining_balance: current_balance,
        });
    }
    
    // IMMEDIATE WITHDRAWAL WITH PENALTY
    let penalty_amount = calculate_percentage(
        staked_amount,
        IMMEDIATE_UNSTAKE_PENALTY_BPS,
    )?;
    
    let amount_after_penalty = staked_amount.safe_sub(penalty_amount)?;
    
    // VALIDATOR COMMISSION CALCULATION
    let commission_fee = calculate_percentage(
        amount_after_penalty,
        validator_commission_bps as u64,
    )?;
    
    let final_amount = amount_after_penalty.safe_sub(commission_fee)?;
    let total_fees = penalty_amount.safe_add(commission_fee)?;
    
    Ok(ExtractionResult {
        extracted_amount: final_amount,
        extraction_type: ExtractionType::StakingUnstake,
        fees_paid: total_fees,
        slippage_impact: 0, // No slippage for staking
        remaining_balance: 0, // Full unstake
    })
}

/// Calculate impermanent loss for LP positions
pub fn calculate_impermanent_loss(
    initial_token_a_amount: u64,
    initial_token_b_amount: u64,
    current_token_a_amount: u64,
    current_token_b_amount: u64,
    initial_price_a: u64,
    initial_price_b: u64,
    current_price_a: u64,
    current_price_b: u64,
) -> Result<i64> {
    // Calculate initial and current ratios
    let initial_ratio = if initial_price_b > 0 {
        safe_mul_div(initial_price_a, PRICE_PRECISION, initial_price_b, Rounding::Down)?
    } else {
        PRICE_PRECISION
    };
    
    let current_ratio = if current_price_b > 0 {
        safe_mul_div(current_price_a, PRICE_PRECISION, current_price_b, Rounding::Down)?
    } else {
        PRICE_PRECISION
    };
    
    // Calculate value if held vs LP value
    let initial_total_value = initial_token_a_amount
        .safe_mul(initial_price_a)?
        .safe_add(initial_token_b_amount.safe_mul(initial_price_b)?)?;
    
    let current_hold_value = initial_token_a_amount
        .safe_mul(current_price_a)?
        .safe_add(initial_token_b_amount.safe_mul(current_price_b)?)?;
    
    let current_lp_value = current_token_a_amount
        .safe_mul(current_price_a)?
        .safe_add(current_token_b_amount.safe_mul(current_price_b)?)?;
    
    // Calculate IL as percentage
    if current_hold_value > 0 {
        let value_diff = if current_lp_value > current_hold_value {
            0i64 // No IL, actually gained
        } else {
            let loss = current_hold_value.safe_sub(current_lp_value)?;
            safe_mul_div(loss, 10000, current_hold_value, Rounding::Up)? as i64
        };
        
        Ok(value_diff)
    } else {
        Ok(0)
    }
}

/// Batch extraction calculation for multiple strategies
pub struct BatchExtractionInput {
    pub strategy_id: Pubkey,
    pub protocol_type: ProtocolType,
    pub current_balance: u64,
    pub token_a_amount: u64,
    pub token_b_amount: u64,
    pub lp_tokens: u64,
    pub platform_controlled_lp: u64,
}

pub struct BatchExtractionResult {
    pub strategy_id: Pubkey,
    pub extraction_result: ExtractionResult,
}

/// Calculate extraction amounts for multiple strategies
pub fn calculate_batch_extractions(
    extractions: &[BatchExtractionInput],
) -> Result<Vec<BatchExtractionResult>> {
    let mut results = Vec::with_capacity(extractions.len());
    
    for extraction in extractions {
        let extraction_result = extract_capital_from_strategy(
            &extraction.protocol_type,
            extraction.current_balance,
            extraction.token_a_amount,
            extraction.token_b_amount,
            extraction.lp_tokens,
            extraction.platform_controlled_lp,
        )?;
        
        results.push(BatchExtractionResult {
            strategy_id: extraction.strategy_id,
            extraction_result,
        });
    }
    
    Ok(results)
}

/// Validate extraction feasibility
pub fn validate_extraction_feasibility(
    protocol_type: &ProtocolType,
    current_balance: u64,
    lp_tokens: u64,
    platform_controlled_lp: u64,
) -> Result<()> {
    // General validations
    require!(current_balance > 0, RebalancerError::InsufficientBalance);
    
    match protocol_type {
        ProtocolType::StableLending { .. } => {
            // Lending requires sufficient balance above rent
            require!(
                current_balance > RENT_RESERVE_LAMPORTS,
                RebalancerError::InsufficientBalance
            );
        },
        ProtocolType::YieldFarming { .. } => {
            // Yield farming requires LP tokens
            require!(lp_tokens > 0, RebalancerError::InsufficientBalance);
            require!(platform_controlled_lp > 0, RebalancerError::InsufficientBalance);
            require!(
                platform_controlled_lp <= lp_tokens,
                RebalancerError::CalculationOutOfBounds
            );
        },
        ProtocolType::LiquidStaking { unstake_delay, .. } => {
            // Staking requires balance and reasonable unstake delay
            require!(*unstake_delay <= 50, RebalancerError::InvalidUnstakeDelay);
        },
    }
    
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lending_extraction() {
        // Test successful extraction
        let result = extract_from_lending(1_000_000_000).unwrap(); // 1 SOL
        assert_eq!(result.extracted_amount, 990_000_000); // 0.99 SOL after rent reserve
        assert_eq!(result.remaining_balance, 10_000_000); // 0.01 SOL rent
        assert!(matches!(result.extraction_type, ExtractionType::LendingWithdrawal));
        
        // Test insufficient balance
        let result = extract_from_lending(30_000_000).unwrap(); // 0.03 SOL
        assert_eq!(result.extracted_amount, 0); // Below minimum threshold
        assert!(matches!(result.extraction_type, ExtractionType::NoExtraction));
        
        println!("Lending extraction tests passed");
    }
    
    #[test]
    fn test_yield_farming_extraction() {
        let result = extract_from_yield_farming(
            2_000_000_000, // 2 SOL current balance
            1_000_000_000, // 1 SOL token A
            1_000_000_000, // 1 SOL token B
            1000, // 1000 LP tokens total
            500, // 500 platform controlled (50%)
        ).unwrap();
        
        // Should extract approximately 50% minus fees and slippage
        assert!(result.extracted_amount > 900_000_000); // Should be close to 0.9 SOL
        assert!(result.extracted_amount < 1_000_000_000); // But less than 1 SOL due to fees
        assert!(result.fees_paid > 0);
        assert!(result.slippage_impact > 0);
        assert!(matches!(result.extraction_type, ExtractionType::LiquidityWithdrawal));
        
        println!("Yield farming extraction: {} extracted, {} fees, {} slippage", 
                 result.extracted_amount, result.fees_paid, result.slippage_impact);
    }
    
    #[test]
    fn test_staking_extraction() {
        let result = extract_from_staking(
            5_000_000_000, // 5 SOL staked
            500, // 5% validator commission
        ).unwrap();
        
        // Should have penalty (2%) and commission (5% of remaining)
        let expected_penalty = 5_000_000_000 * 200 / 10000; // 2% penalty
        let after_penalty = 5_000_000_000 - expected_penalty;
        let expected_commission = after_penalty * 500 / 10000; // 5% commission
        let expected_final = after_penalty - expected_commission;
        
        assert_eq!(result.extracted_amount, expected_final);
        assert_eq!(result.fees_paid, expected_penalty + expected_commission);
        assert_eq!(result.remaining_balance, 0); // Full unstake
        assert!(matches!(result.extraction_type, ExtractionType::StakingUnstake));
        
        println!("Staking extraction: {} extracted, {} total fees", 
                 result.extracted_amount, result.fees_paid);
    }
    
    #[test]
    fn test_lp_withdrawal_percentage() {
        // Test 50% withdrawal
        let percentage = calculate_lp_withdrawal_percentage(500, 1000).unwrap();
        assert_eq!(percentage, 5000); // 50% in basis points
        
        // Test 25% withdrawal
        let percentage = calculate_lp_withdrawal_percentage(250, 1000).unwrap();
        assert_eq!(percentage, 2500); // 25% in basis points
        
        println!("LP withdrawal percentage tests passed");
    }
    
    #[test]
    fn test_slippage_protection() {
        let (amount_after_slippage, slippage) = apply_slippage_protection(
            1_000_000_000, // 1 SOL
            50, // 0.5% slippage
        ).unwrap();
        
        assert_eq!(slippage, 5_000_000); // 0.005 SOL slippage
        assert_eq!(amount_after_slippage, 995_000_000); // 0.995 SOL after slippage
        
        println!("Slippage protection tests passed");
    }
    
    #[test]
    fn test_impermanent_loss_calculation() {
        let il = calculate_impermanent_loss(
            1_000_000_000, // 1 SOL initial token A
            1_000_000_000, // 1 SOL initial token B
            800_000_000,   // 0.8 SOL current token A
            1_200_000_000, // 1.2 SOL current token B
            1_000_000,     // Initial price A: $1
            1_000_000,     // Initial price B: $1
            1_200_000,     // Current price A: $1.2
            1_000_000,     // Current price B: $1
        ).unwrap();
        
        // Should show some impermanent loss due to price divergence
        assert!(il >= 0); // IL should be positive (loss)
        
        println!("Impermanent loss: {}bps", il);
    }
    
    #[test]
    fn test_extraction_validation() {
        // Valid lending extraction
        let lending_protocol = ProtocolType::StableLending {
            pool_id: Pubkey::new_unique(),
            utilization: 7500,
            reserve_address: Pubkey::new_unique(),
        };
        
        validate_extraction_feasibility(
            &lending_protocol,
            100_000_000, // 0.1 SOL
            0, 0
        ).unwrap();
        
        // Invalid yield farming (no LP tokens)
        let farming_protocol = ProtocolType::YieldFarming {
            pair_id: Pubkey::new_unique(),
            reward_multiplier: 3,
            token_a_mint: Pubkey::new_unique(),
            token_b_mint: Pubkey::new_unique(),
            fee_tier: 300,
        };
        
        assert!(validate_extraction_feasibility(
            &farming_protocol,
            100_000_000,
            0, // No LP tokens
            0
        ).is_err());
        
        println!("Extraction validation tests passed");
    }
}