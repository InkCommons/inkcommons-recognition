use super::{scan, GATES, H, POINTS};
use tract_core::{
    ops::{einsum::EinSum, lstm_cell::LstmEpilogue, math},
    prelude::*,
};

fn tensor(data: &[f32], cols: usize) -> Tensor {
    Tensor::from_shape(&[data.len() / cols, cols], data).unwrap()
}

// Build XW + B for either a whole line (constant bias) or one step
// (B is the input projection for this frame). Fuse the latter with the cell.
fn plan(weights: Vec<f32>, cols: usize, bias: Option<Vec<f32>>) -> Arc<TypedRunnableModel> {
    let mut graph = TypedModel::default();
    let rows = if bias.is_some() { POINTS } else { 1 };
    let x = graph
        .add_source("x", f32::fact([rows, weights.len() / cols]))
        .unwrap();
    let w = graph.add_const("weights", tensor(&weights, cols)).unwrap();
    let mm = EinSum::new("mk,kn->mn".parse().unwrap(), f32::datum_type());
    let product = graph.wire_node("matmul", mm, &[x, w]).unwrap()[0];
    let b = match &bias {
        Some(b) => graph.add_const("bias", tensor(b, cols)).unwrap(),
        None => graph
            .add_source("projection", f32::fact([1, GATES]))
            .unwrap(),
    };
    let mut out = graph.wire_node("add", math::add(), &[product, b]).unwrap();
    if bias.is_none() {
        let c = graph.add_source("cell", f32::fact([1, H])).unwrap();
        out = graph
            .wire_node("step", LstmEpilogue { hidden: H }, &[out[0], c])
            .unwrap();
    }
    graph.select_output_outlets(&out).unwrap();
    graph.into_optimized().unwrap().into_runnable().unwrap()
}

pub fn affine<const N: usize>(weights: Vec<f32>, bias: Vec<f32>) -> impl Fn(&[f32]) -> Vec<f32> {
    let run = plan(weights, N, Some(bias));
    move |xs| {
        let result = run
            .run(tvec!(tensor(xs, xs.len() / POINTS).into()))
            .unwrap();
        result[0]
            .to_plain_array_view::<f32>()
            .unwrap()
            .as_slice()
            .unwrap()
            .to_vec()
    }
}

pub fn recurrent(weights: Vec<f32>) -> impl Fn(&[f32], bool, &mut [f32]) {
    let run = plan(weights, GATES, None);
    move |xs, backward, output| {
        let mut h = tensor(&[0.; H], H).into_tvalue();
        let mut c = h.clone();
        scan(xs, backward, output, |x, dst| {
            let result = run
                .run(tvec!(h.clone(), tensor(x, GATES).into(), c.clone()))
                .unwrap();
            h = result[0].clone();
            c = result[1].clone();
            dst.copy_from_slice(h.to_plain_array_view::<f32>().unwrap().as_slice().unwrap());
        });
    }
}
