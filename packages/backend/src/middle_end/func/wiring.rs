use crate::bitarray::BitArray;
use crate::engine::func::{self, BitSize};
use crate::bitarr;
use crate::middle_end::func::{Handedness, Orientation, PhysicalComponent, PhysicalInitContext, RelativeComponentBounds, empty_struct_serde};

/// An input.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="serde", serde(rename_all="camelCase"))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Pin {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    bitsize: BitSize,
    is_input: bool,
    orientation: Orientation
}
impl Pin {
    /// Creates a new instance of the pin with specified bitsize and whether it's an input or output.
    pub fn new(bitsize: u8, is_input: bool, orientation: Orientation) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            is_input,
            orientation
        }
    }

    /// Gets the orientation of the pin.
    pub fn get_orientation(&self) -> Orientation {
        self.orientation
    }
}
impl PhysicalComponent for Pin {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(match self.is_input {
            true  => func::Input::new(self.bitsize.get()).into(),
            false => func::Output::new(self.bitsize.get()).into()
        })
    }

    fn component_name(&self) -> &'static str {
        match self.is_input {
            true  => "Input",
            false => "Output"
        }
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        RelativeComponentBounds::single_port_from_bitsize(self.bitsize.get(), self.orientation)
    }
}

/// A constant.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Constant {
    #[cfg_attr(feature="ts", tsify(type="string"))]
    value: BitArray,
    orientation: Orientation
}
impl Constant {
    /// Creates a new instance of the constant with specified value.
    pub fn new(value: BitArray, orientation: Orientation) -> Self {
        Self { value, orientation }
    }

    /// Gets the value associated with this constant.
    pub fn get_value(&self) -> BitArray {
        self.value
    }
}

impl PhysicalComponent for Constant {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::Constant::new(self.value).into())
    }

    fn component_name(&self) -> &'static str {
        "Constant"
    }
    

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        RelativeComponentBounds::single_port_from_bitsize(std::cmp::max(self.value.len(), 2), self.orientation)
    }
}

/// Power (essentially a constant 1).
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Power;
empty_struct_serde!(Power);

impl PhysicalComponent for Power {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::Constant::new(bitarr![1]).into())
    }

    fn component_name(&self) -> &'static str {
        "Power"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        RelativeComponentBounds::single_port_with_origin(2, 3, (1, 3))
    }
}

/// Ground (essentially a constant 0).
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Ground;
empty_struct_serde!(Ground);

impl PhysicalComponent for Ground {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::Constant::new(bitarr![0]).into())
    }

    fn component_name(&self) -> &'static str {
        "Ground"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        RelativeComponentBounds::single_port_with_origin(2, 3, (1, 0))
    }
}

/// The fanout that each bit of a splitter goes to, starting from the lowest bit.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="serde", serde(from="Vec<Option<u8>>", into="Vec<Option<u8>>"))]
struct BitFanouts([Option<u8>; 64]);
impl From<Vec<Option<u8>>> for BitFanouts {
    fn from(fanouts: Vec<Option<u8>>) -> Self {
        Self(std::array::from_fn(|i| fanouts.get(i).copied().flatten().filter(|&f| f < 64)))
    }
}
impl From<BitFanouts> for Vec<Option<u8>> {
    fn from(BitFanouts(fanouts): BitFanouts) -> Self {
        let len = fanouts.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
        fanouts[..len].to_vec()
    }
}

