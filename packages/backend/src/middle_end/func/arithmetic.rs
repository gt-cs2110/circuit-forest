use crate::engine::func::{self, BitSize};
use crate::middle_end::Coord;
use crate::middle_end::func::{AbsoluteComponentBounds, Orientation, PhysicalComponent, PhysicalInitContext, RelativeComponentBounds};

pub use crate::bitarray::ShiftType;
pub use func::{ExtensionType, SignType};

const LEFT: Coord = (0, 2);
const LEFT_TOP: Coord = (0, 1);
const LEFT_BOTTOM: Coord = (0, 3);
const TOP: Coord = (2, 0);
const BOTTOM: Coord = (2, 4);
const RIGHT: Coord = (4, 2);
const RIGHT_TOP: Coord = (4, 1);
const RIGHT_BOTTOM: Coord = (4, 3);

/// Creates the bounds of an arithmetic component with the given ports, whose origin is its middle right port.
fn bounds<const N: usize>(ports: [Coord; N], orientation: Orientation) -> RelativeComponentBounds {
    AbsoluteComponentBounds::new((4, 4), ports)
        .into_relative(RIGHT)
        .orient(orientation, Default::default())
}

/// An adder component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Adder {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    bitsize: BitSize,
    orientation: Orientation
}
impl Adder {
    /// Creates a new instance of the adder with specified bitsize.
    pub fn new(bitsize: u8, orientation: Orientation) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            orientation
        }
    }
}
impl PhysicalComponent for Adder {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::Adder::new(self.bitsize.get()).into())
    }

    fn component_name(&self) -> &'static str {
        "Adder"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        bounds([LEFT_TOP, LEFT_BOTTOM, TOP, BOTTOM, RIGHT], self.orientation)
    }

    fn port_names(&self) -> Vec<String> {
        ["A", "B", "Carry in", "Carry out", "Sum"].map(String::from).into()
    }
}

/// A subtractor component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Subtractor {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    bitsize: BitSize,
    orientation: Orientation
}
impl Subtractor {
    /// Creates a new instance of the subtractor with specified bitsize.
    pub fn new(bitsize: u8, orientation: Orientation) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            orientation
        }
    }
}
impl PhysicalComponent for Subtractor {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::Subtractor::new(self.bitsize.get()).into())
    }

    fn component_name(&self) -> &'static str {
        "Subtractor"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        bounds([LEFT_TOP, LEFT_BOTTOM, TOP, BOTTOM, RIGHT], self.orientation)
    }

    fn port_names(&self) -> Vec<String> {
        ["A", "B", "Borrow in", "Borrow out", "Difference"].map(String::from).into()
    }
}

/// A multiplier component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Multiplier {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    bitsize: BitSize,
    #[cfg_attr(feature="ts", tsify(type="'Unsigned' | 'TwosComplement'"))]
    signedness: SignType,
    orientation: Orientation
}
impl Multiplier {
    /// Creates a new instance of the multiplier with specified bitsize and signedness.
    pub fn new(bitsize: u8, signedness: SignType, orientation: Orientation) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            signedness,
            orientation
        }
    }
}
impl PhysicalComponent for Multiplier {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::Multiplier::new(self.bitsize.get(), self.signedness).into())
    }

    fn component_name(&self) -> &'static str {
        "Multiplier"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        bounds([LEFT_TOP, LEFT_BOTTOM, TOP, RIGHT, BOTTOM], self.orientation)
    }

    fn port_names(&self) -> Vec<String> {
        ["A", "B", "Carry in", "Product", "Upper bits of product"].map(String::from).into()
    }
}

/// A divider component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Divider {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    bitsize: BitSize,
    #[cfg_attr(feature="ts", tsify(type="'Unsigned' | 'TwosComplement'"))]
    signedness: SignType,
    orientation: Orientation
}
impl Divider {
    /// Creates a new instance of the divider with specified bitsize and signedness.
    pub fn new(bitsize: u8, signedness: SignType, orientation: Orientation) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            signedness,
            orientation
        }
    }
}
impl PhysicalComponent for Divider {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::Divider::new(self.bitsize.get(), self.signedness).into())
    }

    fn component_name(&self) -> &'static str {
        "Divider"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        bounds([LEFT_TOP, LEFT_BOTTOM, TOP, RIGHT, BOTTOM], self.orientation)
    }

    fn port_names(&self) -> Vec<String> {
        ["Dividend", "Divisor", "Upper bits of dividend", "Quotient", "Remainder"].map(String::from).into()
    }
}

