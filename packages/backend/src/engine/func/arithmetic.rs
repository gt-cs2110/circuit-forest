use std::cmp::Ordering;

use crate::bitarr;
use crate::bitarray::{NotTwoValuedErr, ShiftType};
use crate::engine::CircuitGraphMap;
use crate::engine::func::{BitSize, Component, PortProperties, PortType, PortUpdate, RunContext, port_list};
use crate::{bitarray::BitArray, bitarray::BitState};

/// Parses a set of inputs, returning the results of each port.
/// 
/// This returns an error if any inputs are unknown.
/// If any inputs are tristate, the corresponding input is None.
/// Otherwise, this returns the bitvalue for each input.
fn parse_args<const N: usize>(ports: &[BitArray]) -> Result<[Option<u64>; N], NotTwoValuedErr> {
    // heh
    fn trystate(a: BitArray) -> Result<Option<u64>, NotTwoValuedErr> {
        match u64::try_from(a) {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.is_imped() => Ok(None),
            Err(e) => Err(e)
        }
    }

    let mut out = [None; N];
    for (out, &inp) in std::iter::zip(&mut out, ports) {
        *out = trystate(inp)?;
    }
    Ok(out)
}

/// Extends number of given bitsize to a full 64-bit signed integer.
fn sign_extend_64(n: u64, bitsize: u8) -> i64 {
    let shift = u64::BITS - u32::from(bitsize);
    
    n.cast_signed()
        .wrapping_shl(shift)
        .wrapping_shr(shift)
}
/// Extends number of given bitsize to a full 128-bit signed integer.
fn sign_extend_128(n: u128, bitsize: u8) -> i128 {
    let shift = u128::BITS - u32::from(bitsize);
    
    n.cast_signed()
        .wrapping_shl(shift)
        .wrapping_shr(shift)
}

/// An adder component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Adder {
    bitsize: BitSize
}
impl Adder {
    /// Creates a new instance of the Adder with specified bitsize.
    pub fn new(bitsize: u8) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
        }
    }
}
impl Component for Adder {
    fn ports(&self, _: &CircuitGraphMap) -> Vec<PortProperties> {
        port_list(&[
            // inputs A and B for Adder
            (PortProperties { ty: PortType::Input, bitsize: self.bitsize.get() }, 2),
            // Carry In Bit
            (PortProperties { ty: PortType::Input, bitsize: 1}, 1),
            // Carry Out Bit
            (PortProperties { ty: PortType::Output, bitsize: 1}, 1),
            // output
            (PortProperties { ty: PortType::Output, bitsize: self.bitsize.get() }, 1),
        ])
    }

    fn run_inner(&self, ctx: RunContext<'_>) -> Vec<PortUpdate> {
        // inputs: A[n], B[n], Cin[1]
        // - Cin represents the carry in from the right
        // outputs: Cout[1], S[n]
        // - Cout represents the carry out to the left
        //
        // If any of A, B, cin are X, then all outputs are X
        // If any of A, B are Z, then it is all Z
        // If cin is Z, treat as 0
        let (a, b, cin) = match parse_args(ctx.new_ports) {
            Ok([Some(a), Some(b), cin]) => (a, b, cin),
            Ok(_) => return vec![
                PortUpdate { index: 3, value: bitarr![Z] },
                PortUpdate { index: 4, value: bitarr![Z; self.bitsize.get()] },
            ],
            Err(_) => return vec![
                PortUpdate { index: 3, value: bitarr![X] },
                PortUpdate { index: 4, value: bitarr![X; self.bitsize.get()] },
            ]
        };
        let cin = cin.unwrap_or(0);

        let (sum, cout) = a.carrying_add(b, cin & 1 != 0);
        match self.bitsize.get() {
            64.. => vec![
                PortUpdate { index: 3, value: BitArray::from(cout) },
                PortUpdate { index: 4, value: BitArray::from(sum) }
            ],
            _ => {
                let cout = sum & (1 << self.bitsize.get()) != 0;
                vec![
                    PortUpdate { index: 3, value: BitArray::from(cout) },
                    PortUpdate { index: 4, value: BitArray::from_bits(sum, self.bitsize.get()) }
                ]
            }
        }
    }
}

/// A subtractor component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Subtractor {
    bitsize: BitSize
}
impl Subtractor {
    /// Creates a new instance of the Subtractor with specified bitsize.
    pub fn new(bitsize: u8) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
        }
    }
}
impl Component for Subtractor {
    fn ports(&self, _: &CircuitGraphMap) -> Vec<PortProperties> {
        port_list(&[
            // inputs A and B for Subtractor
            (PortProperties { ty: PortType::Input, bitsize: self.bitsize.get() }, 2),
            // Borrow In Bit
            (PortProperties { ty: PortType::Input, bitsize: 1}, 1),
            // Borrow Out Bit
            (PortProperties { ty: PortType::Output, bitsize: 1}, 1),
            // output
            (PortProperties { ty: PortType::Output, bitsize: self.bitsize.get() }, 1),
        ])
    }

