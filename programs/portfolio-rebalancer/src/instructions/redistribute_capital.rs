use super::*;

#[event_cpi]
#[derive(Accounts)]
pub struct RedistributeCapital<'info> {
    #[account(
        mut,
        seeds = [b"portfolio", portfolio.manager.as_ref()],
        bump = portfolio.bump,
        has_one = manager @ RebalancerError::UnauthorizedManager
    )]
    pub portfolio: Account<'info, Portfolio>,
    
    #[account(
        mut,
        seeds = [b"strategy", portfolio.key().as_ref(), strategy.strategy_id.as_ref()],
        bump = strategy.bump
    )]
    pub strategy: Account<'info, Strategy>,
    
    #[account(
        mut,
        seeds = [b"position", strategy.key().as_ref()],
        bump = position.bump
    )]
    pub position: Account<'info, CapitalPosition>,
    
    /// Treasury token account (source of redistribution)
    #[account(
        mut,
        constraint = treasury_token_account.mint == token_mint.key() @ RebalancerError::InvalidTokenMint,
        constraint = treasury_token_account.owner == treasury_authority.key() @ RebalancerError::InvalidTokenOwner
    )]
    pub treasury_token_account: Account<'info, TokenAccount>,
    
    /// Strategy's token account (destination)
    #[account(
        mut,
        constraint = strategy_token_account.mint == token_mint.key() @ RebalancerError::InvalidTokenMint,
        constraint = strategy_token_account.owner == strategy_authority.key() @ RebalancerError::InvalidTokenOwner
    )]
    pub strategy_token_account: Account<'info, TokenAccount>,
    
    /// Token mint being redistributed
    pub token_mint: Account<'info, Mint>,
    
    /// Treasury authority PDA (source of tokens)
    /// CHECK: PDA validation
    #[account(
        seeds = [b"treasury", portfolio.key().as_ref()],
        bump
    )]
    pub treasury_authority: UncheckedAccount<'info>,
    
    /// Strategy authority PDA (receives tokens)
    /// CHECK: PDA validation
    #[account(
        seeds = [b"strategy_authority", strategy.key().as_ref()],
        bump
    )]
    pub strategy_authority: UncheckedAccount<'info>,
    
    #[account(mut)]
    pub manager: Signer<'info>,
    
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

pub fn handler(
    ctx: Context<RedistributeCapital>,
    allocation_amount: u64,
    allocation_type: AllocationType,
) -> Result<()> {
    let portfolio = &mut ctx.accounts.portfolio;
    let strategy = &mut ctx.accounts.strategy;
    let position = &mut ctx.accounts.position;
    let current_time = Clock::get()?.unix_timestamp;
    
    require!(!portfolio.emergency_pause, RebalancerError::EmergencyPaused);
    require!(allocation_amount > 0, RebalancerError::InsufficientBalance);
    require!(strategy.status == StrategyStatus::Active, RebalancerError::StrategyNotActive);
    
    require!(
        ctx.accounts.treasury_token_account.amount >= allocation_amount,
        RebalancerError::InsufficientBalance
    );
    
    let protocol_minimum = get_protocol_minimum_balance(&strategy.protocol_type)?;
    require!(allocation_amount >= protocol_minimum, RebalancerError::InsufficientBalance);
    
    let (final_allocation, deposit_fees) = simulate_protocol_deposit(
        &strategy.protocol_type,
        allocation_amount,
    )?;
    
    let portfolio_key = portfolio.key();
    let treasury_seeds = &[
        b"treasury",
        portfolio_key.as_ref(),
        &[ctx.bumps.treasury_authority]
    ];
    let signer_seeds = &[&treasury_seeds[..]];
    
    let transfer_ctx = CpiContext::new_with_signer(
        ctx.accounts.token_program.to_account_info(),
        Transfer {
            from: ctx.accounts.treasury_token_account.to_account_info(),
            to: ctx.accounts.strategy_token_account.to_account_info(),
            authority: ctx.accounts.treasury_authority.to_account_info(),
        },
        signer_seeds,
    );
    
    // Execute the real token transfer
    token::transfer(transfer_ctx, allocation_amount)?;
    
    // UPDATE STRATEGY STATE
    strategy.current_balance = strategy.current_balance
        .checked_add(final_allocation)
        .ok_or(RebalancerError::BalanceOverflow)?;
    
    strategy.total_deposits = strategy.total_deposits
        .checked_add(final_allocation)
        .ok_or(RebalancerError::BalanceOverflow)?;
    
    update_position_after_allocation(position, &strategy.protocol_type, final_allocation, deposit_fees, current_time)?;
    
    portfolio.total_capital_moved = portfolio.total_capital_moved
        .checked_add(final_allocation)
        .ok_or(RebalancerError::BalanceOverflow)?;
    
    emit_cpi!(CapitalRedistributed {
        portfolio: portfolio.key(),
        total_amount: allocation_amount,
        allocations_count: 1,
        top_performers_count: if matches!(allocation_type, AllocationType::TopPerformer) { 1 } else { 0 },
        fees_deducted: deposit_fees,
        timestamp: current_time,
    });
    
    msg!(
        "Redistributed {} tokens to {} protocol (net: {}, fees: {}, type: {:?})",
        allocation_amount,
        strategy.protocol_type.get_protocol_name(),
        final_allocation,
        deposit_fees,
        allocation_type
    );
    
    Ok(())
}

