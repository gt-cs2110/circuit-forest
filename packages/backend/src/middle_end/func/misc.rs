use crate::engine::{CircuitKey, func};
use crate::middle_end::func::{ComponentBounds, PhysicalComponent, PhysicalInitContext, RelativeComponentBounds};

// FIXME: This deser def'n no longer works
/// A subcircuit component.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Hash)]
pub struct Subcircuit {
    key: CircuitKey
}
impl Subcircuit {
    /// Creates a new instance of the subcircuit with specified circuit key.
    pub fn new(key: CircuitKey) -> Self {
        Self { key }
    }

    /// The circuit this component refers to.
    pub fn key(&self) -> CircuitKey {
        self.key
    }
}
impl PhysicalComponent for Subcircuit {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        Some(func::Subcircuit::new(self.key).into())
    }

    fn component_name(&self) ->  &'static str {
        "Subcircuit"
    }

    fn init_bounds(&self, ctx: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        todo!()
    }
}
#[cfg(feature="serde")]
mod subcircuit_serde {
    use serde::{Deserialize, Serialize};
    
    use crate::middle_end::MiddleRepr;
    use crate::middle_end::func::Subcircuit;
    use crate::middle_end::func::PComDeserCtx;
    use crate::middle_end::serialize::{DeserializeWithCtx, SerializeWithCtx};

    #[derive(Serialize, Deserialize)]
    struct SubcircuitSer<'a> {
        subcircuit: &'a str
    }

    impl SerializeWithCtx<MiddleRepr> for Subcircuit {
        fn serialize_with_ctx<S>(&self, ctx: &MiddleRepr, serializer: S) -> Result<S::Ok, S::Error>
            where S: serde::Serializer
        {
            let subcircuit = &ctx.physical[self.key].name;
            SubcircuitSer { subcircuit }.serialize(serializer)
        }
    }

    impl<'de> DeserializeWithCtx<'de, PComDeserCtx<'de>> for Subcircuit {
        fn deserialize_with_ctx<D>(ctx: PComDeserCtx<'de>, deserializer: D) -> Result<Self, D::Error>
            where D: serde::Deserializer<'de>
        {
            let SubcircuitSer { subcircuit } = SubcircuitSer::deserialize(deserializer)?;
            ctx.circuit_map.get(subcircuit)
                .map(|&key| Subcircuit { key })
                .ok_or_else(|| serde::de::Error::custom(format!("no circuit exists with name {subcircuit}")))
        }
    }
}

/// The horizontal alignment of text.
#[expect(missing_docs)]
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub enum Alignment {
    Left, #[default] Center, Right
}

/// Text. The content is the component's label. There may be multiple lines.
///
/// The origin is at the top of the text on the side it's aligned to.
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy, Hash)]
#[cfg_attr(feature="serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature="ts", derive(tsify::Tsify))]
pub struct Text {
    alignment: Alignment
}
impl Text {
    /// Creates a new instance of text with the specified alignment.
    pub fn new(alignment: Alignment) -> Self {
        Self { alignment }
    }
}
impl PhysicalComponent for Text {
    fn init_engine(&self) -> Option<func::ComponentFn> {
        None
    }

    fn component_name(&self) ->  &'static str {
        "Text"
    }

    fn init_bounds(&self, ctx: PhysicalInitContext<'_>) -> RelativeComponentBounds {
        // Each character is 3/4 of a tile wide. Each line is 3/2 tiles tall.
        let columns = ctx.label.split('\n').map(|l| l.chars().count()).max().unwrap_or(0) as u32;
        let rows = ctx.label.split('\n').count() as u32;
        let width = (columns * 3).div_ceil(4).max(2).next_multiple_of(2);
        let height = (rows * 3).div_ceil(2);

        let x = match self.alignment {
            Alignment::Left => 0,
            Alignment::Center => width / 2,
            Alignment::Right => width,
        };
        ComponentBounds::new((width, height), []).into_relative((x, 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::middle_end::MiddleRepr;

    fn bounds(alignment: Alignment, label: &str) -> [(i32, i32); 2] {
        let mut repr = MiddleRepr::new();
        let key = repr.add_circuit("main");
        let RelativeComponentBounds { bounds, ports } = repr.circuit(key)
            .component_bounds(Text::new(alignment).into(), label);
        assert!(ports.is_empty());
        bounds
    }

    #[test]
    fn text_bounds() {
        assert_eq!(bounds(Alignment::Center, ""), [(-1, 0), (1, 2)]);

        let label = "hi\nhello world";
        assert_eq!(bounds(Alignment::Left, label), [(0, 0), (10, 3)]);
        assert_eq!(bounds(Alignment::Center, label), [(-5, 0), (5, 3)]);
        assert_eq!(bounds(Alignment::Right, label), [(-10, 0), (0, 3)]);

        assert_eq!(bounds(Alignment::Left, "éééé"), bounds(Alignment::Left, "eeee"));
    }
}
