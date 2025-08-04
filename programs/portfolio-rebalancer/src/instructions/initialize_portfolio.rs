use super::*;

#[event_cpi]
#[derive(Accounts)]
#[instruction(manager: Pubkey)]
pub struct InitializePortfolio<'info> {
    #[account(
        init,
        payer = payer,
        space = 8 + Portfolio::INIT_SPACE,
        seeds = [b"portfolio", manager.key().as_ref()],
        bump
    )]
    pub portfolio: Account<'info, Portfolio>,
    
    #[account(mut)]
    pub payer: Signer<'info>,
    
    /// CHECK: Manager address validation happens in the instruction 
    pub manager: UncheckedAccount<'info>,

    pub system_program: Program<'info, System>,
}

pub fn handler(
    ctx: Context<InitializePortfolio>,
    manager: Pubkey,
    rebalance_threshold: u8,
    min_rebalance_interval: i64,
) -> Result<()> {
    let portfolio = &mut ctx.accounts.portfolio;
    let current_time = Clock::get()?.unix_timestamp;
    
    require!(manager != Pubkey::default(), RebalancerError::InvalidManager);
    Portfolio::validate_rebalance_threshold(rebalance_threshold)?;
    Portfolio::validate_min_interval(min_rebalance_interval)?;
    
    portfolio.manager = manager;
    portfolio.rebalance_threshold = rebalance_threshold;
    portfolio.total_strategies = 0;
    portfolio.total_capital_moved = 0;
    portfolio.last_rebalance = current_time;
    portfolio.min_rebalance_interval = min_rebalance_interval;
    portfolio.portfolio_creation = current_time;
    portfolio.emergency_pause = false;
    portfolio.performance_fee_bps = 200; // 2% default performance fee
    portfolio.bump = ctx.bumps.portfolio;
    
    emit_cpi!(PortfolioInitialized {
        portfolio: portfolio.key(),
        manager,
        rebalance_threshold,
        min_rebalance_interval,
        performance_fee_bps: portfolio.performance_fee_bps,
        timestamp: current_time,
    });
    
    msg!("Portfolio initialized: manager={}, threshold={}%, interval={}s", 
         manager, rebalance_threshold, min_rebalance_interval);
    
    Ok(())
}