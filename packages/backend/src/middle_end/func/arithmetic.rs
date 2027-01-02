use crate::engine::func::{self, BitSize};
use crate::middle_end::Coord;
use crate::middle_end::func::{AbsoluteComponentBounds, Orientation, PhysicalComponent, PhysicalInitContext, RelativeComponentBounds};

pub use func::SignType;

const LEFT_TOP: Coord = (0, 1);
const LEFT_BOTTOM: Coord = (0, 3);
const TOP: Coord = (2, 0);
const BOTTOM: Coord = (2, 4);
const RIGHT: Coord = (4, 2);

/// Creates the bounds of a component with the given ports, whose origin is its right port.
fn bounds(ports: [Coord; 5], orientation: Orientation) -> RelativeComponentBounds {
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