/// A negator component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Negator {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    bitsize: BitSize,
    orientation: Orientation
}
impl Negator {
    /// Creates a new instance of the negator with specified bitsize.
    pub fn new(bitsize: u8, orientation: Orientation) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            orientation
        }
    }
}
impl PhysicalComponent for Negator {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::Negator::new(self.bitsize.get()).into())
    }

    fn component_name(&self) -> &'static str {
        "Negator"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        bounds([LEFT, RIGHT], self.orientation)
    }

    fn port_names(&self) -> Vec<String> {
        ["Input", "Output"].map(String::from).into()
    }
}

/// A comparator component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Comparator {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    bitsize: BitSize,
    #[cfg_attr(feature="ts", tsify(type="'Unsigned' | 'TwosComplement'"))]
    signedness: SignType,
    orientation: Orientation
}
impl Comparator {
    /// Creates a new instance of the comparator with specified bitsize and signedness.
    pub fn new(bitsize: u8, signedness: SignType, orientation: Orientation) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            signedness,
            orientation
        }
    }
}
impl PhysicalComponent for Comparator {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::Comparator::new(self.bitsize.get(), self.signedness).into())
    }

    fn component_name(&self) -> &'static str {
        "Comparator"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        bounds([LEFT_TOP, LEFT_BOTTOM, RIGHT_TOP, RIGHT, RIGHT_BOTTOM], self.orientation)
    }

    fn port_names(&self) -> Vec<String> {
        ["A", "B", "A < B", "A = B", "A > B"].map(String::from).into()
    }
}

/// A shifter component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="serde", serde(rename_all="camelCase"))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Shifter {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    bitsize: BitSize,
    #[cfg_attr(feature="ts", tsify(type="'LogicalLeft' | 'LogicalRight' | 'ArithmeticRight' | 'RotateLeft' | 'RotateRight'"))]
    shift_type: ShiftType,
    orientation: Orientation
}
impl Shifter {
    /// Creates a new instance of the shifter with specified bitsize and shift type.
    pub fn new(bitsize: u8, shift_type: ShiftType, orientation: Orientation) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            shift_type,
            orientation
        }
    }
}
impl PhysicalComponent for Shifter {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::Shifter::new(self.bitsize.get(), self.shift_type).into())
    }

    fn component_name(&self) -> &'static str {
        "Shifter"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        bounds([LEFT_TOP, LEFT_BOTTOM, RIGHT], self.orientation)
    }

    fn port_names(&self) -> Vec<String> {
        ["Input", "Shift amount", "Output"].map(String::from).into()
    }
}

/// A bit extender component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="serde", serde(rename_all="camelCase"))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct BitExtender {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    in_bitsize: BitSize,
    #[cfg_attr(feature="ts", tsify(type="number"))]
    out_bitsize: BitSize,
    #[cfg_attr(feature="ts", tsify(type="'Zero' | 'One' | 'Sign'"))]
    ext_type: ExtensionType,
    orientation: Orientation
}
impl BitExtender {
    /// Creates a new instance of the bit extender with specified bitsizes and extension type.
    pub fn new(in_bitsize: u8, out_bitsize: u8, ext_type: ExtensionType, orientation: Orientation) -> Self {
        Self {
            in_bitsize: BitSize::new_clamped(in_bitsize),
            out_bitsize: BitSize::new_clamped(out_bitsize),
            ext_type,
            orientation
        }
    }
}
impl PhysicalComponent for BitExtender {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::BitExtender::new(self.in_bitsize.get(), self.out_bitsize.get(), self.ext_type).into())
    }

    fn component_name(&self) -> &'static str {
        "Bit Extender"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        bounds([LEFT, RIGHT], self.orientation)
    }

    fn port_names(&self) -> Vec<String> {
        ["Input", "Output"].map(String::from).into()
    }
}
