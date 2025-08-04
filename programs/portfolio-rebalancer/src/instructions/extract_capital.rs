use anchor_lang::prelude::*;
use anchor_spl::{
    token::{self, Token, TokenAccount, Transfer},
    associated_token::AssociatedToken,
};
use crate::states::{Portfolio, Strategy, CapitalPosition, StrategyStatus};
use crate::events::CapitalExtracted;
use crate::errors::RebalancerError;

#[event_cpi]
#[derive(Accounts)]
pub struct ExtractCapital<'info> {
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
    
    /// Strategy's token account (source of tokens)
    #[account(
        mut,
        constraint = strategy_token_account.mint == token_mint.key() @ RebalancerError::InvalidTokenMint,
        constraint = strategy_token_account.owner == strategy_authority.key() @ RebalancerError::InvalidTokenOwner
    )]
    pub strategy_token_account: Account<'info, TokenAccount>,
    
    /// Portfolio treasury token account (destination)
    #[account(
        mut,
        constraint = treasury_token_account.mint == token_mint.key() @ RebalancerError::InvalidTokenMint,
        constraint = treasury_token_account.owner == treasury_authority.key() @ RebalancerError::InvalidTokenOwner
    )]
    pub treasury_token_account: Account<'info, TokenAccount>,
    
    /// Token mint being extracted
    pub token_mint: Account<'info, token::Mint>,
    
    /// Strategy authority PDA (controls strategy's tokens)
    /// CHECK: PDA validation
    #[account(
        seeds = [b"strategy_authority", strategy.key().as_ref()],
        bump
    )]
    pub strategy_authority: UncheckedAccount<'info>,
    
    /// Treasury authority PDA (receives extracted tokens)
    /// CHECK: PDA validation
    #[account(
        seeds = [b"treasury", portfolio.key().as_ref()],
        bump
    )]
    pub treasury_authority: UncheckedAccount<'info>,
    
    #[account(mut)]
    pub manager: Signer<'info>,
    
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

pub fn handler(ctx: Context<ExtractCapital>) -> Result<()> {
    let portfolio = &mut ctx.accounts.portfolio;
    let strategy = &mut ctx.accounts.strategy;
    let position = &mut ctx.accounts.position;
    let current_time = Clock::get()?.unix_timestamp;
    
    
    require!(!portfolio.emergency_pause, RebalancerError::EmergencyPaused);
    require!(strategy.status == StrategyStatus::Active, RebalancerError::StrategyNotActive);
    require!(strategy.current_balance > 0, RebalancerError::InsufficientBalance);
    
    require!(
        ctx.accounts.strategy_token_account.amount >= strategy.current_balance,
        RebalancerError::InsufficientBalance
    );
    
    
    let (extracted_amount, fees_paid, slippage) = simulate_protocol_extraction(
        &strategy.protocol_type,
        strategy.current_balance,
        position,
    )?;
    
    require!(extracted_amount > 0, RebalancerError::InsufficientBalance);
    
    let strategy_key = strategy.key();
    let authority_seeds = &[
        b"strategy_authority",
        strategy_key.as_ref(),
        &[ctx.bumps.strategy_authority]
    ];
    let signer_seeds = &[&authority_seeds[..]];
    
    let transfer_ctx = CpiContext::new_with_signer(
        ctx.accounts.token_program.to_account_info(),
        Transfer {
            from: ctx.accounts.strategy_token_account.to_account_info(),
            to: ctx.accounts.treasury_token_account.to_account_info(),
            authority: ctx.accounts.strategy_authority.to_account_info(),
        },
        signer_seeds,
    );
    
    token::transfer(transfer_ctx, extracted_amount)?;
    
    strategy.current_balance = strategy.current_balance
        .checked_sub(extracted_amount)
        .ok_or(RebalancerError::InsufficientBalance)?;
    
    strategy.total_withdrawals = strategy.total_withdrawals
        .checked_add(extracted_amount)
        .ok_or(RebalancerError::BalanceOverflow)?;
    
    update_position_after_extraction(position, &strategy.protocol_type, extracted_amount, fees_paid, current_time)?;
    
    portfolio.total_capital_moved = portfolio.total_capital_moved
        .checked_add(extracted_amount)
        .ok_or(RebalancerError::BalanceOverflow)?;
    
    emit_cpi!(CapitalExtracted {
        portfolio: portfolio.key(),
        strategy: strategy.key(),
        strategy_id: strategy.strategy_id,
        amount_extracted: extracted_amount,
        protocol_name: strategy.protocol_type.get_protocol_name().to_string(),
        fees_paid,
        timestamp: current_time,
    });
    
    msg!(
        "Extracted {} tokens from {} protocol (fees: {}, slippage: {})",
        extracted_amount,
        strategy.protocol_type.get_protocol_name(),
        fees_paid,
        slippage
    );
    
    Ok(())
}

