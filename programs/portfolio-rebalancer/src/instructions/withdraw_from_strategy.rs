use super::*;

#[event_cpi]
#[derive(Accounts)]
pub struct WithdrawFromStrategy<'info> {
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
    
    /// Strategy's token account (source of withdrawal)
    #[account(
        mut,
        constraint = strategy_token_account.mint == token_mint.key() @ RebalancerError::InvalidTokenMint,
        constraint = strategy_token_account.owner == strategy_authority.key() @ RebalancerError::InvalidTokenOwner
    )]
    pub strategy_token_account: Account<'info, TokenAccount>,
    
    /// Manager's token account (destination of withdrawal)
    #[account(
        mut,
        constraint = manager_token_account.mint == token_mint.key() @ RebalancerError::InvalidTokenMint,
        constraint = manager_token_account.owner == manager.key() @ RebalancerError::InvalidTokenOwner
    )]
    pub manager_token_account: Account<'info, TokenAccount>,
    
    /// Token mint being withdrawn
    pub token_mint: Account<'info, token::Mint>,
    
    /// Strategy authority PDA (controls the tokens being withdrawn)
    /// CHECK: PDA validation
    #[account(
        seeds = [b"strategy_authority", strategy.key().as_ref()],
        bump
    )]
    pub strategy_authority: UncheckedAccount<'info>,
    
    #[account(mut)]
    pub manager: Signer<'info>,
    
    pub token_program: Program<'info, Token>,
}

pub fn handler(
    ctx: Context<WithdrawFromStrategy>,
    amount: u64,
) -> Result<()> {
    let strategy = &mut ctx.accounts.strategy;
    let position = &mut ctx.accounts.position;
    let current_time = Clock::get()?.unix_timestamp;
    
    require!(amount > 0, RebalancerError::InsufficientBalance);
    require!(strategy.current_balance >= amount, RebalancerError::InsufficientBalance);
    require!(
        ctx.accounts.strategy_token_account.amount >= amount,
        RebalancerError::InsufficientBalance
    );
    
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
            to: ctx.accounts.manager_token_account.to_account_info(),
            authority: ctx.accounts.strategy_authority.to_account_info(),
        },
        signer_seeds,
    );
    
    token::transfer(transfer_ctx, amount)?;
    
    strategy.current_balance = strategy.current_balance
        .checked_sub(amount)
        .ok_or(RebalancerError::InsufficientBalance)?;
    
    strategy.total_withdrawals = strategy.total_withdrawals
        .checked_add(amount)
        .ok_or(RebalancerError::BalanceOverflow)?;
    
    // Update position (simplified)
    position.token_a_amount = position.token_a_amount
        .checked_sub(amount)
        .unwrap_or(0);
    
    position.last_rebalance = current_time;
    
    emit_cpi!(StrategyWithdrawal {
        portfolio: ctx.accounts.portfolio.key(),
        strategy: strategy.key(),
        strategy_id: strategy.strategy_id,
        amount_withdrawn: amount,
        new_balance: strategy.current_balance,
        timestamp: current_time,
    });
    
    msg!("Manager withdrew {} tokens from strategy", amount);
    
    Ok(())
}