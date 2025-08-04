use super::*;

#[derive(InitSpace)]
#[account]
pub struct Strategy {
    /// Unique strategy identifier
    pub strategy_id: Pubkey,            
    /// Protocol-specific configuration
    pub protocol_type: ProtocolType,     
    /// Current capital allocated (lamports)
    pub current_balance: u64,           
    /// Annual yield in basis points (0-50000)
    pub yield_rate: u64,             
    /// Risk metric (0-10000, 100.00% max)
    pub volatility_score: u32,       
    /// Calculated composite score
    pub performance_score: u64,      
    /// 0-100 ranking position
    pub percentile_rank: u8,             
    /// Last metric update timestamp
    pub last_updated: i64,           
    /// Current strategy status
    pub status: StrategyStatus,            
    /// Lifetime deposits tracking
    pub total_deposits: u64,            
    /// Lifetime withdrawals tracking
    pub total_withdrawals: u64,         
    /// Strategy creation timestamp
    pub creation_time: i64,           
    /// PDA bump seed
    pub bump: u8,                  
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug, PartialEq, InitSpace)]
pub enum StrategyStatus {
    Active,      // Normal operation, participates in rebalancing
    Paused,      // Temporarily disabled, no new allocations
    Deprecated,  // Marked for removal, extract capital when possible
}

impl Strategy {
    pub fn validate_yield_rate(rate: u64) -> Result<()> {
        require!(rate <= 50000, crate::errors::RebalancerError::ExcessiveYieldRate);
        Ok(())
    }
    
    pub fn validate_balance_update(new_balance: u64) -> Result<()> {
        require!(new_balance < u64::MAX / 1000, crate::errors::RebalancerError::BalanceOverflow);
        Ok(())
    }
    
    pub fn validate_volatility_score(score: u32) -> Result<()> {
        require!(score <= 10000, crate::errors::RebalancerError::InvalidVolatilityScore);
        Ok(())
    }
}