    fn run_inner(&self, ctx: RunContext<'_>) -> Vec<PortUpdate> {
        // inputs: A[n], B[n], Bin[1]
        // - Bin represents the borrow out from the right
        // outputs: Bout[1], S[n]
        // - Bout represents the borrow out to the left
        //
        // If any of A, B, cin are X, then all outputs are X
        // If any of A, B are Z, then it is all Z
        // If cin is Z, treat as 0
        let (a, b, bin) = match parse_args(ctx.new_ports) {
            Ok([Some(a), Some(b), bin]) => (a, b, bin),
            Ok(_) => return vec![
                PortUpdate { index: 3, value: bitarr![Z] },
                PortUpdate { index: 4, value: bitarr![Z; self.bitsize.get()] },
            ],
            Err(_) => return vec![
                PortUpdate { index: 3, value: bitarr![X] },
                PortUpdate { index: 4, value: bitarr![X; self.bitsize.get()] },
            ]
        };
        let bin = bin.unwrap_or(0);

        let (diff, bout) = a.borrowing_sub(b, bin & 1 != 0);
        match self.bitsize.get() {
            64.. => vec![
                PortUpdate { index: 3, value: BitArray::from(bout) },
                PortUpdate { index: 4, value: BitArray::from(diff) }
            ],
            _ => {
                let bout = diff & (1 << self.bitsize.get()) != 0;
                vec![
                    PortUpdate { index: 3, value: BitArray::from(bout) },
                    PortUpdate { index: 4, value: BitArray::from_bits(diff, self.bitsize.get()) }
                ]
            }
        }
    }
}


/// A multiplier component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Multiplier {
    bitsize: BitSize,
    signedness: SignType
}
impl Multiplier {
    /// Creates a new instance of the Multiplier with specified bitsize.
    pub fn new(bitsize: u8, signedness: SignType) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            signedness
        }
    }
}
impl Component for Multiplier {
    fn ports(&self, _: &CircuitGraphMap) -> Vec<PortProperties> {
        port_list(&[
            /*
                [0] = A,
                [1] = B,
                [2] = Carry In
                [3] = Out
                [4] = Carry Out / Upper Bits
             */
            // Inputs
            (PortProperties { ty: PortType::Input, bitsize: self.bitsize.get() }, 3),
            // Outputs
            (PortProperties { ty: PortType::Output, bitsize: self.bitsize.get() }, 2),
        ])
    }

    fn run_inner(&self, ctx: RunContext<'_>) -> Vec<PortUpdate> {
        // inputs: A[n], B[n], Cin[n]
        // - Cin represents the carry in from the right
        // outputs: Prod[n], Cout[n]
        // - Cout represents the carry out to the left
        //
        // If any of A, B, cin are X, then all outputs are X
        // If any of A, B are Z, then it is all Z
        // If cin is Z, treat as 0
        let (a, b, cin) = match parse_args(ctx.new_ports) {
            Ok([Some(a), Some(b), cin]) => (a, b, cin),
            Ok(_) => return vec![
                PortUpdate { index: 3, value: bitarr![Z; self.bitsize.get()] },
                PortUpdate { index: 4, value: bitarr![Z; self.bitsize.get()] },
            ],
            Err(_) => return vec![
                PortUpdate { index: 3, value: bitarr![X; self.bitsize.get()] },
                PortUpdate { index: 4, value: bitarr![X; self.bitsize.get()] },
            ]
        };
        let cin = cin.unwrap_or(0);

        match (self.bitsize.get(), self.signedness) {
            (64.., SignType::Unsigned) => {
                let (prod, cout) = a.carrying_mul(b, cin);
                vec![
                    PortUpdate { index: 3, value: BitArray::from(prod) },
                    PortUpdate { index: 4, value: BitArray::from(cout) },
                ]
            },
            (..64, SignType::Unsigned) => {
                let (prod_lo, prod_hi) = a.carrying_mul(b, cin);
                let full_prod = (u128::from(prod_hi) << 64) | u128::from(prod_lo);
                let mask = (1u128 << self.bitsize.get()) - 1;

                let prod = (full_prod & mask) as u64;
                let cout = ((full_prod >> self.bitsize.get()) & mask) as u64;
                vec![
                    PortUpdate { index: 3, value: BitArray::from_bits(prod, self.bitsize.get()) },
                    PortUpdate { index: 4, value: BitArray::from_bits(cout, self.bitsize.get()) },
                ]
            },
            (_, SignType::TwosComplement) => {
                let full_prod = sign_extend_128(u128::from(a), self.bitsize.get())
                    .wrapping_mul(sign_extend_128(u128::from(b), self.bitsize.get()))
                    .wrapping_add(sign_extend_128(u128::from(cin), self.bitsize.get()));
                let mask = (1i128 << self.bitsize.get()) - 1;

                let prod = (full_prod & mask) as u64;
                let cout = ((full_prod >> self.bitsize.get()) & mask) as u64;
                vec![
                    PortUpdate { index: 3, value: BitArray::from_bits(prod, self.bitsize.get()) },
                    PortUpdate { index: 4, value: BitArray::from_bits(cout, self.bitsize.get()) },
                ]
            }
        }
    }
}

