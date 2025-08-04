use super::*;

#[event_cpi]
#[derive(Accounts)]
pub struct DepositToStrategy<'info> {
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
    
    /// Manager's token account (source of deposit)
    #[account(
        mut,
        constraint = manager_token_account.mint == token_mint.key() @ RebalancerError::InvalidTokenMint,
        constraint = manager_token_account.owner == manager.key() @ RebalancerError::InvalidTokenOwner
    )]
    pub manager_token_account: Account<'info, TokenAccount>,
    
    /// Strategy's token account (destination of deposit)
    #[account(
        mut,
        constraint = strategy_token_account.mint == token_mint.key() @ RebalancerError::InvalidTokenMint,
        constraint = strategy_token_account.owner == strategy_authority.key() @ RebalancerError::InvalidTokenOwner
    )]
    pub strategy_token_account: Account<'info, TokenAccount>,
    
    /// Token mint being deposited
    pub token_mint: Account<'info, token::Mint>,
    
    /// Strategy authority PDA (will control the deposited tokens)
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
    ctx: Context<DepositToStrategy>,
    amount: u64,
) -> Result<()> {
    let portfolio = &ctx.accounts.portfolio;
    let strategy = &mut ctx.accounts.strategy;
    let position = &mut ctx.accounts.position;
    let current_time = Clock::get()?.unix_timestamp;
    
    require!(!portfolio.emergency_pause, RebalancerError::EmergencyPaused);
    require!(strategy.status == StrategyStatus::Active, RebalancerError::StrategyNotActive);
    require!(amount > 0, RebalancerError::InsufficientBalance);

    require!(
        ctx.accounts.manager_token_account.amount >= amount,
        RebalancerError::InsufficientBalance
    );
    
    let protocol_minimum = get_protocol_minimum_balance(&strategy.protocol_type)?;
    require!(amount >= protocol_minimum, RebalancerError::InsufficientBalance);
    
    let transfer_ctx = CpiContext::new(
        ctx.accounts.token_program.to_account_info(),
        Transfer {
            from: ctx.accounts.manager_token_account.to_account_info(),
            to: ctx.accounts.strategy_token_account.to_account_info(),
            authority: ctx.accounts.manager.to_account_info(), // Manager signs
        },
    );
    
    token::transfer(transfer_ctx, amount)?;
    
    strategy.current_balance = strategy.current_balance
        .checked_add(amount)
        .ok_or(RebalancerError::BalanceOverflow)?;
    
    strategy.total_deposits = strategy.total_deposits
        .checked_add(amount)
        .ok_or(RebalancerError::BalanceOverflow)?;
    
    update_position_after_deposit(position, &strategy.protocol_type, amount, current_time)?;
    
    emit_cpi!(StrategyDeposit {
        portfolio: portfolio.key(),
        strategy: strategy.key(),
        strategy_id: strategy.strategy_id,
        amount_deposited: amount,
        protocol_name: strategy.protocol_type.get_protocol_name().to_string(),
        new_balance: strategy.current_balance,
        timestamp: current_time,
    });
    
    msg!(
        "Manager deposited {} tokens to {} strategy (new balance: {})",
        amount,
        strategy.protocol_type.get_protocol_name(),
        strategy.current_balance
    );
    
    Ok(())
}

/// Update position after manager deposit
fn update_position_after_deposit(
    position: &mut CapitalPosition,
    protocol_type: &crate::states::ProtocolType,
    deposit_amount: u64,
    current_time: i64,
) -> Result<()> {
    position.last_rebalance = current_time;
    
    match protocol_type {
        ProtocolType::StableLending { .. } => {
            // Simple lending position - all tokens go to token_a
            position.token_a_amount = position.token_a_amount
                .checked_add(deposit_amount)
                .ok_or(RebalancerError::BalanceOverflow)?;
        },
        
        ProtocolType::YieldFarming { .. } => {
            // LP position - split deposit between both tokens
            let token_a_amount = deposit_amount
                .checked_div(2)
                .ok_or(RebalancerError::DivisionByZero)?;
            let token_b_amount = deposit_amount
                .checked_sub(token_a_amount)
                .ok_or(RebalancerError::MathematicalUnderflow)?;
            
            position.token_a_amount = position.token_a_amount
                .checked_add(token_a_amount)
                .ok_or(RebalancerError::BalanceOverflow)?;
            
            position.token_b_amount = position.token_b_amount
                .checked_add(token_b_amount)
                .ok_or(RebalancerError::BalanceOverflow)?;
            
            // Estimate LP tokens that would be received
            let estimated_lp = deposit_amount
                .checked_div(1_000_000) // 1 LP per 1M lamports (simplified)
                .ok_or(RebalancerError::DivisionByZero)?;
            
            position.lp_tokens = position.lp_tokens
                .checked_add(estimated_lp)
                .ok_or(RebalancerError::BalanceOverflow)?;
            
            position.platform_controlled_lp = position.platform_controlled_lp
                .checked_add(estimated_lp)
                .ok_or(RebalancerError::BalanceOverflow)?;
        },
        
        crate::states::ProtocolType::LiquidStaking { .. } => {
            // Staking position - all tokens get staked
            position.token_a_amount = position.token_a_amount
                .checked_add(deposit_amount)
                .ok_or(RebalancerError::BalanceOverflow)?;
        },
    }
    
    Ok(())
}

/// Get protocol-specific minimum deposit requirements
fn get_protocol_minimum_balance(protocol_type: &crate::states::ProtocolType) -> Result<u64> {
    match protocol_type {
        crate::states::ProtocolType::StableLending { .. } => Ok(100_000_000),     // 0.1 SOL equivalent
        crate::states::ProtocolType::YieldFarming { .. } => Ok(500_000_000),     // 0.5 SOL equivalent
        crate::states::ProtocolType::LiquidStaking { .. } => Ok(1_000_000_000),  // 1 SOL equivalent
    }
}