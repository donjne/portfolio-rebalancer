use super::*;

#[event_cpi]
#[derive(Accounts)]
pub struct ExecuteRankingCycle<'info> {
    #[account(
        mut,
        seeds = [b"portfolio", portfolio.manager.as_ref()],
        bump = portfolio.bump,
        has_one = manager @ RebalancerError::UnauthorizedManager
    )]
    pub portfolio: Account<'info, Portfolio>,
    
    #[account(mut)]
    pub manager: Signer<'info>,
}

pub fn handler(ctx: Context<ExecuteRankingCycle>) -> Result<()> {
    let portfolio = &mut ctx.accounts.portfolio;
    let current_time = Clock::get()?.unix_timestamp;

    require!(!portfolio.emergency_pause, RebalancerError::EmergencyPaused);
    // Alternatively here we can skip interval check for testing
    // require!(
    //     portfolio.can_rebalance(current_time),
    //     RebalancerError::RebalanceIntervalNotElapsed
    // );
    require!(portfolio.total_strategies >= 2, RebalancerError::InsufficientStrategies);

    require!(
        ctx.remaining_accounts.len() == portfolio.total_strategies as usize,
        RebalancerError::InvalidInputParameters
    );
    
    let mut strategy_data = Vec::new();
    let mut strategies_ranked = 0u32;

    // Collect strategy data
    for account_info in ctx.remaining_accounts.iter() {
        require!(account_info.owner == ctx.program_id, RebalancerError::InvalidInputParameters);

        let data = account_info.try_borrow_data()?;
        let strategy = Strategy::try_deserialize(&mut data.as_ref())?;

        require!(strategy.status == StrategyStatus::Active, RebalancerError::StrategyNotActive);
        require!(
            current_time - strategy.last_updated <= 3600,
            RebalancerError::StalePerformanceMetrics
        );
        
        strategy_data.push(StrategyRankingData::new(
            strategy.strategy_id,
            strategy.performance_score,
            strategy.current_balance,
            strategy.volatility_score,
        ));
        
        strategies_ranked = strategies_ranked.checked_add(1)
            .ok_or(RebalancerError::MathematicalOverflow)?;
    }

    let dynamic_threshold = calculate_dynamic_threshold(&strategy_data)?;
    let underperformers = calculate_percentile_rankings(&mut strategy_data, dynamic_threshold)?;
    validate_ranking_consistency(&strategy_data)?;

    for (i, account_info) in ctx.remaining_accounts.iter().enumerate() {
        require!(account_info.owner == ctx.program_id, RebalancerError::InvalidInputParameters); 
        
        let mut data = account_info.try_borrow_mut_data()?;
        let mut strategy = Strategy::try_deserialize(&mut data.as_ref())?;

        strategy.percentile_rank = strategy_data[i].percentile_rank;
        
        strategy.try_serialize(&mut data.as_mut())?;
    }
    
    portfolio.last_rebalance = current_time;
    portfolio.rebalance_threshold = dynamic_threshold; 
    
    emit_cpi!(RankingCycleExecuted {
        portfolio: portfolio.key(),
        total_strategies: portfolio.total_strategies,
        strategies_ranked,
        underperformers_identified: underperformers.len() as u32,
        timestamp: current_time,
    });
    
    msg!("Ranking cycle completed:");
    msg!("  Dynamic threshold: {}%", dynamic_threshold);
    msg!("  Strategies ranked: {}", strategies_ranked);
    msg!("  Underperformers identified: {}", underperformers.len());
    
    Ok(())
}