/// A Divider component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Divider {
    bitsize: BitSize,
    signedness: SignType
}
impl Divider {
    /// Creates a new instance of the Divider with specified bitsize.
    pub fn new(bitsize: u8, signedness: SignType) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            signedness
        }
    }
}
impl Component for Divider {
    fn ports(&self, _: &CircuitGraphMap) -> Vec<PortProperties> {
        port_list(&[
            /*
                [0] = A (lo),
                [1] = B,
                [2] = A (hi),
                [3] = Quotient
                [4] = Remainder
             */
            // Inputs
            (PortProperties { ty: PortType::Input, bitsize: self.bitsize.get() }, 3),
            // Outputs
            (PortProperties { ty: PortType::Output, bitsize: self.bitsize.get() }, 2),
        ])
    }

    fn run_inner(&self, ctx: RunContext<'_>) -> Vec<PortUpdate> {
        // inputs: A_lo[n], B[n], A_hi[n]
        // outputs: Q[n], R[n]
        //
        // If any of A, B, cin are X, then all outputs are X
        // If any of A, B are Z, then it is all Z
        // If cin is Z, treat as 0
        // If B is 0, return A
        let (a_lo, b, a_hi) = match parse_args(ctx.new_ports) {
            Ok([Some(a), Some(b), cin]) => (a, b, cin),
            Ok(_) => return vec![
                PortUpdate { index: 3, value: bitarr![Z; self.bitsize.get()] },
                PortUpdate { index: 4, value: bitarr![Z; self.bitsize.get()] },
            ],
            Err(_) => return vec![
                PortUpdate { index: 3, value: bitarr![X; self.bitsize.get()] },
                PortUpdate { index: 4, value: bitarr![X; self.bitsize.get()] },
            ]
        };
        match (b, self.signedness) {
            // Div by zero, just let it be div by 1
            (0, _) => {
                vec![
                    PortUpdate { index: 3, value: BitArray::from_bits(a_lo, self.bitsize.get()) },
                    PortUpdate { index: 4, value: BitArray::from_bits(0, self.bitsize.get()) },
                ]
            }
            (_, SignType::Unsigned) => {
                let a_hi = a_hi.unwrap_or(0); // ZEXT
                let a = (u128::from(a_hi) << self.bitsize.get()) | u128::from(a_lo);
                let b = u128::from(b);

                vec![
                    PortUpdate { index: 3, value: BitArray::from_bits((a / b) as u64, self.bitsize.get()) },
                    PortUpdate { index: 4, value: BitArray::from_bits((a % b) as u64, self.bitsize.get()) },
                ]
            }
            (_, SignType::TwosComplement) => {
                let sa = match a_hi {
                    // a_hi concat a_lo
                    Some(a_hi) => sign_extend_128({
                       (u128::from(a_hi) << self.bitsize.get()) | u128::from(a_lo)
                    }, self.bitsize.get() * 2),

                    // a_lo, sign extended
                    None => sign_extend_128(u128::from(a_lo), self.bitsize.get()),
                };
                let sb = sign_extend_128(u128::from(b), self.bitsize.get());

                let div = sa.wrapping_div(sb);
                let rem = sa.wrapping_rem(sb);
                vec![
                    PortUpdate { index: 3, value: BitArray::from_bits(div as u64, self.bitsize.get()) },
                    PortUpdate { index: 4, value: BitArray::from_bits(rem as u64, self.bitsize.get()) },
                ]
            }
        }
    }
}

/// A negator component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Negator {
    bitsize: BitSize
}
impl Negator {
    /// Creates a new instance of the negator with specified bitsize.
    pub fn new(bitsize: u8) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
        }
    }
}
impl Component for Negator {
    fn ports(&self, _: &CircuitGraphMap) -> Vec<PortProperties> {
        port_list(&[
            // Input
            (PortProperties { ty: PortType::Input, bitsize: self.bitsize.get() }, 1),
            // Output
            (PortProperties { ty: PortType::Output, bitsize: self.bitsize.get() }, 1),
        ])
    }