/// Simulate protocol-specific deposit logic with fees
fn simulate_protocol_deposit(
    protocol_type: &crate::states::ProtocolType,
    allocation_amount: u64,
) -> Result<(u64, u64)> { // (final_allocation, deposit_fees)
    
    match protocol_type {
        crate::states::ProtocolType::StableLending { utilization, .. } => {
            // Simulate Solend lending deposit
            // Lower utilization = lower deposit fees (more attractive to depositors)
            let base_fee_bps: u16 = 5; // 0.05% base fee
            let utilization_discount = if *utilization < 5000 { // < 50% utilization
                2 // 0.02% discount
            } else {
                0
            };
            
            let fee_bps = base_fee_bps.saturating_sub(utilization_discount);
            let fees = allocation_amount
                .checked_mul(fee_bps as u64)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(10000)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            let final_amount = allocation_amount
                .checked_sub(fees)
                .ok_or(RebalancerError::InsufficientBalance)?;
            
            Ok((final_amount, fees))
        },
        
        ProtocolType::YieldFarming { fee_tier, reward_multiplier, .. } => {
            // Simulate Orca LP deposit
            let amm_fee_bps = (*fee_tier as u64) / 2; // Half the trading fee as deposit fee
            let fees = allocation_amount
                .checked_mul(amm_fee_bps)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(10000)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            // Higher reward multiplier = slightly higher deposit fees
            let multiplier_fee = allocation_amount
                .checked_mul(*reward_multiplier as u64)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(1000)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            let total_fees = fees
                .checked_add(multiplier_fee)
                .ok_or(RebalancerError::BalanceOverflow)?;
            
            let final_amount = allocation_amount
                .checked_sub(total_fees)
                .ok_or(RebalancerError::InsufficientBalance)?;
            
            Ok((final_amount, total_fees))
        },
        
        ProtocolType::LiquidStaking { commission, .. } => {
            // Simulate Marinade staking deposit
            let commission_fee = allocation_amount
                .checked_mul(*commission as u64)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(10000)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            // Small deposit fee (0.1%)
            let deposit_fee = allocation_amount
                .checked_mul(10)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(10000)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            let total_fees = commission_fee
                .checked_add(deposit_fee)
                .ok_or(RebalancerError::BalanceOverflow)?;
            
            let final_amount = allocation_amount
                .checked_sub(total_fees)
                .ok_or(RebalancerError::InsufficientBalance)?;
            
            Ok((final_amount, total_fees))
        },
    }
}

/// Update position after capital allocation
fn update_position_after_allocation(
    position: &mut CapitalPosition,
    protocol_type: &crate::states::ProtocolType,
    final_allocation: u64,
    deposit_fees: u64,
    current_time: i64,
) -> Result<()> {
    position.last_rebalance = current_time;
    position.accrued_fees = position.accrued_fees
        .checked_add(deposit_fees)
        .ok_or(RebalancerError::BalanceOverflow)?;
    
    match protocol_type {
        ProtocolType::StableLending { .. } => {
            // Simple lending position
            position.token_a_amount = position.token_a_amount
                .checked_add(final_allocation)
                .ok_or(RebalancerError::BalanceOverflow)?;
        },
        
        ProtocolType::YieldFarming { .. } => {
            // LP position - split allocation between tokens
            let token_a_allocation = final_allocation
                .checked_div(2)
                .ok_or(RebalancerError::DivisionByZero)?;
            let token_b_allocation = final_allocation
                .checked_sub(token_a_allocation)
                .ok_or(RebalancerError::MathematicalUnderflow)?;
            
            position.token_a_amount = position.token_a_amount
                .checked_add(token_a_allocation)
                .ok_or(RebalancerError::BalanceOverflow)?;
            
            position.token_b_amount = position.token_b_amount
                .checked_add(token_b_allocation)
                .ok_or(RebalancerError::BalanceOverflow)?;
            
            // Simulate LP tokens received (simplified calculation)
            let estimated_lp = final_allocation
                .checked_div(1_000_000) // 1 LP token per 1M lamports (simplified)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            position.lp_tokens = position.lp_tokens
                .checked_add(estimated_lp)
                .ok_or(RebalancerError::BalanceOverflow)?;
            
            position.platform_controlled_lp = position.platform_controlled_lp
                .checked_add(estimated_lp)
                .ok_or(RebalancerError::BalanceOverflow)?;
        },
        
        ProtocolType::LiquidStaking { .. } => {
            // Staking position
            position.token_a_amount = position.token_a_amount
                .checked_add(final_allocation)
                .ok_or(RebalancerError::BalanceOverflow)?;
        },
    }
    
    Ok(())
}

/// Get protocol-specific minimum balance requirements
fn get_protocol_minimum_balance(protocol_type: &crate::states::ProtocolType) -> Result<u64> {
    match protocol_type {
        crate::states::ProtocolType::StableLending { .. } => Ok(100_000_000),     // 0.1 SOL equivalent
        crate::states::ProtocolType::YieldFarming { .. } => Ok(500_000_000),     // 0.5 SOL equivalent
        crate::states::ProtocolType::LiquidStaking { .. } => Ok(1_000_000_000),  // 1 SOL equivalent
    }
}