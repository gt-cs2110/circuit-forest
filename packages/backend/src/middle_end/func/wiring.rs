use crate::bitarray::BitArray;
use crate::engine::func::{self, BitSize};
use crate::bitarr;
use crate::middle_end::func::{Handedness, Orientation, PhysicalComponent, PhysicalInitContext, RelativeComponentBounds, empty_struct_serde};

/// An input.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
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

/// A splitter component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Splitter {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    bitsize: BitSize,
    orientation: Orientation,
    handedness: Handedness
}
impl Splitter {
    /// Creates a new instance of the splitter with specified bitsize.
    pub fn new(bitsize: u8, orientation: Orientation, handedness: Handedness) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            orientation,
            handedness
        }
    }
}
impl PhysicalComponent for Splitter {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::Splitter::new_asc(self.bitsize.get()).into())
    }

    fn component_name(&self) -> &'static str {
        "Splitter"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        let bitsize = i32::from(self.bitsize.get());
        let mut ports = vec![(0, 0)];
        ports.extend((1..=bitsize).rev().map(|i| (2, -2 * i)));

        RelativeComponentBounds { bounds: [(0, -2 * bitsize), (2, 0)], ports }
            .orient(self.orientation, self.handedness)
    }

    fn port_names(&self) -> Vec<String> {
        let mut names = vec!["All bits".to_string()];
        names.extend((0..self.bitsize.get()).map(|i| format!("Bit {i}")));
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
}
