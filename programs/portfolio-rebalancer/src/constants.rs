use super::*;

/// Basis points constants for precise percentage calculations
pub const BASIS_POINTS_MAX: u64 = 10000; // 100.00%
pub const PERCENTAGE_PRECISION: u64 = 10000; // 4 decimal places

/// Fixed point math for financial calculations
pub const PRICE_PRECISION: u64 = 1_000_000; // 6 decimal places for price
pub const BALANCE_PRECISION: u64 = 1_000_000_000; // 9 decimal places for lamports

/// Performance scoring constants
pub const YIELD_WEIGHT_BPS: u64 = 4500;        // 45% weight for yield
pub const BALANCE_WEIGHT_BPS: u64 = 3500;      // 35% weight for balance
pub const VOLATILITY_WEIGHT_BPS: u64 = 2000;   // 20% weight for inverse volatility

/// Normalization bounds
pub const MAX_YIELD_RATE_BPS: u64 = 50000;     // 500% max yield
pub const MIN_BALANCE_LAMPORTS: u64 = 100_000_000;    // 0.1 SOL minimum
pub const MAX_BALANCE_LAMPORTS: u64 = 100_000_000_000; // 100 SOL maximum
pub const MAX_VOLATILITY_SCORE: u32 = 10000;   // 100% max volatility

/// Logarithmic scaling constants for balance normalization
pub const LOG_SCALE_FACTOR: u64 = 1000;
pub const LOG_BASE_E: f64 = 2.718281828459045;

/// Constants for extraction calculations
pub const RENT_RESERVE_LAMPORTS: u64 = 10_000_000; // 0.01 SOL reserved for rent
pub const MIN_EXTRACTION_LAMPORTS: u64 = 50_000_000; // 0.05 SOL minimum extraction
pub const SLIPPAGE_TOLERANCE_BPS: u64 = 50; // 0.5% slippage allowance
pub const PROTOCOL_FEE_BPS: u64 = 30; // 0.3% protocol fee
pub const IMMEDIATE_UNSTAKE_PENALTY_BPS: u64 = 200; // 2% penalty for immediate unstaking

/// Capital allocation optimization constants
pub const MAX_SINGLE_STRATEGY_BPS: u64 = 4000;    // 40% max to single strategy
pub const MIN_SINGLE_STRATEGY_BPS: u64 = 100;     // 1% minimum allocation
pub const PLATFORM_FEE_BPS: u64 = 50;             // 0.5% platform fee
pub const MANAGER_FEE_BPS: u64 = 150;             // 1.5% manager fee
pub const RISK_TOLERANCE_BPS: u64 = 8000;         // 80% risk tolerance (conservative)

/// Risk adjustment multiplier range
pub const MIN_RISK_MULTIPLIER: u32 = 5000;  // 50% minimum allocation
pub const MAX_RISK_MULTIPLIER: u32 = 15000; // 150% maximum allocation
