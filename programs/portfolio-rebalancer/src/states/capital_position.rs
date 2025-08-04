use super::*;

#[derive(InitSpace)]
#[account]
pub struct CapitalPosition {
    /// Reference to strategy
    pub strategy_id: Pubkey,              
    /// Token A quantity
    pub token_a_amount: u64,              
    /// Token B quantity (0 for single asset)
    pub token_b_amount: u64,            
    /// LP tokens held
    pub lp_tokens: u64,                 
    /// LP tokens under platform control
    pub platform_controlled_lp: u64,     
    /// Position classification
    pub position_type: PositionType,     
    /// Entry price token A (6 decimals)
    pub entry_price_a: u64,               
    /// Entry price token B (6 decimals)
    pub entry_price_b: u64,            
    /// Last position update
    pub last_rebalance: i64,           
    /// Accumulated fees in position
    pub accrued_fees: u64,              
    /// IL tracking, can be negative
    pub impermanent_loss: i64,            
    /// PDA bump seed
    pub bump: u8,                      
}


#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug, InitSpace)]
pub enum PositionType {
    SingleAsset,
    LiquidityPair,
    StakedPosition,
}