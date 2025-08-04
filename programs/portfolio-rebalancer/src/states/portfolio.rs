use super::*;

#[derive(InitSpace)]
#[account]
pub struct Portfolio {
    /// Portfolio manager authority
    pub manager: Pubkey,      
    /// Lifetime capital rebalanced (lamports)
    pub total_capital_moved: u64,
    /// Unix timestamp of last rebalance
    pub last_rebalance: i64,
    /// Minimum seconds between rebalances
    pub min_rebalance_interval: i64,   
    /// Portfolio creation timestamp
    pub portfolio_creation: i64,    
    /// Current strategy count
    pub total_strategies: u32,  
    /// Performance fee in basis points
    pub performance_fee_bps: u16,                              
    /// Emergency stop flag
    pub emergency_pause: bool,            
    /// Bottom % for reallocation (1-50)
    pub rebalance_threshold: u8,      
    /// PDA bump seed
    pub bump: u8,   
}

impl Portfolio {
    pub fn validate_rebalance_threshold(threshold: u8) -> Result<()> {
        require!(threshold >= 1 && threshold <= 50, crate::errors::RebalancerError::InvalidRebalanceThreshold);
        Ok(())
    }
    
    pub fn can_rebalance(&self, current_time: i64) -> bool {
        !self.emergency_pause && 
        current_time >= self.last_rebalance.saturating_add(self.min_rebalance_interval)
    }
    
    pub fn validate_min_interval(interval: i64) -> Result<()> {
        require!(interval >= 3600 && interval <= 86400, crate::errors::RebalancerError::InvalidRebalanceInterval);
        Ok(())
    }
}