    fn run_inner(&self, ctx: RunContext<'_>) -> Vec<PortUpdate> {
        let inp = match u64::try_from(ctx.new_ports[0]) {
            Ok(val) => val,
            Err(e) => return vec![PortUpdate {
                index: 1,
                value: BitArray::repeat(e.bit_state(), self.bitsize.get())
            }]
        };

        let out = BitArray::from_bits(inp.wrapping_neg(), self.bitsize.get());
        vec![PortUpdate { index: 1, value: out }]
    }
}

/// Signedness for integers, used for certain operations that differ between signedness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SignType {
    /// Two's complement.
    TwosComplement,
    /// Unsigned.
    Unsigned
}

/// A Comparator component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Comparator {
    bitsize: BitSize,
    signedness: SignType

}
impl Comparator {
    /// Creates a new instance of the comparator with specified bitsize.
    pub fn new(bitsize: u8, signedness: SignType) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            signedness
        }
    }
}
impl Component for Comparator {
    fn ports(&self, _: &CircuitGraphMap) -> Vec<PortProperties> {
        port_list(&[
            // Input
            (PortProperties { ty: PortType::Input, bitsize: self.bitsize.get() }, 2),
            /*
                [2] = <
                [3] = =
                [4] = >
             */ 
            (PortProperties { ty: PortType::Output, bitsize: 1 }, 3),
        ])
    }

    fn run_inner(&self, ctx: RunContext<'_>) -> Vec<PortUpdate> {
        let [a, b] = match parse_args(ctx.new_ports) {
            Ok([Some(a), Some(b)]) => [a, b],
            Ok(_) => return vec![
                PortUpdate { index: 2, value: bitarr![Z] },
                PortUpdate { index: 3, value: bitarr![Z] },
                PortUpdate { index: 4, value: bitarr![Z] },
            ],
            Err(_) => return vec![
                PortUpdate { index: 2, value: bitarr![X] },
                PortUpdate { index: 3, value: bitarr![X] },
                PortUpdate { index: 4, value: bitarr![X] },
            ]
        };

        let cmp = match self.signedness {
            SignType::TwosComplement => sign_extend_64(a, self.bitsize.get()).cmp(&sign_extend_64(b, self.bitsize.get())),
            SignType::Unsigned => a.cmp(&b),
        };
        vec![
            PortUpdate { index: 2, value: BitArray::from(cmp == Ordering::Less) },
            PortUpdate { index: 3, value: BitArray::from(cmp == Ordering::Equal) },
            PortUpdate { index: 4, value: BitArray::from(cmp == Ordering::Greater) },
        ]
    }
}

/// Extension type for bit extender
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ExtensionType {
    /// pad with 0
    Zero,
    /// pad with 1
    One,
    /// pad with MSB of input
    Sign,  
}

/// A Bit-Extender component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct BitExtender {
    in_bitsize: BitSize,
    out_bitsize: BitSize,
    ext_type: ExtensionType
}
impl BitExtender {
    /// Creates a new instance of the bitextender with specified bitsize.
    pub fn new(in_bitsize: u8, out_bitsize: u8, ext_type: ExtensionType) -> Self {
        Self {
            in_bitsize: BitSize::new_clamped(in_bitsize),
            out_bitsize: BitSize::new_clamped(out_bitsize),
            ext_type
        }
    }
}
impl Component for BitExtender {
    fn ports(&self, _: &CircuitGraphMap) -> Vec<PortProperties> {
        port_list(&[
            // Input
            (PortProperties { ty: PortType::Input, bitsize: self.in_bitsize.get() }, 1),
            // Output
            (PortProperties { ty: PortType::Output, bitsize: self.out_bitsize.get() }, 1),
        ])
    }

    fn run_inner(&self, ctx: RunContext<'_>) -> Vec<PortUpdate> {
        let fill = match self.ext_type {
            ExtensionType::Zero => BitState::Low,
            ExtensionType::One => BitState::High,
            ExtensionType::Sign => ctx.new_ports[0].get(ctx.new_ports[0].len() - 1).unwrap(),
        };
        let value = ctx.new_ports[0].resize(self.out_bitsize.get(), fill);

        vec![PortUpdate { index: 1, value }]
    }
}

/// A Shifter component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Shifter {
    bitsize: BitSize,
    shift_type: ShiftType
}
impl Shifter {
    /// Creates a new instance of the Shifter with specified bitsize.
    pub fn new(bitsize: u8, shift_type: ShiftType) -> Self {
        let bitsize = BitSize::new_clamped(bitsize);
        Self {
            bitsize,
            shift_type
        }
    }

