//! Underlying simulation/computation engine.
//! 
//! The main structs are:
//! - [`CircuitForest`]: A set of circuits (incl. structure and state) which can reference each other.
//!   This is the main engine circuit representation.
//! - [`Circuit`]: A mutable view of one of the circuits.
//! 
//! There are also submodules for specific parts of the engine circuit
//! (structure, state, and allowed components).

pub mod func;
pub mod graph;
pub mod state;

pub(crate) mod debug;
mod repr;

pub use repr::*;
pub use func::{Component, ComponentFn, PortProperties};
pub use graph::{CircuitGraph, FunctionKey, ValueKey, FunctionPort};
pub use state::CircuitState;

#[cfg(test)]
mod tests {
    use crate::bitarray::{bitarr, BitArray, BitState};
    use crate::engine::state::ValueIssue;
    use super::*;

    #[test]
    fn simple() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();
        
        let a = 0x9A3B2174_94093211;
        let b = 0x19182934_19AFFC94;

        // Wires
        let (_, a_in) = circuit.add_input(BitArray::from(a));
        let (_, b_in) = circuit.add_input(BitArray::from(b));
        let (out_g, out) = circuit.add_output(64);
        // Gates
        let gate = circuit.add_function_node(func::Gate::new(func::GateKind::Xor, 64, 2)).unwrap();

        circuit.connect_all(gate, &[a_in, b_in, out]);
        circuit.run(&[a_in, b_in]);

