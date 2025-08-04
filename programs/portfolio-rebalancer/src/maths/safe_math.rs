use super::*;

pub trait SafeMath<T>: Sized {
    fn safe_add(self, rhs: Self) -> Result<Self>;
    fn safe_mul(self, rhs: Self) -> Result<Self>;
    fn safe_div(self, rhs: Self) -> Result<Self>;
    fn safe_sub(self, rhs: Self) -> Result<Self>;
    fn safe_pow(self, exp: u32) -> Result<Self>;
}

macro_rules! checked_impl {
    ($t:ty) => {
        impl SafeMath<$t> for $t {
            #[inline(always)]
            fn safe_add(self, v: $t) -> Result<$t> {
                match self.checked_add(v) {
                    Some(result) => Ok(result),
                    None => {
                        let caller = Location::caller();
                        msg!("Math overflow in addition at {}:{}", caller.file(), caller.line());
                        Err(RebalancerError::MathematicalOverflow.into())
                    }
                }
            }

            #[inline(always)]
            fn safe_sub(self, v: $t) -> Result<$t> {
                match self.checked_sub(v) {
                    Some(result) => Ok(result),
                    None => {
                        let caller = Location::caller();
                        msg!("Math underflow in subtraction at {}:{}", caller.file(), caller.line());
                        Err(RebalancerError::MathematicalUnderflow.into())
                    }
                }
            }

            #[inline(always)]
            fn safe_mul(self, v: $t) -> Result<$t> {
                match self.checked_mul(v) {
                    Some(result) => Ok(result),
                    None => {
                        let caller = Location::caller();
                        msg!("Math overflow in multiplication at {}:{}", caller.file(), caller.line());
                        Err(RebalancerError::MathematicalOverflow.into())
                    }
                }
            }

            #[inline(always)]
            fn safe_div(self, v: $t) -> Result<$t> {
                if v == 0 {
                    let caller = Location::caller();
                    msg!("Division by zero at {}:{}", caller.file(), caller.line());
                    return Err(RebalancerError::DivisionByZero.into());
                }
                match self.checked_div(v) {
                    Some(result) => Ok(result),
                    None => {
                        let caller = Location::caller();
                        msg!("Math error in division at {}:{}", caller.file(), caller.line());
                        Err(RebalancerError::MathematicalOverflow.into())
                    }
                }
            }

            #[inline(always)]
            fn safe_pow(self, exp: u32) -> Result<$t> {
                match self.checked_pow(exp) {
                    Some(result) => Ok(result),
                    None => {
                        let caller = Location::caller();
                        msg!("Math overflow in power operation at {}:{}", caller.file(), caller.line());
                        Err(RebalancerError::MathematicalOverflow.into())
                    }
                }
            }
        }
    };
}

checked_impl!(u8);
checked_impl!(u16);
checked_impl!(u32);
checked_impl!(u64);
checked_impl!(u128);
checked_impl!(i8);
checked_impl!(i16);
checked_impl!(i32);
checked_impl!(i64);
checked_impl!(i128);
checked_impl!(usize);