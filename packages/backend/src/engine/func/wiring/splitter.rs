//! The splitter component.

use crate::bitarray::RangedByte;
use crate::engine::{CircuitGraphMap, Component, PortProperties};
use crate::engine::func::{BitSize, PortBit, PortType, PortUpdate, RunContext};

/// Copies a slice into a 64-bit array, allowing for it to be used in port assignments.
pub fn splitter_ports_slice<T: Copy>(a: &[Option<T>]) -> [Option<T>; 64] {
    let mut result = [None; 64];
    let len = result.len().min(a.len());
    result[..len].copy_from_slice(&a[..len]);
    result
}
/// Creates a port assignment array from 0..`up_to`.
/// 
/// If `up_to` >= 64, this is equivalent to a port assignment array for `0..64`.
pub fn splitter_ports_range(up_to: u8) -> [Option<u8>; 64] {
    std::array::from_fn(|i| (i < up_to.into()).then_some(i as u8))
}

/// Though equivalent to `BitSize`, it's semantically different, so we keep them separate.
const MIN_FANOUTS: u8 = 1;
const MAX_FANOUTS: u8 = u64::BITS as u8;
const MAX_FANOUTS_U: usize = MAX_FANOUTS as usize;
type NFanouts = RangedByte<MIN_FANOUTS, MAX_FANOUTS>;

/// A splitter component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Splitter {
    bitsize: BitSize,
    n_fanouts: NFanouts,

    // Maps bitsizes to fanouts.
    // Each fanout can be -1 (none) or (0..n_fanouts).
    mapping: [i8; MAX_FANOUTS_U]
}
impl Splitter {
    /// Creates a new instance of the Splitter with a mapping of bit to fanout.
    /// 
    /// Each fanout (if specified) must be in the range (0..n_fanouts).
    pub fn new(bitsize: u8, n_fanouts: u8, mapping: impl IntoIterator<Item = Option<u8>>) -> Self {
        let bitsize = BitSize::new_clamped(bitsize);
        let n_fanouts = NFanouts::new_clamped(n_fanouts);

        let it = mapping.into_iter()
            .map(|m_fanout| m_fanout.filter(|&f| f < n_fanouts.get()))
            .map(|m_fanout| m_fanout.map_or(-1, u8::cast_signed))
            .take(bitsize.get().into());
        let mut mapping = [-1; MAX_FANOUTS_U];
        for (m, v) in std::iter::zip(&mut mapping, it) {
            *m = v;
        }

        Self { bitsize, n_fanouts, mapping }
    }

    /// Creates a new instance of the Splitter where each fanout corresponds 1-to-1, in ascending order
    /// to a bit from the joined port.
    pub fn new_asc(bitsize: u8) -> Self {
        Self::new(bitsize, bitsize, std::array::from_fn::<_, MAX_FANOUTS_U, _>(|i| Some(i as _)))
    }

    /// Gets the bitsize of this component.
    pub fn get_bitsize(&self) -> u8 {
        self.bitsize.get()
    }
}
impl Component for Splitter {
    fn ports(&self, _: &CircuitGraphMap) -> Vec<PortProperties> {
        let mut ports = vec![
            // joined
            PortProperties { ty: PortType::Passive, bitsize: self.bitsize.get() }
        ];

        // Check how many bits are assigned to each fanout
        let mut bit_ctr = [0; MAX_FANOUTS_U];
        for &f in &self.mapping {
            if let Ok(f) = usize::try_from(f) {
                bit_ctr[f] += 1;
            }
        }
        // Create one port per fanout
        ports.extend({
            bit_ctr.into_iter()
                .take(self.n_fanouts.get().into())
                .map(|bitsize| PortProperties { ty: PortType::Passive, bitsize })
        });

        ports
    }

    fn passive_links(&self) -> Vec<(PortBit, PortBit)> {
        // Number of bits assigned te each fanout:
        let mut bit_ctr = [0; MAX_FANOUTS_U];

        std::iter::zip(0..self.bitsize.get(), self.mapping)
            .filter(|&(_, f)| f >= 0)
            .map(|(bit, f)| {
                let f = usize::from(f as u8);
                let splidx = bit_ctr[f];
                bit_ctr[f] += 1;

                let join_bit = PortBit { index: 0, bit };
                let split_bit = PortBit { index: 1 + f, bit: splidx };
                (join_bit, split_bit)
        })
            .collect()
    }