        let left = circuit.get_output(out_g);
        let right = BitArray::from(a ^ b);
        assert_eq!(left, right);
    }

    #[test]
    fn dual() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        let a = 0x9A3B2174_94093211;
        let b = 0x19182934_19AFFC94;
        let c = 0x92821734_182A9A9A;
        let d = 0xA8293129_FC03919D;

        // Wires
        let (_, a_in) = circuit.add_input(BitArray::from(a));
        let (_, b_in) = circuit.add_input(BitArray::from(b));
        let (_, c_in) = circuit.add_input(BitArray::from(c));
        let (_, d_in) = circuit.add_input(BitArray::from(d));
        let ab_mid = circuit.add_value_node();
        let cd_mid = circuit.add_value_node();
        let (out_g, out) = circuit.add_output(64);
        // Gates
        let gates = [
            circuit.add_function_node(func::Gate::new(func::GateKind::Xor, 64, 2)).unwrap(),
            circuit.add_function_node(func::Gate::new(func::GateKind::Xor, 64, 2)).unwrap(),
            circuit.add_function_node(func::Gate::new(func::GateKind::Xor, 64, 2)).unwrap(),
        ];

        circuit.connect_all(gates[0], &[a_in, b_in, ab_mid]);
        circuit.connect_all(gates[1], &[c_in, d_in, cd_mid]);
        circuit.connect_all(gates[2], &[ab_mid, cd_mid, out]);
        circuit.run(&[a_in, b_in, c_in, d_in]);

        let left = circuit.get_output(out_g);
        let right = BitArray::from(a ^ b ^ c ^ d);
        assert_eq!(left, right);
    }

    #[test]
    fn simple_io() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        let inp = circuit.add_function_node(func::Input::new(1)).unwrap();
        let out = circuit.add_function_node(func::Output::new(1)).unwrap();
        let wire = circuit.add_value_node();

        circuit.connect_all(inp, &[wire]);
        circuit.connect_all(out, &[wire]);

        circuit.run(&[wire]);

        assert_eq!(circuit.state().get_node_value(wire), bitarr![Z]);
        assert_eq!(circuit.get_output(out), bitarr![Z]);

        assert!(circuit.set_input(inp, bitarr![0]).is_ok());
        circuit.propagate();
        assert_eq!(circuit.state().get_node_value(wire), bitarr![0]);
        assert_eq!(circuit.get_output(out), bitarr![0]);

        assert!(circuit.set_input(inp, bitarr![1]).is_ok());
        circuit.propagate();
        assert_eq!(circuit.state().get_node_value(wire), bitarr![1]);
        assert_eq!(circuit.get_output(out), bitarr![1]);
    }

    #[test]
    fn metastable() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        let a = 0x98A85409_19182A9F;

        let wires = [
            circuit.add_value_node(),
            circuit.add_value_node(),
        ];
        let gates = [
            circuit.add_function_node(func::Not::new(64)).unwrap(),
            circuit.add_function_node(func::Not::new(64)).unwrap(),
        ];

        circuit.connect_all(gates[0], &[wires[0], wires[1]]);
        circuit.connect_all(gates[1], &[wires[1], wires[0]]);
        circuit.propagate();

        assert!(circuit.replace_value(wires[0], BitArray::from(a)).is_ok());
        circuit.run(&[wires[0]]);

        let (l1, r1) = (circuit.state().get_node_value(wires[0]), BitArray::from(a));
        let (l2, r2) = (circuit.state().get_node_value(wires[1]), BitArray::from(!a));
        assert_eq!(l1, r1);
        assert_eq!(l2, r2);
    }

    #[test]
    fn nand_propagate() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();


        let (_, inp) = circuit.add_input(bitarr![0]);
        let (out0_g, out0) = circuit.add_output(1);
        let (out1_g, out1) = circuit.add_output(1);
        let gates = [
            circuit.add_function_node(func::Gate::new(func::GateKind::Nand, 1, 2)).unwrap(),
            circuit.add_function_node(func::Gate::new(func::GateKind::Nand, 1, 2)).unwrap(),
        ];

        circuit.connect_all(gates[0], &[inp, out1, out0]);
        circuit.connect_all(gates[1], &[inp, out0, out1]);
        circuit.run(&[inp]);

        assert_eq!(circuit.state().get_node_value(inp), bitarr![0]);
        assert_eq!(circuit.get_output(out0_g), bitarr![1]);
        assert_eq!(circuit.get_output(out1_g), bitarr![1]);
    }

    #[test]
    fn conflict_pass_z() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();


        // Wires
        let (_, lo) = circuit.add_input(bitarr![0]);
        let (_, hi) = circuit.add_input(bitarr![1]);
        let (out_g, out) = circuit.add_output(1);
        // Gates
        let gates = [
            circuit.add_function_node(func::TriState::new(1)).unwrap(),
            circuit.add_function_node(func::TriState::new(1)).unwrap(),
        ];

        circuit.connect_all(gates[0], &[lo, lo, out]);
        circuit.connect_all(gates[1], &[hi, hi, out]);
        circuit.run(&[lo, hi]);

        assert_eq!(circuit.get_output(out_g), bitarr![1]);
    }

    #[test]
    fn conflict_fail() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();


        // Wires
        let (_, lo) = circuit.add_input(bitarr![0]);
        let (_, hi) = circuit.add_input(bitarr![1]);
        let (_, out) = circuit.add_output(1);
        // Gates
        let gates = [
            circuit.add_function_node(func::TriState::new(1)).unwrap(),
            circuit.add_function_node(func::TriState::new(1)).unwrap(),
        ];

        circuit.connect_all(gates[0], &[hi, lo, out]);
        circuit.connect_all(gates[1], &[hi, hi, out]);
        circuit.run(&[lo, hi]);

        assert!(circuit.state().get_issues(out).contains(&ValueIssue::ShortCircuit), "Node 'out' should short circuit");
    }

    #[test]
    fn mismatched_bitsizes() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        let wire = circuit.add_value_node();
        let gates = [
            circuit.add_function_node(func::Constant::new(bitarr![1, 1])).unwrap(),
            circuit.add_function_node(func::Not::new(1)).unwrap(),
        ];
        let mismatched = |circuit: &mut Circuit<'_>| {
            circuit.propagate();
            circuit.state().get_issues(wire).contains(&ValueIssue::MismatchedBitsizes)
        };

        circuit.connect_one(wire, FunctionPort { gate: gates[0], index: 0 });
        assert!(!mismatched(&mut circuit));
        circuit.connect_one(wire, FunctionPort { gate: gates[1], index: 0 });
        assert!(mismatched(&mut circuit));

        circuit.remove_function_node(gates[1]);
        assert!(!mismatched(&mut circuit));
        circuit.remove_function_node(gates[0]);
        assert!(!mismatched(&mut circuit), "wire with no connections should not have mismatched bitsizes");
    }

    #[test]
    fn delay_conflict() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        
        // Wires
        let (_, inp) = circuit.add_input(bitarr![0]); 
        let (_, mid) = circuit.add_input(bitarr![0]);
        let (_, out) = circuit.add_output(1);
        // Gates
        let gates = [
            circuit.add_function_node(func::Not::new(1)).unwrap(),
            circuit.add_function_node(func::Not::new(1)).unwrap(),
            circuit.add_function_node(func::Not::new(1)).unwrap(),
        ];

        circuit.connect_all(gates[0], &[inp, mid]);
        circuit.connect_all(gates[1], &[mid, out]);
        circuit.connect_all(gates[2], &[inp, out]);
        circuit.run(&[inp]);

        assert!(circuit.state().get_issues(out).contains(&ValueIssue::ShortCircuit), "Node 'out' should short circuit");
    }

    #[test]
    fn rs_latch() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        let [(r_g, r), (s_g, s), (q_g, q), (qp_g, qp)] = [
            circuit.add_input(bitarr![1]), // R
            circuit.add_input(bitarr![1]), // S
            circuit.add_output(1), // Q
            circuit.add_output(1), // Q'
        ];
        let [rnand, snand] = [
            circuit.add_function_node(func::Gate::new(func::GateKind::Nand, 1, 2)).unwrap(),
            circuit.add_function_node(func::Gate::new(func::GateKind::Nand, 1, 2)).unwrap(),
        ];

        // R = 1, S = 1
        circuit.connect_all(rnand, &[r, q, qp]);
        circuit.connect_all(snand, &[s, qp, q]);
        circuit.run(&[r, s]);

        // In an invalid state right now.
        assert_eq!(circuit.get_output(q_g), bitarr![X]);
        assert_eq!(circuit.get_output(qp_g), bitarr![X]);

        // R = 0, S = 1
        assert!(circuit.set_input(r_g, bitarr![0]).is_ok());
        println!("{}", circuit.state().get_node_value(r));
        println!("{}", circuit.state().get_node_value(s));
        circuit.run(&[r]);

        assert_eq!(circuit.get_output(q_g), bitarr![0]);
        assert_eq!(circuit.get_output(qp_g), bitarr![1]);

        // R = 1, S = 0
        assert!(circuit.set_input(r_g, bitarr![1]).is_ok());
        assert!(circuit.set_input(s_g, bitarr![0]).is_ok());
        circuit.run(&[r, s]);

        assert_eq!(circuit.get_output(q_g), bitarr![1]);
        assert_eq!(circuit.get_output(qp_g), bitarr![0]);
    }

    #[test]
    fn d_latch() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        // external
        let [(din_g, din), (wen_g, wen), (dout_g, dout), (doutp_g, doutp)] = [
            circuit.add_input(bitarr![0]),
            circuit.add_input(bitarr![1]),
            circuit.add_output(1),
            circuit.add_output(1),
        ];
        // internal
        let [dinp, r, s] = [
            circuit.add_value_node(),
            circuit.add_value_node(),
            circuit.add_value_node(),
        ];
        // nodes
        let [dnot, dnand, dpnand, rnand, snand] = [
            circuit.add_function_node(func::Not::new(1)).unwrap(),
            circuit.add_function_node(func::Gate::new(func::GateKind::Nand, 1, 2)).unwrap(),
            circuit.add_function_node(func::Gate::new(func::GateKind::Nand, 1, 2)).unwrap(),
            circuit.add_function_node(func::Gate::new(func::GateKind::Nand, 1, 2)).unwrap(),
            circuit.add_function_node(func::Gate::new(func::GateKind::Nand, 1, 2)).unwrap(),
        ];

        circuit.connect_all(dnot, &[din, dinp]);
        circuit.connect_all(dnand, &[din, wen, s]);
        circuit.connect_all(dpnand, &[dinp, wen, r]);
        circuit.connect_all(rnand, &[r, dout, doutp]);
        circuit.connect_all(snand, &[s, doutp, dout]);
        
        circuit.run(&[din, wen]);
        assert_eq!(circuit.get_output(dout_g), bitarr![0]);
        assert_eq!(circuit.get_output(doutp_g), bitarr![1]);

        assert!(circuit.set_input(wen_g, bitarr![0]).is_ok());
        circuit.run(&[wen]);
        assert_eq!(circuit.get_output(dout_g), bitarr![0]);
        assert_eq!(circuit.get_output(doutp_g), bitarr![1]);

        assert!(circuit.set_input(din_g, bitarr![1]).is_ok());
        circuit.run(&[din]);
        assert_eq!(circuit.get_output(dout_g), bitarr![0]);
        assert_eq!(circuit.get_output(doutp_g), bitarr![1]);

        assert!(circuit.set_input(wen_g, bitarr![1]).is_ok());
        circuit.run(&[wen]);
        assert_eq!(circuit.get_output(dout_g), bitarr![1]);
        assert_eq!(circuit.get_output(doutp_g), bitarr![0]);
    }

    #[test]
    fn subcircuit() {
        let mut forest = CircuitForest::new();
        let sub_key = forest.add_circuit();
        let super_key = forest.add_circuit();

        // NAND gate
        let mut sub_circuit = forest.circuit(sub_key);
        let [(_, a), (_, b), (_, out)] = [
            sub_circuit.add_input(bitarr![0]),
            sub_circuit.add_input(bitarr![0]),
            sub_circuit.add_output(1),
        ];
        let gate = sub_circuit.add_function_node(func::Gate::new(func::GateKind::Nand, 1, 2)).unwrap();
        sub_circuit.connect_all(gate, &[a, b, out]);

        // Using gates
        let mut super_circuit = forest.circuit(super_key);
        let [(a_g, a), (b_g, b), (out_g, out)] = [
            super_circuit.add_input(bitarr![0]),
            super_circuit.add_input(bitarr![0]),
            super_circuit.add_output(1),
        ];
        let gate = super_circuit.add_function_node(func::Subcircuit::new(sub_key)).unwrap();
        super_circuit.connect_all(gate, &[a, b, out]);

        // A = 0, B = 0
        assert!(super_circuit.set_input(a_g, bitarr![0]).is_ok());
        assert!(super_circuit.set_input(b_g, bitarr![0]).is_ok());
        super_circuit.run(&[a, b]);
        assert_eq!(super_circuit.get_output(out_g), bitarr![1]);

        // A = 0, B = 1
        assert!(super_circuit.set_input(a_g, bitarr![0]).is_ok());
        assert!(super_circuit.set_input(b_g, bitarr![1]).is_ok());
        super_circuit.run(&[a, b]);
        assert_eq!(super_circuit.get_output(out_g), bitarr![1]);
        
        // A = 1, B = 0
        assert!(super_circuit.set_input(a_g, bitarr![1]).is_ok());
        assert!(super_circuit.set_input(b_g, bitarr![0]).is_ok());
        super_circuit.run(&[a, b]);
        assert_eq!(super_circuit.get_output(out_g), bitarr![1]);
        
        // A = 1, B = 1
        assert!(super_circuit.set_input(a_g, bitarr![1]).is_ok());
        assert!(super_circuit.set_input(b_g, bitarr![1]).is_ok());
        super_circuit.run(&[a, b]);
        assert_eq!(super_circuit.get_output(out_g), bitarr![0]);
    }

    #[test]
    fn subcircuit_rs_d() {
        let mut forest = CircuitForest::new();
        let rs_key = forest.add_circuit();
        let d_key = forest.add_circuit();

        let mut rs_circuit = forest.circuit(rs_key);
        {
            let [(_, r), (_, s), (_, q), (_, qp)] = [
                rs_circuit.add_input(bitarr![1]), // R
                rs_circuit.add_input(bitarr![1]), // S
                rs_circuit.add_output(1), // Q
                rs_circuit.add_output(1), // Q'
            ];
            let [rnand, snand] = [
                rs_circuit.add_function_node(func::Gate::new(func::GateKind::Nand, 1, 2)).unwrap(),
                rs_circuit.add_function_node(func::Gate::new(func::GateKind::Nand, 1, 2)).unwrap(),
            ];
            rs_circuit.connect_all(rnand, &[r, q, qp]);
            rs_circuit.connect_all(snand, &[s, qp, q]);
        }

        let mut d_circuit = forest.circuit(d_key);
        let [(din_g, din), (wen_g, wen), (dout_g, dout)] = [
            d_circuit.add_input(bitarr![0]),
            d_circuit.add_input(bitarr![1]),
            d_circuit.add_output(1),
        ];
        // internal
        let [dinp, r, s] = [
            d_circuit.add_value_node(),
            d_circuit.add_value_node(),
            d_circuit.add_value_node(),
        ];
        // nodes
        let [dnot, dnand, dpnand, rs] = [
            d_circuit.add_function_node(func::Not::new(1)).unwrap(),
            d_circuit.add_function_node(func::Gate::new(func::GateKind::Nand, 1, 2)).unwrap(),
            d_circuit.add_function_node(func::Gate::new(func::GateKind::Nand, 1, 2)).unwrap(),
            d_circuit.add_function_node(func::Subcircuit::new(rs_key)).unwrap()
        ];

        d_circuit.connect_all(dnot, &[din, dinp]);
        d_circuit.connect_all(dnand, &[din, wen, s]);
        d_circuit.connect_all(dpnand, &[dinp, wen, r]);
        d_circuit.connect_all(rs, &[r, s, dout]);
        
        d_circuit.run(&[din, wen]);
        assert_eq!(d_circuit.get_output(dout_g), bitarr![0]);

        assert!(d_circuit.set_input(wen_g, bitarr![0]).is_ok());
        d_circuit.run(&[wen]);
        assert_eq!(d_circuit.get_output(dout_g), bitarr![0]);

        assert!(d_circuit.set_input(din_g, bitarr![1]).is_ok());
        d_circuit.run(&[din]);
        assert_eq!(d_circuit.get_output(dout_g), bitarr![0]);

        assert!(d_circuit.set_input(wen_g, bitarr![1]).is_ok());
        d_circuit.run(&[wen]);
        assert_eq!(d_circuit.get_output(dout_g), bitarr![1]);
    }

    #[test]
    fn chain() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        
        // Wires
        let (_, a_in) = circuit.add_input(bitarr![1]);
        let (_, b_in) = circuit.add_input(bitarr![0]);
        let (_, c_in) = circuit.add_input(bitarr![1]);
        let (_, d_in) = circuit.add_input(bitarr![0]);
        let (_, e_in) = circuit.add_input(bitarr![1]);
        let ab_mid = circuit.add_value_node();
        let abc_mid = circuit.add_value_node();
        let abcd_mid = circuit.add_value_node();
        let (out_g, out) = circuit.add_output(1);
        // Gates
        let gates = [
            circuit.add_function_node(func::Gate::new(func::GateKind::Xor, 1, 2)).unwrap(),
            circuit.add_function_node(func::Gate::new(func::GateKind::Xor, 1, 2)).unwrap(),
            circuit.add_function_node(func::Gate::new(func::GateKind::Xor, 1, 2)).unwrap(),
            circuit.add_function_node(func::Gate::new(func::GateKind::Xor, 1, 2)).unwrap(),
        ];

        circuit.connect_all(gates[0], &[a_in, b_in, ab_mid]);
        circuit.connect_all(gates[1], &[ab_mid, c_in, abc_mid]);
        circuit.connect_all(gates[2], &[abc_mid, d_in, abcd_mid]);
        circuit.connect_all(gates[3], &[abcd_mid, e_in, out]);
        circuit.run(&[a_in, b_in, c_in, d_in, e_in]);

        assert_eq!(circuit.get_output(out_g), bitarr![1]);
    }

    #[test]
    fn oscillate() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();


        let a_in = circuit.add_value_node();
        let gate = circuit.add_function_node(func::Not::new(1)).unwrap();
        
        circuit.connect_all(gate, &[a_in, a_in]);
        assert!(circuit.replace_value(a_in, bitarr![1]).is_ok());
        circuit.run(&[a_in]);

        assert!(circuit.state().get_issues(a_in).contains(&ValueIssue::OscillationDetected), "Node 'in' should oscillate");
    }

    #[test]
    fn splitter_drive_joined() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();
        let splitter = circuit.add_function_node(func::Splitter::new_asc(8)).unwrap();

        let (joined_gate, joined_node) = circuit.add_input(bitarr![Z; 8]);
        let split_nodes: [_; 8] = std::array::from_fn(|_| circuit.add_value_node());
        circuit.connect_all(splitter, &{
            std::iter::chain([joined_node], split_nodes).collect::<Vec<_>>()
        });

        let inputs = [
            BitState::Low,
            BitState::High,
            BitState::Imped,
            BitState::Unk,
            BitState::Low,
            BitState::High,
            BitState::Imped,
            BitState::Unk,
        ];
        let joined = BitArray::from_iter(inputs);
        let split = inputs.map(|st| BitArray::from_iter([st]));
        assert!(circuit.set_input(joined_gate, joined).is_ok());
        circuit.run(&[joined_node]);
        assert_eq!(split_nodes.map(|n| circuit.state().get_node_value(n)), split);
    }

    #[test]
    fn splitter_drive_split() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();
        let splitter = circuit.add_function_node(func::Splitter::new_asc(8)).unwrap();

        let joined_node = circuit.add_value_node();
        let (split_gates, split_nodes): (Vec<_>, Vec<_>) = {
            std::iter::repeat_with(|| circuit.add_input(bitarr![Z]))
                .take(8)
                .collect()
        };
        circuit.connect_all(splitter, &{
            std::iter::chain([joined_node], split_nodes.iter().copied()).collect::<Vec<_>>()
        });
        let inputs = [
            BitState::Unk,
            BitState::Imped,
            BitState::High,
            BitState::Low,
            BitState::Unk,
            BitState::Imped,
            BitState::High,
            BitState::Low,
        ];
        let joined = BitArray::from_iter(inputs);
        let split = inputs.map(|st| BitArray::from_iter([st]));
        for (g, a) in std::iter::zip(split_gates, split) {
            assert!(circuit.set_input(g, a).is_ok());
        }
        circuit.run(&split_nodes);
        assert_eq!(circuit.state().get_node_value(joined_node), joined);
    }

    #[test]
    fn splitter_short_recovers() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        let (joined_g, joined) = circuit.add_input(bitarr![0, 0]);
        let (split0_g, split0) = circuit.add_input(bitarr![1]);
        let split1 = circuit.add_value_node();
        let splitter = circuit.add_function_node(func::Splitter::new_asc(2)).unwrap();
        circuit.connect_all(splitter, &[joined, split0, split1]);
        circuit.propagate();

        // both sides drive bit 0
        assert_eq!(circuit.state().get_node_value(joined), BitArray::from_iter([BitState::Unk, BitState::Low]));
        assert_eq!(circuit.state().get_node_value(split0), bitarr![X]);
        assert_eq!(circuit.state().get_node_value(split1), bitarr![0]);
        assert!(circuit.state().get_issues(joined).contains(&ValueIssue::ShortCircuit), "Node 'joined' should short circuit");
        assert!(circuit.state().get_issues(split0).contains(&ValueIssue::ShortCircuit), "Node 'split0' should short circuit");
        assert!(circuit.state().get_issues(split1).is_empty(), "Node 'split1' should not short circuit");

        // stopping driving the split side gets rid of X
        assert!(circuit.set_input(split0_g, bitarr![Z]).is_ok());
        circuit.propagate();
        assert_eq!(circuit.state().get_node_value(joined), bitarr![0, 0]);
        assert_eq!(circuit.state().get_node_value(split0), bitarr![0]);
        assert!(circuit.state().get_issues(joined).is_empty(), "Node 'joined' should no longer short circuit");
        assert!(circuit.state().get_issues(split0).is_empty(), "Node 'split0' should no longer short circuit");

        // drives from split side only
        assert!(circuit.set_input(joined_g, bitarr![Z, Z]).is_ok());
        assert!(circuit.set_input(split0_g, bitarr![1]).is_ok());
        circuit.propagate();
        assert_eq!(circuit.state().get_node_value(joined), BitArray::from_iter([BitState::High, BitState::Imped]));
        assert_eq!(circuit.state().get_node_value(split1), bitarr![Z]);
    }

    #[test]
    fn splitter_loop() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        // two splitters connecting the same wires in parallel
        let (joined_g, joined) = circuit.add_input(BitArray::from_iter([BitState::High, BitState::Low]));
        let split = [circuit.add_value_node(), circuit.add_value_node()];
        let splitters = [
            circuit.add_function_node(func::Splitter::new_asc(2)).unwrap(),
            circuit.add_function_node(func::Splitter::new_asc(2)).unwrap(),
        ];
        for s in splitters {
            circuit.connect_all(s, &[joined, split[0], split[1]]);
        }
        circuit.propagate();
        assert_eq!(split.map(|n| circuit.state().get_node_value(n)), [bitarr![1], bitarr![0]]);

        // stopping driving the wires makes them float
        assert!(circuit.set_input(joined_g, bitarr![Z, Z]).is_ok());
        circuit.propagate();
        assert_eq!(circuit.state().get_node_value(joined), bitarr![Z, Z]);
        assert_eq!(split.map(|n| circuit.state().get_node_value(n)), [bitarr![Z], bitarr![Z]]);
    }

    #[test]
    fn splitter_chain() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        // split a 4-bit wire, then rejoin the bits in reverse order
        let input = BitArray::from_iter([BitState::High, BitState::High, BitState::Low, BitState::Imped]);
        let (inp_g, inp) = circuit.add_input(input);
        let (out_g, out) = circuit.add_output(4);
        let mid: [_; 4] = std::array::from_fn(|_| circuit.add_value_node());
        let split = circuit.add_function_node(func::Splitter::new_asc(4)).unwrap();
        let rejoin = circuit.add_function_node(func::Splitter::new_asc(4)).unwrap();
        circuit.connect_all(split, &[inp, mid[0], mid[1], mid[2], mid[3]]);
        circuit.connect_all(rejoin, &[out, mid[3], mid[2], mid[1], mid[0]]);
        circuit.propagate();

        let reversed = BitArray::from_iter(input.into_iter().rev());
        assert_eq!(circuit.get_output(out_g), reversed);

        // removing middle wire disconnects that bit
        circuit.remove_value_node(mid[0]);
        circuit.propagate();
        assert_eq!(circuit.get_output(out_g), reversed.with(3, BitState::Imped));

        assert!(circuit.set_input(inp_g, bitarr![0, 0, 0, 0]).is_ok());
        circuit.propagate();
        assert_eq!(circuit.get_output(out_g), BitArray::from_iter([BitState::Low, BitState::Low, BitState::Low, BitState::Imped]));
    }

    #[test]
    fn splitter_partial_bits() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        // low bits are driven by one splitter and high bits by another
        let (_, joined) = circuit.add_output(4);
        let [(lo0_g, lo0), (_, lo1), (_, hi0), (_, hi1)] = [
            circuit.add_input(bitarr![1]),
            circuit.add_input(bitarr![0]),
            circuit.add_input(bitarr![0]),
            circuit.add_input(bitarr![1]),
        ];
        let [lo_splitter, hi_splitter] = [
            circuit.add_function_node(func::Splitter::new_asc(4)).unwrap(),
            circuit.add_function_node(func::Splitter::new_asc(4)).unwrap(),
        ];
        circuit.connect_all(lo_splitter, &[joined, lo0, lo1]);
        circuit.connect_one(joined, FunctionPort { gate: hi_splitter, index: 0 });
        circuit.connect_one(hi0, FunctionPort { gate: hi_splitter, index: 3 });
        circuit.connect_one(hi1, FunctionPort { gate: hi_splitter, index: 4 });
        circuit.propagate();

        let expected = BitArray::from_iter([BitState::High, BitState::Low, BitState::Low, BitState::High]);
        assert_eq!(circuit.state().get_node_value(joined), expected);
        assert!(circuit.state().get_issues(joined).is_empty(), "Node 'joined' should not short circuit");

        // updating through one splitter leaves the other splitter's bits alone
        assert!(circuit.set_input(lo0_g, bitarr![0]).is_ok());
        circuit.propagate();
        assert_eq!(circuit.state().get_node_value(joined), expected.with(0, BitState::Low));
    }

    #[test]
    fn register() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        let inputs = bitarr![1, 0, 1, 0, 1, 0, 1, 0];
        let nodes @ [(din_g, din), (enable_g, enable), (clock_g, clock), (clear_g, clear), (dout_g, _)] = [
            circuit.add_input(inputs),
            circuit.add_input(bitarr![0]),
            circuit.add_input(bitarr![0]),
            circuit.add_input(bitarr![0]),
            circuit.add_output(8),
        ];
        let nodes = nodes.map(|(_, n)| n);

        let reg = circuit.add_function_node(func::Register::new(8)).unwrap();
        circuit.connect_all(reg, &nodes);

        // enable off, clock down
        circuit.run(&[din, enable, clock, clear]);
        assert_eq!(circuit.get_output(dout_g), bitarr![0; 8]);
        
        // enable on, clock down
        assert!(circuit.set_input(enable_g, bitarr![1]).is_ok());
        circuit.run(&[din, enable, clock, clear]);
        assert_eq!(circuit.get_output(dout_g), bitarr![0; 8]);
        
        // enable on, clock up
        assert!(circuit.set_input(clock_g, bitarr![1]).is_ok());
        circuit.run(&[din, enable, clock, clear]);
        assert_eq!(circuit.get_output(dout_g), inputs);
        
        // enable on, clock down
        assert!(circuit.set_input(clock_g, bitarr![0]).is_ok());
        circuit.run(&[din, enable, clock, clear]);
        assert_eq!(circuit.get_output(dout_g), inputs);
        
        // update din
        let neg_inputs = !inputs;
        assert!(circuit.set_input(din_g, BitArray::from_iter(neg_inputs)).is_ok());
        circuit.run(&[din, enable, clock, clear]);
        assert_eq!(circuit.get_output(dout_g), inputs);

        for _ in 0..3 {
            // enable off, clock down
            assert!(circuit.set_input(enable_g, bitarr![0]).is_ok());
            circuit.run(&[din, enable, clock, clear]);
            assert_eq!(circuit.get_output(dout_g), inputs);
    
            // enable off, clock up
            assert!(circuit.set_input(clock_g, bitarr![1]).is_ok());
            circuit.run(&[din, enable, clock, clear]);
            assert_eq!(circuit.get_output(dout_g), inputs);
        }

        // enable off, clock down
        assert!(circuit.set_input(clock_g, bitarr![0]).is_ok());
        circuit.run(&[din, enable, clock, clear]);
        assert_eq!(circuit.get_output(dout_g), inputs);

        // enable on, clock up
        assert!(circuit.set_input(enable_g, bitarr![1]).is_ok());
        assert!(circuit.set_input(clock_g, bitarr![1]).is_ok());
        circuit.run(&[din, enable, clock, clear]);
        assert_eq!(circuit.get_output(dout_g), neg_inputs);

        // reset
        assert!(circuit.set_input(clear_g, bitarr![1]).is_ok());
        circuit.run(&[din, enable, clock, clear]);
        assert_eq!(circuit.get_output(dout_g), bitarr![0; 8]);
        
        // reset, clock down
        assert!(circuit.set_input(clock_g, bitarr![0]).is_ok());
        circuit.run(&[din, enable, clock, clear]);
        assert_eq!(circuit.get_output(dout_g), bitarr![0; 8]);
        
        // reset, clock up
        assert!(circuit.set_input(clock_g, bitarr![1]).is_ok());
        circuit.run(&[din, enable, clock, clear]);
        assert_eq!(circuit.get_output(dout_g), bitarr![0; 8]);
    }

    #[test]
    fn double_input() {
        let mut forest = CircuitForest::new();
        let mut circuit = forest.new_circuit();

        let inp1 = circuit.add_function_node(func::Input::new(1)).unwrap();
        let inp2 = circuit.add_function_node(func::Input::new(1)).unwrap();
        let value = circuit.add_value_node();

        assert!(circuit.set_input(inp1, bitarr![0]).is_ok());
        assert!(circuit.set_input(inp2, bitarr![0]).is_ok());
        
        circuit.connect_all(inp1, &[value]);
        circuit.propagate();
        assert_eq!(circuit.state().get_node_value(value), bitarr![0]);
        
        circuit.connect_all(inp2, &[value]);
        circuit.propagate();
        assert_eq!(circuit.state().get_node_value(value), bitarr![0]);

        assert!(circuit.set_input(inp2, bitarr![1]).is_ok());
        circuit.propagate();
        assert_eq!(circuit.state().get_node_value(value), bitarr![X]);
    }
}