/// A splitter component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="serde", serde(rename_all="camelCase"))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Splitter {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    bitsize: BitSize,
    #[cfg_attr(feature="ts", tsify(type="(number | undefined)[]"))]
    bit_fanouts: BitFanouts,
    orientation: Orientation,
    handedness: Handedness
}
impl Splitter {
    /// Creates a new instance of the splitter with specified bitsize,
    /// and the fanout that each bit goes to (starting from the lowest bit).
    pub fn new(bitsize: u8, bit_fanouts: Vec<Option<u8>>, orientation: Orientation, handedness: Handedness) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            bit_fanouts: bit_fanouts.into(),
            orientation,
            handedness
        }
    }

    fn bit_fanouts(&self) -> &[Option<u8>] {
        &self.bit_fanouts.0[..usize::from(self.bitsize.get())]
    }

    fn n_fanouts(&self) -> u8 {
        self.bit_fanouts().iter().flatten().max().map_or(1, |f| f + 1)
    }
}
impl PhysicalComponent for Splitter {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::Splitter::new(self.bitsize.get(), self.n_fanouts(), self.bit_fanouts().iter().copied()).into())
    }

    fn component_name(&self) -> &'static str {
        "Splitter"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        let n_fanouts = i32::from(self.n_fanouts());
        let mut ports = vec![(0, 0)];
        ports.extend((1..=n_fanouts).rev().map(|i| (2, -2 * i)));

        RelativeComponentBounds { bounds: [(0, -2 * n_fanouts), (2, 0)], ports }
            .orient(self.orientation, self.handedness)
    }

    fn port_names(&self) -> Vec<String> {
        let mut names = vec!["All bits".to_string()];
        names.extend((0..self.n_fanouts()).map(|fanout| {
            // Ranges of bits from highest to lowest
            let mut ranges: Vec<(usize, usize)> = vec![];
            for (bit, _) in self.bit_fanouts().iter().enumerate().rev().filter(|&(_, &f)| f == Some(fanout)) {
                match ranges.last_mut() {
                    Some((_, low)) if *low == bit + 1 => *low = bit,
                    _ => ranges.push((bit, bit)),
                }
            }
            let bits: Vec<_> = ranges.iter()
                .map(|(high, low)| if high == low { high.to_string() } else { format!("{high}:{low}") })
                .collect();
            let is_single = matches!(ranges[..], [(high, low)] if high == low);
            format!("{} {}", if is_single { "Bit" } else { "Bits" }, bits.join(", "))
        }));
        names
    }
}

/// A tunnel. TODO names for linking tunnels
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Tunnel {
    orientation: Orientation,
}
impl Tunnel {
    /// Creates a new instance of a tunnel with the specified orientation.
    pub fn new(orientation: Orientation) -> Self {
        Self { orientation }
    }
}
impl PhysicalComponent for Tunnel {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        None
    }

    fn component_name(&self) ->  &'static str {
        "Tunnel"
    }

    fn init_bounds(&self, ctx: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        // Each character is 3/4 of a tile wide. The end takes up another 1/2.
        let columns = ctx.label.chars().count() as u32;
        let width = (columns * 3 + 2).div_ceil(4).next_multiple_of(2);
        RelativeComponentBounds::single_port(width, 2, self.orientation)
    }
}

/// A probe.
/// 
/// The value can be any bitsize, but the bounds are always the same so that wires don't affect them.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Probe {
    orientation: Orientation
}
impl Probe {
    /// Creates a new instance of the probe with specified orientation.
    pub fn new(orientation: Orientation) -> Self {
        Self { orientation }
    }
}
impl PhysicalComponent for Probe {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        None
    }

    fn component_name(&self) ->  &'static str {
        "Probe"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        RelativeComponentBounds::single_port(2, 2, self.orientation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::middle_end::MiddleRepr;

    fn tunnel_bounds(orientation: Orientation, label: &str) -> [(i32, i32); 2] {
        let mut repr = MiddleRepr::new();
        let key = repr.add_circuit("main");
        let RelativeComponentBounds { bounds, ports } = repr.circuit(key)
            .component_bounds(Tunnel::new(orientation).into(), label);
        assert_eq!(ports, [(0, 0)], "port should stay at the origin");
        bounds
    }

    #[test]
    fn tunnel_bounds_fit_label() {
        assert_eq!(tunnel_bounds(Orientation::East, ""), [(-2, -1), (0, 1)]);
        assert_eq!(tunnel_bounds(Orientation::East, "ab"), [(-2, -1), (0, 1)]);
        assert_eq!(tunnel_bounds(Orientation::East, "abc"), [(-4, -1), (0, 1)]);
        assert_eq!(tunnel_bounds(Orientation::East, "hello world"), [(-10, -1), (0, 1)]);
        assert_eq!(tunnel_bounds(Orientation::West, "hello world"), [(0, -1), (10, 1)]);
        assert_eq!(tunnel_bounds(Orientation::North, "hello world"), [(-5, 0), (5, 2)]);

        assert_eq!(tunnel_bounds(Orientation::East, "éééé"), tunnel_bounds(Orientation::East, "eeee"));
    }

    #[test]
    fn splitter_port_names() {
        let fanouts = [Some(0), Some(0), Some(1), None, Some(0), Some(0), Some(0)];
        let splitter = Splitter::new(7, fanouts.into(), Orientation::East, Handedness::TopLeft);
        assert_eq!(splitter.port_names(), ["All bits", "Bits 6:4, 1:0", "Bit 2"]);
    }
}