    fn run_inner(&self, _ctx: RunContext<'_>) -> Vec<PortUpdate> {
        // values are directly updated in value node propagations w/ the passive ports
        // so there's no updates here
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use crate::bitarray::BitArray;
    use super::*;

    fn assert_passive_links_eq(actual: Vec<(PortBit, PortBit)>, expected_mapping: Vec<PortBit>) {
        let expected: Vec<_> = expected_mapping.into_iter()
            .zip(0..)
            .map(|(b, i)| (PortBit { index: 0, bit: i }, b))
            .collect();

        assert_eq!(actual, expected);
    }
    #[test]
    fn test_splitter_config_rejects_leg_out_of_range() {
        assert_eq!(
            Splitter::new(1, 2, [Some(5)]),
            Splitter {
                bitsize: BitSize::new(1).unwrap(),
                n_fanouts: NFanouts::new(2).unwrap(),
                mapping: [-1; _]
            }
        );
    }

    #[test]
    fn test_splitter_config_rejects_assignment_beyond_bitsize() {
        assert_eq!(
            Splitter::new(2, 2, [Some(0), Some(0), None, Some(1)]),
            Splitter {
                bitsize: BitSize::new(2).unwrap(),
                n_fanouts: NFanouts::new(2).unwrap(),
                mapping: {
                    let mut base = [-1; _];
                    base[0] = 0;
                    base[1] = 0;
                    base
                }
            }
        );
    }

    #[test]
    fn test_splitter_config_asc() {
        for bitsize in BitArray::MIN_BITSIZE..=BitArray::MAX_BITSIZE {
            let splitter = Splitter::new_asc(bitsize);
            
            // Check ports:
            let props = splitter.ports(&Default::default());
            assert_eq!(props.len(), 1 + bitsize as usize, "Splitter with bitsize {bitsize} should have {} ports", 1 + bitsize as usize);
            assert_eq!(props[0], PortProperties { ty: PortType::Passive, bitsize }, "First Splitter port should be a passive port of bitsize {bitsize}");
            assert_eq!(
                props[1..],
                vec![PortProperties { ty: PortType::Passive, bitsize: 1 }; bitsize as usize],
                "Splitter with bitsize {bitsize} should have {bitsize} split ports"
            );

            // Check passive links:
            assert_passive_links_eq(splitter.passive_links(), Vec::from_fn(bitsize.into(), |i| PortBit { index: 1 + i, bit: 0 }));
        }
    }

    #[test]
    fn test_splitter_config_uneven_legs() {
        // 5-bit bus: leg 0 = bits [0,1,2], leg 1 = bits [3,4]
        let splitter = Splitter::new(5, 2, [Some(0), Some(0), Some(0), Some(1), Some(1)]);
        
        // Check ports:
        let props = splitter.ports(&Default::default());
        assert_eq!(props.len(), 3);
        assert_eq!(
            props[0],
            PortProperties { ty: PortType::Passive, bitsize: 5 }
        );
        assert_eq!(
            props[1],
            PortProperties { ty: PortType::Passive, bitsize: 3 }
        );
        assert_eq!(
            props[2],
            PortProperties { ty: PortType::Passive, bitsize: 2 }
        );

        // Check passive links:
        assert_passive_links_eq(splitter.passive_links(), vec![
            PortBit { index: 1, bit: 0 },
            PortBit { index: 1, bit: 1 },
            PortBit { index: 1, bit: 2 },
            PortBit { index: 2, bit: 0 },
            PortBit { index: 2, bit: 1 }
        ]);
    }

    #[test]
    fn test_splitter_missing_fanout() {
        let splitter = Splitter::new(2, 3, [Some(0), Some(2)]);

        // Check ports:
        let props = splitter.ports(&Default::default());
        assert_eq!(props.len(), 4);
        assert_eq!(
            props[0],
            PortProperties { ty: PortType::Passive, bitsize: 2 }
        );
        assert_eq!(
            props[1],
            PortProperties { ty: PortType::Passive, bitsize: 1 }
        );
        assert_eq!(
            props[2],
            PortProperties { ty: PortType::Passive, bitsize: 0 }
        );
        assert_eq!(
            props[3],
            PortProperties { ty: PortType::Passive, bitsize: 1 }
        );

        // Check passive links:
        assert_passive_links_eq(splitter.passive_links(), vec![
            PortBit { index: 1, bit: 0 },
            PortBit { index: 3, bit: 0 },
        ]);
    }
}