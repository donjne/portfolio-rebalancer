use super::*;

#[event]
pub struct PortfolioInitialized {
    pub portfolio: Pubkey,
    pub manager: Pubkey,
    pub rebalance_threshold: u8,
    pub min_rebalance_interval: i64,
    pub performance_fee_bps: u16,
    pub timestamp: i64,
}

#[event]
pub struct StrategyRegistered {
    pub portfolio: Pubkey,
    pub strategy: Pubkey,
    pub strategy_id: Pubkey,
    pub protocol_name: String,
    pub initial_balance: u64,
    pub timestamp: i64,
}

#[event]
pub struct PerformanceUpdated {
    pub portfolio: Pubkey,
    pub strategy: Pubkey,
    pub strategy_id: Pubkey,
    pub yield_rate: u64,
    pub volatility_score: u32,
    pub current_balance: u64,
    pub performance_score: u64,
    pub timestamp: i64,
}

#[event]
pub struct RankingCycleExecuted {
    pub portfolio: Pubkey,
    pub total_strategies: u32,
    pub strategies_ranked: u32,
    pub underperformers_identified: u32,
    pub timestamp: i64,
}

#[event]
pub struct CapitalExtracted {
    pub portfolio: Pubkey,
    pub strategy: Pubkey,
    pub strategy_id: Pubkey,
    pub amount_extracted: u64,
    pub protocol_name: String,
    pub fees_paid: u64,
    pub timestamp: i64,
}

#[event]
pub struct CapitalRedistributed {
    pub portfolio: Pubkey,
    pub total_amount: u64,
    pub allocations_count: u32,
    pub top_performers_count: u32,
    pub fees_deducted: u64,
    pub timestamp: i64,
}

#[event]
pub struct StrategyDeposit {
    pub portfolio: Pubkey,
    pub strategy: Pubkey,
    pub strategy_id: Pubkey,
    pub amount_deposited: u64,
    pub protocol_name: String,
    pub new_balance: u64,
    pub timestamp: i64,
}

#[event]
pub struct StrategyWithdrawal {
    pub portfolio: Pubkey,
    pub strategy: Pubkey,
    pub strategy_id: Pubkey,
    pub amount_withdrawn: u64,
    pub new_balance: u64,
    pub timestamp: i64,
}