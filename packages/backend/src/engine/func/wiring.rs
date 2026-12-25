use crate::bitarray::{BitArray, RangedByte};
use crate::engine::CircuitGraphMap;
use crate::engine::func::{BitSize, Component, PortBit, PortProperties, PortType, PortUpdate, RunContext, port_list};

/// An input.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Input {
    bitsize: BitSize
}
impl Input {
    /// Creates a new instance of the tri-state buffer with specified bitsize.
    pub fn new(bitsize: u8) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize)
        }
    }

    /// Gets the bitsize of this component.
    pub fn get_bitsize(&self) -> u8 {
        self.bitsize.get()
    }
}
impl Component for Input {
    fn ports(&self, _: &CircuitGraphMap) -> Vec<PortProperties> {
        port_list(&[
            // output
            (PortProperties { ty: PortType::Output, bitsize: self.bitsize.get() }, 1),
        ])
    }

    fn run_inner(&self, _ctx: RunContext<'_>) -> Vec<PortUpdate> {
        vec![]
    }
}

/// An output.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Output {
    bitsize: BitSize
}
impl Output {
    /// Creates a new instance of the tri-state buffer with specified bitsize.
    pub fn new(bitsize: u8) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize)
        }
    }

    /// Gets the bitsize of this component.
    pub fn get_bitsize(&self) -> u8 {
        self.bitsize.get()
    }
}
impl Component for Output {
    fn ports(&self, _: &CircuitGraphMap) -> Vec<PortProperties> {
        port_list(&[
            // output
            (PortProperties { ty: PortType::Input, bitsize: self.bitsize.get() }, 1),
        ])
    }

    fn run_inner(&self, _ctx: RunContext<'_>) -> Vec<PortUpdate> {
        vec![]
    }
}

/// A constant.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Constant {
    value: BitArray
}
impl Constant {
    /// Creates a new instance of the tri-state buffer with specified bitsize.
    pub fn new(value: BitArray) -> Self {
        Self { value }
    }

    /// Gets the value which this constant holds.
    pub fn get_value(&self) -> BitArray {
        self.value
    }
}
impl Component for Constant {
    fn ports(&self, _: &CircuitGraphMap) -> Vec<PortProperties> {
        port_list(&[
            // output
            (PortProperties { ty: PortType::Output, bitsize: self.value.len() }, 1),
        ])
    }

    fn initialize_port_state(&self, state: &mut [BitArray]) {
        state[0] = self.value;
    }
    fn run_inner(&self, _ctx: RunContext<'_>) -> Vec<PortUpdate> {
        vec![]
    }
}

const SPL_MAX_FANOUTS: usize = 64;
type NFanouts = RangedByte<0, { SPL_MAX_FANOUTS as u8 }>;
/// A splitter component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Splitter {
    bitsize: BitSize,
    n_fanouts: NFanouts,

    // Maps bitsizes to fanouts.
    // Each fanout can be -1 (none) or (0..n_fanouts).
    mapping: [i8; SPL_MAX_FANOUTS]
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
        let mut mapping = [-1; SPL_MAX_FANOUTS];
        for (m, v) in std::iter::zip(&mut mapping, it) {
            *m = v;
        }

        Self { bitsize, n_fanouts, mapping }
    }

    /// Creates a new instance of the Splitter where each fanout corresponds 1-to-1, in ascending order
    /// to a bit from the joined port.
    pub fn new_asc(bitsize: u8) -> Self {
        Self::new(bitsize, bitsize, std::array::from_fn::<_, SPL_MAX_FANOUTS, _>(|i| Some(i as _)))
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
        let mut bit_ctr = [0; SPL_MAX_FANOUTS];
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
        let mut bit_ctr = [0; SPL_MAX_FANOUTS];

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
    use super::*;

    #[test]
    fn test_splitter_split() {
        for bitsize in BitArray::MIN_BITSIZE..=BitArray::MAX_BITSIZE {
            let splitter = Splitter::new_asc(bitsize);
            let props = splitter.ports(&Default::default());

            assert_eq!(props.len(), 1 + bitsize as usize, "Splitter with bitsize {bitsize} should have {} ports", 1 + bitsize as usize);
            assert_eq!(props[0], PortProperties { ty: PortType::Passive, bitsize }, "First Splitter port should be a passive port of bitsize {bitsize}");
            assert_eq!(
                props[1..],
                vec![PortProperties { ty: PortType::Passive, bitsize: 1 }; bitsize as usize],
                "Splitter with bitsize {bitsize} should have {bitsize} split ports"
            );
        }
    }

    #[test]
    fn test_splitter_links() {
        for bitsize in BitArray::MIN_BITSIZE..=BitArray::MAX_BITSIZE {
            let splitter = Splitter::new_asc(bitsize);
            let expected: Vec<_> = (0..bitsize)
                .map(|bit| (PortBit { index: 0, bit }, PortBit { index: 1 + usize::from(bit), bit: 0 }))
                .collect();

            assert_eq!(splitter.passive_links(), expected, "Splitter should link joined bit i to split port i");
        }
    }
}
