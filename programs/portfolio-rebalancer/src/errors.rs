use super::*;

#[error_code]
pub enum RebalancerError {
    #[msg("Rebalance threshold must be between 1-50%")]
    InvalidRebalanceThreshold,
    
    #[msg("Rebalance interval must be between 1 hour and 1 day")]
    InvalidRebalanceInterval,
    
    #[msg("Manager cannot be default pubkey")]
    InvalidManager,
    
    #[msg("Yield rate exceeds maximum allowed (500%)")]
    ExcessiveYieldRate,
    
    #[msg("Balance update would cause overflow")]
    BalanceOverflow,
    
    #[msg("Invalid volatility score, must be 0-10000")]
    InvalidVolatilityScore,
    
    #[msg("Insufficient balance for operation")]
    InsufficientBalance,
    
    #[msg("Invalid pool ID")]
    InvalidPoolId,
    
    #[msg("Invalid reserve address")]
    InvalidReserveAddress,
    
    #[msg("Invalid utilization rate")]
    InvalidUtilization,
    
    #[msg("Invalid pair ID")]
    InvalidPairId,
    
    #[msg("Invalid token mint")]
    InvalidTokenMint,

    #[msg("Invalid token owner")]
    InvalidTokenOwner,
    
    #[msg("Token mints cannot be identical")]
    DuplicateTokenMints,
    
    #[msg("Invalid reward multiplier")]
    InvalidRewardMultiplier,
    
    #[msg("Invalid fee tier")]
    InvalidFeeTier,
    
    #[msg("Invalid validator ID")]
    InvalidValidatorId,
    
    #[msg("Invalid stake pool")]
    InvalidStakePool,
    
    #[msg("Invalid commission rate")]
    InvalidCommission,
    
    #[msg("Invalid unstake delay")]
    InvalidUnstakeDelay,
    
    #[msg("Mathematical operation resulted in overflow")]
    MathematicalOverflow,
    
    #[msg("Mathematical operation resulted in underflow")]
    MathematicalUnderflow,
    
    #[msg("Division by zero in calculation")]
    DivisionByZero,
    
    #[msg("Invalid percentage value")]
    InvalidPercentage,
    
    #[msg("Input parameters invalid")]
    InvalidInputParameters,
    
    #[msg("Calculation result out of bounds")]
    CalculationOutOfBounds,

    #[msg("Emergency pause is active")]
    EmergencyPaused,
    
    #[msg("Unauthorized: caller is not portfolio manager")]
    UnauthorizedManager,
    
    #[msg("Strategy ID cannot be default pubkey")]
    InvalidStrategyId,
    
    #[msg("Strategy not found or invalid")]
    StrategyNotFound,
    
    #[msg("Strategy is not in active status")]
    StrategyNotActive,
    
    #[msg("Performance metrics are stale, update required")]
    StalePerformanceMetrics,
    
    #[msg("Invalid performance score for calculation")]
    InvalidPerformanceScore,
    
    #[msg("Duplicate strategy in allocation")]
    DuplicateStrategy,
    
    #[msg("Total allocations exceed available capital")]
    AllocationTotalExceeded,

    #[msg("Cannot rebalance: minimum interval not elapsed")]
    RebalanceIntervalNotElapsed,

    #[msg("Insufficient strategies for rebalancing (minimum 2 required)")]
    InsufficientStrategies,

    #[msg("Too many strategies for single operation (max 10)")]
    TooManyStrategies,
}


