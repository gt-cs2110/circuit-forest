use crate::engine::func::{self, BitSize, ComponentFn, SelSize};
use crate::middle_end::func::{AbsoluteComponentBounds, Handedness, Orientation, PhysicalComponent, PhysicalInitContext, RelativeComponentBounds};

const PLEXER_WIDTH: u32 = 3;

/// A multiplexer (mux) component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Mux {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    bitsize: BitSize,
    #[cfg_attr(feature="ts", tsify(type="number"))]
    selsize: SelSize,
    orientation: Orientation,
    handedness: Handedness
}
impl Mux {
    /// Creates a new instance of the mux with specified bitsize and selector size.
    pub fn new(bitsize: u8, selsize: u8, orientation: Orientation, handedness: Handedness) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            selsize: SelSize::new_clamped(selsize),
            orientation,
            handedness
        }
    }
}
impl PhysicalComponent for Mux {
    fn init_engine(&self) -> Option<ComponentFn> {
        Some(func::Mux::new(self.bitsize.get(), self.selsize.get()).into())
    }

    fn component_name(&self) ->  &'static str {
        "Mux"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        let n_inputs: u32 = func::Mux::n_inputs_from(self.selsize) as u32;

        let width = PLEXER_WIDTH;
        let height = 2 * n_inputs;

        let origin = (width, n_inputs);

        let mut ports = vec![(1, height)]; // selector
        ports.extend((0..n_inputs).map(|i| (0, 1 + 2*i))); // inputs
        ports.push(origin); // output

        AbsoluteComponentBounds::new((width, height), ports)
            .into_relative(origin)
            .orient(self.orientation, self.handedness)
    }

    fn port_names(&self) -> Vec<String> {
        let mut names = vec!["Selector".to_string()];
        names.extend((0..func::Mux::n_inputs_from(self.selsize)).map(|i| format!("Input {i}")));
        names.push("Output".to_string());
        names
    }
}

/// A demultiplexer (demux) component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Demux {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    bitsize: BitSize,
    #[cfg_attr(feature="ts", tsify(type="number"))]
    selsize: SelSize,
    orientation: Orientation,
    handedness: Handedness
}
impl Demux {
    /// Creates a new instance of the demux with specified bitsize and selector size.
    pub fn new(bitsize: u8, selsize: u8, orientation: Orientation, handedness: Handedness) -> Self {
        Self {
            bitsize: BitSize::new_clamped(bitsize),
            selsize: SelSize::new_clamped(selsize),
            orientation,
            handedness
        }
    }
}
impl PhysicalComponent for Demux {
    fn init_engine(&self) -> Option<ComponentFn> {
        Some(func::Demux::new(self.bitsize.get(), self.selsize.get()).into())
    }

    fn component_name(&self) ->  &'static str {
        "Demux"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        let n_outputs = func::Demux::n_outputs_from(self.selsize) as u32;
        let width = PLEXER_WIDTH;
        let height = 2 * n_outputs;

        let origin = (0, n_outputs);
        let mut ports = vec![(1, height), origin]; // selector, input
        ports.extend((0..n_outputs).map(|i| (width, 1 + 2*i))); // outputs

        AbsoluteComponentBounds::new((width, height), ports)
            .into_relative(origin)
            .orient(self.orientation, self.handedness)
    }

    fn port_names(&self) -> Vec<String> {
        let mut names = vec!["Selector".to_string(), "Input".to_string()];
        names.extend((0..func::Demux::n_outputs_from(self.selsize)).map(|i| format!("Output {i}")));
        names
    }
}

/// A decoder component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Decoder {
    #[cfg_attr(feature="ts", tsify(type="number"))]
    selsize: SelSize,
    orientation: Orientation,
    handedness: Handedness
}
impl Decoder {
    /// Creates a new instance of the decoder with specified selector size.
    pub fn new(selsize: u8, orientation: Orientation, handedness: Handedness) -> Self {
        Self {
            selsize: SelSize::new_clamped(selsize),
            orientation,
            handedness
        }
    }
}
impl PhysicalComponent for Decoder {
    fn init_engine(&self) -> Option<ComponentFn> {
        Some(func::Decoder::new(self.selsize.get()).into())
    }

    fn component_name(&self) ->  &'static str {
        "Decoder"
    }

    fn init_bounds(&self, _: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        let n_outputs = func::Decoder::n_outputs_from(self.selsize) as u32;
        
        let width = PLEXER_WIDTH;
        let height = 2 * n_outputs;

        let origin = (1, height);
        let mut ports = vec![origin]; // selector
        ports.extend((0..n_outputs).map(|i| (width, 1 + 2*i))); // outputs

        AbsoluteComponentBounds::new((width, height), ports)
            .into_relative(origin)
            .orient(self.orientation, self.handedness)
    }

    fn port_names(&self) -> Vec<String> {
        let mut names = vec!["Selector".to_string()];
        names.extend((0..func::Decoder::n_outputs_from(self.selsize)).map(|i| format!("Output {i}")));
        names
    }
}

