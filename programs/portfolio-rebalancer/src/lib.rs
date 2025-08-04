use anchor_lang::prelude::*;
use anchor_spl::{
    token::{self, TokenAccount, Token, Mint, Transfer}, 
    associated_token::AssociatedToken
};
use std::panic::Location;

pub mod errors;
pub mod instructions;
pub mod states;
pub mod events;
pub mod constants;
pub mod maths;

pub use errors::RebalancerError;
pub use instructions::*;
pub use states::*;
pub use events::*;
pub use constants::*;
pub use maths::*;

#[cfg(not(feature = "no-entrypoint"))]
use solana_security_txt::security_txt;

#[cfg(not(feature = "no-entrypoint"))]
security_txt! {
    name: "Portfolio Rebalancer",
    project_url: "URL Coming soon",
    contacts: "email:davidjrn247@gmail.com",
    policy: "Build quality software, test thoroughly, and deploy with confidence.",
    source_code: "https://github.com/donjne/portfolio-rebalancer",
    source_release: "v1.0.0",
    auditors: "David J.N",
    acknowledgements: "Gabriel"
}

declare_id!("Gfx6HKVDWXe3QKCtxiWD8nxbabGJyqfewhpZYpwcw3tf");

#[program]
pub mod portfolio_rebalancer {
    use super::*;

    /// Initialize a new portfolio with manager and rebalancing parameters
    pub fn initialize_portfolio(
        ctx: Context<InitializePortfolio>,
        manager: Pubkey,
        rebalance_threshold: u8,
        min_rebalance_interval: i64,
    ) -> Result<()> {
        initialize_portfolio::handler(ctx, manager, rebalance_threshold, min_rebalance_interval)
    }

    /// Register a new investment strategy within the portfolio
    pub fn register_strategy(
        ctx: Context<RegisterStrategy>,
        strategy_id: Pubkey,
        protocol_type: ProtocolType,
        initial_balance: u64,
    ) -> Result<()> {
        register_strategy::handler(ctx, strategy_id, protocol_type, initial_balance)
    }

    /// Manager deposits tokens into a specific strategy
    pub fn deposit_to_strategy(
        ctx: Context<DepositToStrategy>,
        amount: u64,
    ) -> Result<()> {
        deposit_to_strategy::handler(ctx, amount)
    }

    /// Manager withdraws tokens from a specific strategy
    pub fn withdraw_from_strategy(
        ctx: Context<WithdrawFromStrategy>,
        amount: u64,
    ) -> Result<()> {
        withdraw_from_strategy::handler(ctx, amount)
    }
    
    /// Update performance metrics for a strategy and calculate new score
    pub fn update_performance(
        ctx: Context<UpdatePerformance>,
        strategy_id: Pubkey,
        yield_rate: u64,
        volatility_score: u32,
        current_balance: u64,
    ) -> Result<()> {
        update_performance::handler(ctx, strategy_id, yield_rate, volatility_score, current_balance)
    }

    /// Execute ranking cycle to identify top and bottom performers
    pub fn execute_ranking_cycle(
        ctx: Context<ExecuteRankingCycle>,
    ) -> Result<()> {
        execute_ranking_cycle::handler(ctx)
    }

    /// Extract capital from underperforming strategies
    pub fn extract_capital(
        ctx: Context<ExtractCapital>,
    ) -> Result<()> {
        extract_capital::handler(ctx)
    }

    /// Redistribute extracted capital to top-performing strategies
    pub fn redistribute_capital(
        ctx: Context<RedistributeCapital>,
        allocation_amount: u64,
        allocation_type: AllocationType,
    ) -> Result<()> {
        redistribute_capital::handler(ctx, allocation_amount, allocation_type)
    }
}