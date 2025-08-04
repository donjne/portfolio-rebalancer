use super::*;

#[event_cpi]
#[derive(Accounts)]
#[instruction(strategy_id: Pubkey, protocol_type: ProtocolType, initial_balance: u64)]
pub struct RegisterStrategy<'info> {
    #[account(
        mut,
        seeds = [b"portfolio", portfolio.manager.as_ref()],
        bump = portfolio.bump,
        has_one = manager @ RebalancerError::UnauthorizedManager
    )]
    pub portfolio: Account<'info, Portfolio>,
    
    #[account(
        init,
        payer = manager,
        space = 8 + Strategy::INIT_SPACE,
        seeds = [b"strategy", portfolio.key().as_ref(), strategy_id.as_ref()],
        bump
    )]
    pub strategy: Account<'info, Strategy>,
    
    #[account(
        init,
        payer = manager,
        space = 8 + CapitalPosition::INIT_SPACE,
        seeds = [b"position", strategy.key().as_ref()],
        bump
    )]
    pub position: Account<'info, CapitalPosition>,
    
    #[account(mut)]
    pub manager: Signer<'info>,
    
    pub system_program: Program<'info, System>,
}

pub fn handler(
    ctx: Context<RegisterStrategy>,
    strategy_id: Pubkey,
    protocol_type: ProtocolType,
    initial_balance: u64,
) -> Result<()> {
    let portfolio = &mut ctx.accounts.portfolio;
    let strategy = &mut ctx.accounts.strategy;
    let position = &mut ctx.accounts.position;
    let current_time = Clock::get()?.unix_timestamp;

    require!(!portfolio.emergency_pause, RebalancerError::EmergencyPaused);
    require!(strategy_id != Pubkey::default(), RebalancerError::InvalidStrategyId);
    require!(initial_balance > 0, RebalancerError::InsufficientBalance);
    Strategy::validate_balance_update(initial_balance)?;
    
    protocol_type.validate()?;
    protocol_type.validate_balance_constraints(initial_balance)?;
    
    // Initialize strategy
    strategy.strategy_id = strategy_id;
    strategy.protocol_type = protocol_type;
    strategy.current_balance = initial_balance;
    strategy.yield_rate = 0; 
    strategy.volatility_score = 5000; 
    strategy.performance_score = 0; 
    strategy.percentile_rank = 50;
    strategy.last_updated = current_time;
    strategy.status = StrategyStatus::Active;
    strategy.total_deposits = initial_balance;
    strategy.total_withdrawals = 0;
    strategy.creation_time = current_time;
    strategy.bump = ctx.bumps.strategy;

    // Initialize position
    position.strategy_id = strategy_id;
    position.token_a_amount = 0;
    position.token_b_amount = 0;
    position.lp_tokens = 0;
    position.platform_controlled_lp = 0;
    position.position_type = get_position_type(&protocol_type)?;
    position.entry_price_a = 0;
    position.entry_price_b = 0;
    position.last_rebalance = current_time;
    position.accrued_fees = 0;
    position.impermanent_loss = 0;
    position.bump = ctx.bumps.position;

    // Update portfolio
    portfolio.total_strategies = portfolio.total_strategies
        .checked_add(1)
        .ok_or(RebalancerError::BalanceOverflow)?;
    
    emit_cpi!(StrategyRegistered {
        portfolio: ctx.accounts.portfolio.key(),
        strategy: ctx.accounts.strategy.key(),
        strategy_id,
        protocol_name: protocol_type.get_protocol_name().to_string(),
        initial_balance,
        timestamp: current_time,
    });
    
    msg!("Strategy registered: ID={}, Protocol={}, Balance={}", 
         strategy_id, protocol_type.get_protocol_name(), initial_balance);
    
    Ok(())
}

/// Map ProtocolType to PositionType
fn get_position_type(protocol_type: &ProtocolType) -> Result<PositionType> {
    match protocol_type {
        ProtocolType::StableLending { .. } => Ok(PositionType::SingleAsset),
        ProtocolType::YieldFarming { .. } => Ok(PositionType::LiquidityPair),
        ProtocolType::LiquidStaking { .. } => Ok(PositionType::StakedPosition),
    }
}