    /// Gets the bitsize of the shift parameter.
    pub fn shift_bitsize(self) -> u8 {
        // ilog2 ceil
        // doesn't exist in stdlib so we're just gonna hardcode it lol
        match self.bitsize.get() {
            0..=2   => 1,
            3..=4   => 2,
            5..=8   => 3,
            9..=16  => 4,
            17..=32 => 5,
            _ => 6,
        }
    }
}
impl Component for Shifter {
    fn ports(&self, _: &CircuitGraphMap) -> Vec<PortProperties> {
        port_list(&[
            // Input
            (PortProperties { ty: PortType::Input, bitsize: self.bitsize.get() }, 1),
            // Shift
            (PortProperties { ty: PortType::Input, bitsize: self.shift_bitsize() }, 1),
            // Output
            (PortProperties { ty: PortType::Output, bitsize: self.bitsize.get() }, 1),
        ])
    }

    fn run_inner(&self, ctx: RunContext<'_>) -> Vec<PortUpdate> {
        let a = ctx.new_ports[0];
        let Ok(b) = u64::try_from(ctx.new_ports[1]) else {
            return vec![PortUpdate { index: 2, value: bitarr![X; self.bitsize.get()] }]
        };
        
        vec![PortUpdate { index: 2, value: a.shift(b as u32, self.shift_type) }]
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::{bitarr};
    #[test]
    fn test_adder_exhaustive() {
        let adder = Adder::new(4); // 4-bit adder

        // Iterate over all 4-bit values for A and B
        for a in 0..16 {
            for b in 0..16 {
                for cin in 0..=1 {
                    // Convert to little-endian
                    let in_a = BitArray::from_bits(a, 4);
                    let in_b = BitArray::from_bits(b, 4);
                    let cin_ba = BitArray::from_bits(cin, 1);

                    let old_ports = &[
                        bitarr![Z; 4], // A
                        bitarr![Z; 4], // B
                        bitarr![Z],    // Cin
                        bitarr![Z],    // Cout
                        bitarr![Z; 4], // Sum
                    ];

                    let updates = adder.run(RunContext {
                        graphs: &Default::default(),
                        old_ports,
                        new_ports: &[
                            in_a,
                            in_b,
                            cin_ba,
                            bitarr![Z],    // Cout placeholder
                            bitarr![Z; 4], // Sum placeholder
                        ],
                        inner_state: None,
                    });

                    // Compute expected sum and carry-out
                    let total = a + b + cin;
                    let expected_sum = BitArray::from_bits(total & 0b1111, 4);
                    let expected_cout = BitArray::from_bits((total >> 4) & 0b1, 1);

                    assert_eq!(
                        updates,
                        vec![
                            PortUpdate { index: 3, value: expected_cout },
                            PortUpdate { index: 4, value: expected_sum }
                        ],
                        "Adder failed for A={:04b}, B={:04b}, Cin={cin}",
                        a & 0xF, b & 0xF
                    );
                }
            }
        }
    }

    #[test]
    fn test_subtractor_exhaustive() {
        let subtractor = Subtractor::new(4); // 4-bit subtractor

        // Iterate over all 4-bit values for A and B
        for a in 0..16 {
            for b in 0..16 {
                for cin in 0..=1 {
                    // Convert to little-endian
                    let in_a = BitArray::from_bits(a, 4);
                    let in_b = BitArray::from_bits(b, 4);
                    let cin_ba = BitArray::from_bits(cin, 1);

                    let old_ports = &[
                        bitarr![Z; 4], // A
                        bitarr![Z; 4], // B
                        bitarr![Z],    // Cin
                        bitarr![Z],    // Cout
                        bitarr![Z; 4], // Sum
                    ];

                    let updates = subtractor.run(RunContext {
                        graphs: &Default::default(),
                        old_ports,
                        new_ports: &[
                            in_a,
                            in_b,
                            cin_ba,
                            bitarr![Z],    // Cout placeholder
                            bitarr![Z; 4], // Sum placeholder
                        ],
                        inner_state: None,
                    });

                    // Compute expected sum and carry-out
                    let total = a.cast_signed() - b.cast_signed() - cin.cast_signed();
                    let expected_sum = BitArray::from_bits(total.cast_unsigned() & 0b1111, 4);
                    let expected_cout = if total < 0 {
                        BitArray::from_bits(1, 1)
                    } else {
                        BitArray::from_bits(0, 1)
                    };

                    assert_eq!(
                        updates,
                        vec![
                            PortUpdate { index: 3, value: expected_cout },
                            PortUpdate { index: 4, value: expected_sum }
                        ],
                        "Subtractor failed for A={:04b}, B={:04b}, Cin={cin}",
                        a & 0xF, b & 0xF
                    );
                }
            }
        }     
            
    }

    #[test]
    fn test_multiplier_unsigned_exhaustive() {
        let multiplier = Multiplier::new(4, SignType::Unsigned); // 4-bit multiplier

        // Iterate over all 4-bit values for A, B, cin
        for a in 0..16 {
            for b in 0..16 {
                for cin in 0..16 {
                    // Convert to little-endian
                    let in_a = BitArray::from_bits(a, 4);
                    let in_b = BitArray::from_bits(b, 4);
                    let cin_ba = BitArray::from_bits(cin, 4);

                    let old_ports = &[bitarr![Z; 4]; 5];

                    let updates = multiplier.run(RunContext {
                        graphs: &Default::default(),
                        old_ports,
                        new_ports: &[
                            in_a,
                            in_b,
                            cin_ba,
                            bitarr![Z; 4], // Out placeholder
                            bitarr![Z; 4], // Upper Bits placeholder
                        ],
                        inner_state: None,
                    });

                    // Compute expected upper and lower bits
                    let total = a * b + cin;
                    let lower_bits = BitArray::from_bits(total & 0b1111, 4);
                    let upper_bits = BitArray::from_bits((total >> 4) & 0b1111, 4);

                    assert_eq!(
                        updates,
                        vec![
                            PortUpdate { index: 3, value: lower_bits },
                            PortUpdate { index: 4, value: upper_bits }
                        ],
                        "Multiplier failed for A={:04b}, B={:04b}, Cin={:04b}",
                        a & 0xF, b & 0xF, cin & 0xF
                    );
                }
            }
        }
    }

    #[test]
    fn test_multiplier_2c_exhaustive() {
        let multiplier = Multiplier::new(4, SignType::TwosComplement); // 4-bit multiplier

        // Iterate over all 4-bit values for A, B, cin
        for a in -8..7i64 {
            for b in -8..7i64 {
                for cin in -8..7i64 {
                    // Convert to little-endian
                    let in_a = BitArray::from_bits(a.cast_unsigned(), 4);
                    let in_b = BitArray::from_bits(b.cast_unsigned(), 4);
                    let cin_ba = BitArray::from_bits(cin.cast_unsigned(), 4);

                    let old_ports = &[bitarr![Z; 4]; 5];

                    let updates = multiplier.run(RunContext {
                        graphs: &Default::default(),
                        old_ports,
                        new_ports: &[
                            in_a,
                            in_b,
                            cin_ba,
                            bitarr![Z; 4], // Out placeholder
                            bitarr![Z; 4], // Upper Bits placeholder
                        ],
                        inner_state: None,
                    });

                    // Compute expected upper and lower bits
                    let total = a * b + cin;
                    let lower_bits = BitArray::from_bits(total.cast_unsigned() & 0b1111, 4);
                    let upper_bits = BitArray::from_bits((total.cast_unsigned() >> 4) & 0b1111, 4);

                    assert_eq!(
                        updates,
                        vec![
                            PortUpdate { index: 3, value: lower_bits },
                            PortUpdate { index: 4, value: upper_bits }
                        ],
                        "Multiplier failed for A={:04b}, B={:04b}, Cin={:04b}",
                        a & 0xF, b & 0xF, cin & 0xF
                    );
                }
            }
        }
    }


    #[test]
    fn test_divider_unsigned_exhaustive() {
        let divider = Divider::new(4, SignType::Unsigned); // 4-bit Divider

        // Iterate over all 8-bit values of A and 4-bit values of B
        for a in 0..256 {
            for b in 0..16 {
                let a_hi = (a >> 4) & 0xF;
                let a_lo = a & 0xF;
                // Convert to little-endian
                let in_a_hi = BitArray::from_bits(a_hi, 4);
                let in_a_lo = BitArray::from_bits(a_lo, 4);
                let in_b = BitArray::from_bits(b, 4);

                let old_ports = &[bitarr![Z; 4]; 5];

                let updates = divider.run(RunContext {
                    graphs: &Default::default(),
                    old_ports,
                    new_ports: &[
                        in_a_lo,
                        in_b,
                        in_a_hi,
                        bitarr![Z; 4], // Quotient placeholder
                        bitarr![Z; 4], // Remainder placeholder
                    ],
                    inner_state: None,
                });

                // Compute expected quotient and remainder
                let quotient = match b {
                    0 => in_a_lo,
                    _ => BitArray::from_bits((a / b) & 0b1111, 4)
                };

                let remainder = match b {
                    0 => bitarr![0; 4],
                    _ => BitArray::from_bits((a % b) & 0b1111, 4)
                };

                assert_eq!(
                    updates,
                    vec![
                        PortUpdate { index: 3, value: quotient },
                        PortUpdate { index: 4, value: remainder }
                    ],
                    "Divider failed for A={:08b}, B={:04b}",
                    a & 0xF, b & 0xF
                );
            }
        }
    }

    #[test]
    fn test_divider_2c_exhaustive() {
        let divider = Divider::new(4, SignType::TwosComplement); // 4-bit Divider

        // Iterate over all 8-bit values of A and 4-bit values of B
        for a in -128..127i64 {
            for b in -8..7i64 {
                let a_hi = (a >> 4) & 0xF;
                let a_lo = a & 0xF;
                // Convert to little-endian
                let in_a_hi = BitArray::from_bits(a_hi.cast_unsigned(), 4);
                let in_a_lo = BitArray::from_bits(a_lo.cast_unsigned(), 4);
                let in_b = BitArray::from_bits(b.cast_unsigned(), 4);

                let old_ports = &[bitarr![Z; 4]; 5];

                let updates = divider.run(RunContext {
                    graphs: &Default::default(),
                    old_ports,
                    new_ports: &[
                        in_a_lo,
                        in_b,
                        in_a_hi,
                        bitarr![Z; 4], // Quotient placeholder
                        bitarr![Z; 4], // Remainder placeholder
                    ],
                    inner_state: None,
                });

                // Compute expected quotient and remainder
                let quotient = match b {
                    0 => in_a_lo,
                    _ => BitArray::from_bits(((a / b) & 0b1111).cast_unsigned(), 4)
                };

                let remainder = match b {
                    0 => bitarr![0; 4],
                    _ => BitArray::from_bits(((a % b) & 0b1111).cast_unsigned(), 4)
                };

                assert_eq!(
                    updates,
                    vec![
                        PortUpdate { index: 3, value: quotient },
                        PortUpdate { index: 4, value: remainder }
                    ],
                    "Divider failed for A={:08b}, B={:04b}",
                    a & 0xFF, b & 0xF
                );
            }
        }
    }

    #[test]
    fn test_divider_2c_overflow() {
        // The quotient of -2^127 / -1 doesn't fit in 128 bits.
        let min = BitArray::from_bits(1 << 63, 64);
        let updates = Divider::new(64, SignType::TwosComplement).run(RunContext {
            graphs: &Default::default(),
            old_ports: &[bitarr![Z; 64]; 5],
            new_ports: &[bitarr![0; 64], bitarr![1; 64], min, bitarr![Z; 64], bitarr![Z; 64]],
            inner_state: None,
        });

        assert_eq!(updates, vec![
            PortUpdate { index: 3, value: bitarr![0; 64] },
            PortUpdate { index: 4, value: bitarr![0; 64] },
        ]);
    }

    #[test]
    fn test_negator_exhaustive() {
        let negator = Negator::new(4); // 4-bit Negator

        // Iterate over all 4-bit values for input
        for a in 0..16 {
            // Convert to little-endian
            let in_a = BitArray::from_bits(a, 4);

            let old_ports = &[bitarr![Z; 4]; 2];

            let updates = negator.run(RunContext {
                graphs: &Default::default(),
                old_ports,
                new_ports: &[
                    in_a,
                    bitarr![Z; 4], // Output placeholder
                ],
                inner_state: None,
            });

            // Compute expected output



            let out = BitArray::from_bits(a.wrapping_neg() & 0b1111, 4);

            assert_eq!(
                updates,
                vec![
                    PortUpdate { index: 1, value: out },
                ],
                "Negator failed for A={:04b}", a & 0xF
            );
        }     
            
    }

    #[test]
    fn test_comparator_unsigned_exhaustive() {
        let cmp = Comparator::new(4, SignType::Unsigned); // 4-bit comparator

        // Iterate over all 4-bit pairs A and B
        for a in 0..16 {
            for b in 0..16 {
                let in_a = BitArray::from_bits(a, 4);
                let in_b = BitArray::from_bits(b, 4);

                // Dummy old_ports
                let old_ports = &[
                    bitarr![Z; 4], // A
                    bitarr![Z; 4], // B
                    bitarr![Z],    // LT
                    bitarr![Z],    // EQ
                    bitarr![Z],    // GT
                ];

                // Run the comparator
                let updates = cmp.run(RunContext {
                    graphs: &Default::default(),
                    old_ports,
                    new_ports: &[
                        in_a,        // A
                        in_b,        // B
                        bitarr![Z],  // LT placeholder
                        bitarr![Z],  // EQ placeholder
                        bitarr![Z],  // GT placeholder
                    ],
                    inner_state: None,
                });

                // Expected results
                let lt = BitArray::from_bits((a < b) as u64, 1);
                let eq = BitArray::from_bits((a == b) as u64, 1);
                let gt = BitArray::from_bits((a > b) as u64, 1);

                assert_eq!(
                    updates,
                    vec![
                        PortUpdate { index: 2, value: lt },
                        PortUpdate { index: 3, value: eq },
                        PortUpdate { index: 4, value: gt },
                    ],
                    "Comparator failed for A={:04b}, B={:04b}", a & 0xF, b & 0xF 
                );
            }
        }
    }

    #[test]
    fn test_comparator_2c_exhaustive() {
        let cmp = Comparator::new(4, SignType::TwosComplement); // 4-bit comparator

        // Iterate over all 4-bit pairs A and B
        for a in -8..7i64 {
            for b in -8..7i64 {
                let in_a = BitArray::from_bits(a.cast_unsigned(), 4);
                let in_b = BitArray::from_bits(b.cast_unsigned(), 4);

                // Dummy old_ports
                let old_ports = &[
                    bitarr![Z; 4], // A
                    bitarr![Z; 4], // B
                    bitarr![Z],    // LT
                    bitarr![Z],    // EQ
                    bitarr![Z],    // GT
                ];

                // Run the comparator
                let updates = cmp.run(RunContext {
                    graphs: &Default::default(),
                    old_ports,
                    new_ports: &[
                        in_a,        // A
                        in_b,        // B
                        bitarr![Z],  // LT placeholder
                        bitarr![Z],  // EQ placeholder
                        bitarr![Z],  // GT placeholder
                    ],
                    inner_state: None,
                });

                // Expected results
                let lt = BitArray::from_bits((a < b) as u64, 1);
                let eq = BitArray::from_bits((a == b) as u64, 1);
                let gt = BitArray::from_bits((a > b) as u64, 1);

                assert_eq!(
                    updates,
                    vec![
                        PortUpdate { index: 2, value: lt },
                        PortUpdate { index: 3, value: eq },
                        PortUpdate { index: 4, value: gt },
                    ],
                    "Comparator failed for A={:04b}, B={:04b}", a & 0xF, b & 0xF 
                );
            }
        }
    }

    #[test]
    fn test_bit_extender_simple() {
        // 4-bit input, 6-bit output, zero extension
        let extender = BitExtender::new(4, 6, ExtensionType::Sign);

        let input_val = 0b1010; // A = 10
        let in_a = BitArray::from_bits(input_val, 4);

        let old_ports = &[
            bitarr![Z; 4], // A
            bitarr![Z; 6], // B
        ];

        let updates = extender.run(RunContext {
            graphs: &Default::default(),
            old_ports,
            new_ports: &[in_a, bitarr![Z; 6]],
            inner_state: None,
        });

        // Expected output: 6-bit sign-extended
        let expected_bits = bitarr![1, 1, 1, 0, 1, 0];

        assert_eq!(
            updates,
            vec![PortUpdate { index: 1, value: expected_bits }],
            "BitExtender failed for input 0b{input_val:04b} with Sign extension"
        );
    }

    #[test]
    fn test_shifter_simple() {
        let a_val = 0b1100u64; // input value (4 bits)
        let shift_val = 1u64;  // shift amount

        let in_a = BitArray::from_bits(a_val, 4);
        let in_b = BitArray::from_bits(shift_val, 2);

        let old_ports = &[
            bitarr![Z; 4], // A
            bitarr![Z; 2], // B
            bitarr![Z; 4], // Output 
        ];

        // Expected outputs for each shift type
        let expected_outputs = [
            (ShiftType::LogicalLeft, 0b1000u64),     // 1100 << 1 = 1000 (4-bit mask)
            (ShiftType::LogicalRight, 0b0110u64),    // 1100 >> 1 = 0110
            (ShiftType::ArithmeticRight, 0b1110u64), // 1100 as signed i64 >> 1 = 1110
            (ShiftType::RotateLeft, 0b1001u64),      // rotate left 1: 1100 -> 1001
            (ShiftType::RotateRight, 0b0110u64),     // rotate right 1: 1100 -> 0110
        ];

        for &(stype, expected_val) in &expected_outputs {
            let shifter = Shifter::new(4, stype);

            let updates = shifter.run(RunContext {
                graphs: &Default::default(),
                old_ports,
                new_ports: &[in_a, in_b, bitarr![Z; 4]],
                inner_state: None,
            });

            let expected_bits = BitArray::from_bits(expected_val, 4);

            assert_eq!(
                updates,
                vec![PortUpdate { index: 2, value: expected_bits }],
                "Shifter failed for input 0b{a_val:04b}, shift {shift_val} with {stype:?}"
            );
        }
    }

}