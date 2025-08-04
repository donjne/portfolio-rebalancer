use super::*;

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug, InitSpace)]
pub enum ProtocolType {
    StableLending { 
        /// Solend pool identifier
        pool_id: Pubkey,                   
        /// Pool utilization in basis points
        utilization: u16,                 
        /// Reserve account address
        reserve_address: Pubkey,         
    },  
    
    YieldFarming { 
        /// Orca pair identifier
        pair_id: Pubkey,               
        /// Reward boost (1-10x)
        reward_multiplier: u8,      
        /// Token A mint address
        token_a_mint: Pubkey,            
        /// Token B mint address
        token_b_mint: Pubkey,        
        /// Pool fee in basis points
        fee_tier: u16,              
    },  
    
    LiquidStaking { 
        /// Marinade validator
        validator_id: Pubkey,            
        /// Validator commission (basis points)
        commission: u16,            
        /// Stake pool address
        stake_pool: Pubkey,          
        /// Unstaking delay in epochs
        unstake_delay: u32,            
    },  
}

impl ProtocolType {
    pub fn validate(&self) -> Result<()> {
        match self {
            ProtocolType::StableLending { pool_id, utilization, reserve_address } => {
                require!(*pool_id != Pubkey::default(), crate::errors::RebalancerError::InvalidPoolId);
                require!(*reserve_address != Pubkey::default(), crate::errors::RebalancerError::InvalidReserveAddress);
                require!(*utilization <= 10000, crate::errors::RebalancerError::InvalidUtilization);
                Ok(())
            },
            ProtocolType::YieldFarming { 
                pair_id, reward_multiplier, token_a_mint, token_b_mint, fee_tier 
            } => {
                require!(*pair_id != Pubkey::default(), crate::errors::RebalancerError::InvalidPairId);
                require!(*token_a_mint != Pubkey::default(), crate::errors::RebalancerError::InvalidTokenMint);
                require!(*token_b_mint != Pubkey::default(), crate::errors::RebalancerError::InvalidTokenMint);
                require!(*token_a_mint != *token_b_mint, crate::errors::RebalancerError::DuplicateTokenMints);
                require!(*reward_multiplier >= 1 && *reward_multiplier <= 10, crate::errors::RebalancerError::InvalidRewardMultiplier);
                require!(*fee_tier <= 1000, crate::errors::RebalancerError::InvalidFeeTier);
                Ok(())
            },
            ProtocolType::LiquidStaking { 
                validator_id, commission, stake_pool, unstake_delay 
            } => {
                require!(*validator_id != Pubkey::default(), crate::errors::RebalancerError::InvalidValidatorId);
                require!(*stake_pool != Pubkey::default(), crate::errors::RebalancerError::InvalidStakePool);
                require!(*commission <= 1000, crate::errors::RebalancerError::InvalidCommission);
                require!(*unstake_delay <= 50, crate::errors::RebalancerError::InvalidUnstakeDelay);
                Ok(())
            },
        }
    }
    
    pub fn get_protocol_name(&self) -> &'static str {
        match self {
            ProtocolType::StableLending { .. } => "Stable Lending",
            ProtocolType::YieldFarming { .. } => "Yield Farming",
            ProtocolType::LiquidStaking { .. } => "Liquid Staking",
        }
    }
    
    pub fn get_expected_tokens(&self) -> Vec<Pubkey> {
        match self {
            ProtocolType::StableLending { reserve_address, .. } => {
                vec![*reserve_address]
            },
            ProtocolType::YieldFarming { token_a_mint, token_b_mint, .. } => {
                vec![*token_a_mint, *token_b_mint]
            },
            ProtocolType::LiquidStaking { stake_pool, .. } => {
                vec![*stake_pool]
            },
        }
    }
    
    pub fn validate_balance_constraints(&self, balance: u64) -> Result<()> {
        match self {
            ProtocolType::StableLending { .. } => {
                // Minimum 0.1 SOL for lending protocols
                require!(balance >= 100_000_000, crate::errors::RebalancerError::InsufficientBalance);
            },
            ProtocolType::YieldFarming { .. } => {
                // Minimum 0.5 SOL for LP positions
                require!(balance >= 500_000_000, crate::errors::RebalancerError::InsufficientBalance);
            },
            ProtocolType::LiquidStaking { .. } => {
                // Minimum 1 SOL for staking, epoch requirements
                require!(balance >= 1_000_000_000, crate::errors::RebalancerError::InsufficientBalance);
            },
        }
        Ok(())
    }
}