fn simulate_protocol_extraction(
    protocol_type: &crate::states::ProtocolType,
    current_balance: u64,
    position: &CapitalPosition,
) -> Result<(u64, u64, u64)> { // (extracted_amount, fees_paid, slippage)
    
    match protocol_type {
        crate::states::ProtocolType::StableLending { utilization, .. } => {
            // Simulate Solend lending withdrawal
            // Higher utilization = higher withdrawal fees
            let base_fee_bps = 10; // 0.1% base fee
            let utilization_fee_bps = (*utilization as u64) / 1000; // Extra fee based on utilization
            let total_fee_bps = base_fee_bps + utilization_fee_bps;
            
            let fees = current_balance
                .checked_mul(total_fee_bps)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(10000)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            let extracted = current_balance
                .checked_sub(fees)
                .ok_or(RebalancerError::InsufficientBalance)?;
            
            Ok((extracted, fees, 0)) // No slippage for lending
        },
        
        crate::states::ProtocolType::YieldFarming { fee_tier, .. } => {
            // Simulate Orca LP withdrawal with AMM mechanics
            require!(position.platform_controlled_lp > 0, RebalancerError::InsufficientBalance);
            
            // Calculate proportional withdrawal from LP position
            let lp_percentage = position.platform_controlled_lp
                .checked_mul(10000)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(position.lp_tokens.max(1))
                .ok_or(RebalancerError::DivisionByZero)?;
            
            let proportional_amount = current_balance
                .checked_mul(lp_percentage)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(10000)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            // Apply AMM fees and slippage
            let amm_fees = proportional_amount
                .checked_mul(*fee_tier as u64)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(10000)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            // Simulate slippage (0.2-0.8% depending on position size)
            let slippage_bps = if proportional_amount > 10_000_000_000 { // > 10 SOL
                80 // 0.8% slippage for large positions
            } else if proportional_amount > 1_000_000_000 { // > 1 SOL
                50 // 0.5% slippage for medium positions
            } else {
                20 // 0.2% slippage for small positions
            };
            
            let slippage = proportional_amount
                .checked_mul(slippage_bps)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(10000)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            let extracted = proportional_amount
                .checked_sub(amm_fees)
                .ok_or(RebalancerError::InsufficientBalance)?
                .checked_sub(slippage)
                .ok_or(RebalancerError::InsufficientBalance)?;
            
            Ok((extracted, amm_fees, slippage))
        },
        
        crate::states::ProtocolType::LiquidStaking { commission, unstake_delay, .. } => {
            // Simulate Marinade liquid staking unstake
            let base_penalty_bps = if *unstake_delay <= 5 {
                50  // 0.5% penalty for short unstake delay
            } else if *unstake_delay <= 15 {
                150 // 1.5% penalty for medium unstake delay
            } else {
                300 // 3% penalty for long unstake delay
            };
            
            let penalty = current_balance
                .checked_mul(base_penalty_bps)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(10000)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            let commission_fee = current_balance
                .checked_mul(*commission as u64)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(10000)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            let total_fees = penalty
                .checked_add(commission_fee)
                .ok_or(RebalancerError::BalanceOverflow)?;
            
            let extracted = current_balance
                .checked_sub(total_fees)
                .ok_or(RebalancerError::InsufficientBalance)?;
            
            Ok((extracted, total_fees, 0)) // No slippage for staking
        },
    }
}

/// Update position state after extraction based on protocol type
fn update_position_after_extraction(
    position: &mut CapitalPosition,
    protocol_type: &crate::states::ProtocolType,
    extracted_amount: u64,
    fees_paid: u64,
    current_time: i64,
) -> Result<()> {
    position.last_rebalance = current_time;
    position.accrued_fees = position.accrued_fees
        .checked_add(fees_paid)
        .ok_or(RebalancerError::BalanceOverflow)?;
    
    match protocol_type {
        crate::states::ProtocolType::StableLending { .. } => {
            // Simple lending position - reduce token amount
            position.token_a_amount = position.token_a_amount
                .checked_sub(extracted_amount)
                .unwrap_or(0);
        },
        
        crate::states::ProtocolType::YieldFarming { .. } => {
            // LP position - zero out platform controlled LP tokens
            position.platform_controlled_lp = 0;
            
            // Proportionally reduce token amounts
            let reduction_percentage = if position.lp_tokens > 0 {
                extracted_amount
                    .checked_mul(10000)
                    .ok_or(RebalancerError::BalanceOverflow)?
                    .checked_div(position.token_a_amount + position.token_b_amount)
                    .unwrap_or(10000)
                    .min(10000)
            } else {
                10000 // 100% reduction if no LP tokens
            };
            
            let token_a_reduction = position.token_a_amount
                .checked_mul(reduction_percentage)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(10000)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            let token_b_reduction = position.token_b_amount
                .checked_mul(reduction_percentage)
                .ok_or(RebalancerError::BalanceOverflow)?
                .checked_div(10000)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            position.token_a_amount = position.token_a_amount
                .checked_sub(token_a_reduction)
                .unwrap_or(0);
            
            position.token_b_amount = position.token_b_amount
                .checked_sub(token_b_reduction)
                .unwrap_or(0);
        },
        
        crate::states::ProtocolType::LiquidStaking { .. } => {
            // Staking position - full extraction
            position.token_a_amount = 0; // All staked tokens withdrawn
        },
    }
    
    Ok(())
}