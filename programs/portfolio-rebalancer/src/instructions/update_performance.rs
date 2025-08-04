use super::*;

#[event_cpi]
#[derive(Accounts)]
#[instruction(strategy_id: Pubkey)]
pub struct UpdatePerformance<'info> {
    #[account(
        mut,
        seeds = [b"portfolio", portfolio.manager.as_ref()],
        bump = portfolio.bump,
        has_one = manager @ RebalancerError::UnauthorizedManager
    )]
    pub portfolio: Account<'info, Portfolio>,
    
    #[account(
        mut,
        seeds = [b"strategy", portfolio.key().as_ref(), strategy_id.as_ref()],
        bump = strategy.bump,
        constraint = strategy.strategy_id == strategy_id @ RebalancerError::StrategyNotFound
    )]
    pub strategy: Account<'info, Strategy>,
    
    #[account(mut)]
    pub manager: Signer<'info>,
}

pub fn handler(
    ctx: Context<UpdatePerformance>,
    _strategy_id: Pubkey,
    yield_rate: u64,
    volatility_score: u32,
    current_balance: u64,
) -> Result<()> {
    let portfolio = &ctx.accounts.portfolio;
    let strategy = &mut ctx.accounts.strategy;
    let current_time = Clock::get()?.unix_timestamp;

    require!(!portfolio.emergency_pause, RebalancerError::EmergencyPaused);
    require!(strategy.status == StrategyStatus::Active, RebalancerError::StrategyNotActive);
    validate_performance_inputs(yield_rate, current_balance, volatility_score)?;
    
    let min_update_interval = 50; // use 300 seconds for production
    require!(
        current_time >= strategy.last_updated + min_update_interval,
        RebalancerError::StalePerformanceMetrics
    );
    
    let previous_score = strategy.performance_score;
    let previous_balance = strategy.current_balance;
    
    strategy.yield_rate = yield_rate;
    strategy.volatility_score = volatility_score;
    strategy.current_balance = current_balance;
    strategy.last_updated = current_time;

    strategy.performance_score = calculate_performance_score(
        yield_rate,
        current_balance,
        volatility_score,
    )?;

    if current_balance < previous_balance {
        let withdrawal_amount = previous_balance
            .checked_sub(current_balance)
            .ok_or(RebalancerError::MathematicalUnderflow)?;
        
        strategy.total_withdrawals = strategy.total_withdrawals
            .checked_add(withdrawal_amount)
            .ok_or(RebalancerError::BalanceOverflow)?;
    } else if current_balance > previous_balance {
        let deposit_amount = current_balance
            .checked_sub(previous_balance)
            .ok_or(RebalancerError::MathematicalUnderflow)?;
        
        strategy.total_deposits = strategy.total_deposits
            .checked_add(deposit_amount)
            .ok_or(RebalancerError::BalanceOverflow)?;
    }
    
    emit_cpi!(PerformanceUpdated {
        portfolio: ctx.accounts.portfolio.key(),
        strategy: strategy.key(),
        strategy_id: strategy.strategy_id,
        yield_rate,
        volatility_score,
        current_balance,
        performance_score: strategy.performance_score,
        timestamp: current_time,
    });
    
    let score_change = if strategy.performance_score > previous_score {
        let increase = strategy.performance_score - previous_score;
        msg!("Performance improved by {} points", increase);
        increase
    } else if strategy.performance_score < previous_score {
        let decrease = previous_score - strategy.performance_score;
        msg!("Performance decreased by {} points", decrease);
        decrease
    } else {
        msg!("Performance score unchanged");
        0
    };
    
    msg!(
        "Performance updated: strategy={}, yield={}bps, volatility={}, balance={}, score={} (change: {})", 
        strategy.strategy_id, 
        yield_rate, 
        volatility_score, 
        current_balance, 
        strategy.performance_score,
        score_change
    );
    
    Ok(())
}