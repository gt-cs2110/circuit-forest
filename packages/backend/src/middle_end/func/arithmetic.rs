use crate::engine::func::{self, BitSize};
use crate::middle_end::func::{AbsoluteComponentBounds, Orientation, PhysicalComponent, PhysicalInitContext, RelativeComponentBounds};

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
        let origin = (4, 2);
        // A, B, carry in, carry out, sum
        AbsoluteComponentBounds::new((4, 4), [(0, 1), (0, 3), (2, 0), (2, 4), origin])
            .into_relative(origin)
            .orient(self.orientation, Default::default())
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
        let origin = (4, 2);
        // A, B, borrow in, borrow out, difference
        AbsoluteComponentBounds::new((4, 4), [(0, 1), (0, 3), (2, 0), (2, 4), origin])
            .into_relative(origin)
            .orient(self.orientation, Default::default())
    }
}
