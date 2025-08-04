use super::*;

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug)]
pub struct CapitalAllocation {
    pub strategy_id: Pubkey,
    pub amount: u64,
    pub allocation_type: AllocationType,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug)]
pub enum AllocationType {
    TopPerformer,
    RiskDiversification,
    ManagerIncentive,
    PlatformFee,
}