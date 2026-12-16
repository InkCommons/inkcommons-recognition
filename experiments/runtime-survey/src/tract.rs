use super::{Forward, CLASSES, HIDDEN, POINTS, WIDTH};
use tract_core::{
    ops::{einsum::EinSum, math},
    prelude::*,
};

pub fn model(kernel: Vec<f32>, head: Vec<f32>) -> Forward {
    let mut graph = TypedModel::default();
    let x = graph
        .add_source("patches", f32::fact([POINTS, WIDTH]))
        .unwrap();
    let w = graph
        .add_const(
            "kernel",
            Tensor::from_shape(&[WIDTH, HIDDEN], &kernel).unwrap(),
        )
        .unwrap();
    let v = graph
        .add_const(
            "head",
            Tensor::from_shape(&[HIDDEN, CLASSES], &head).unwrap(),
        )
        .unwrap();
    let zero = graph
        .add_const("zero", Tensor::from_shape(&[1, 1], &[0f32]).unwrap())
        .unwrap();
    let matmul = || EinSum::new("mk,kn->mn".parse().unwrap(), f32::datum_type());
    let h = graph.wire_node("conv", matmul(), &[x, w]).unwrap()[0];
    let h = graph.wire_node("relu", math::max(), &[h, zero]).unwrap()[0];
    let out = graph.wire_node("projection", matmul(), &[h, v]).unwrap();
    graph.select_output_outlets(&out).unwrap();
    let plan = graph.into_optimized().unwrap().into_runnable().unwrap();
    Box::new(move |patches| {
        let input = Tensor::from_shape(&[POINTS, WIDTH], &patches).unwrap();
        let out = plan.run(tvec!(input.into())).unwrap();
        out[0]
            .to_plain_array_view::<f32>()
            .unwrap()
            .as_slice()
            .unwrap()
            .to_vec()
    })
}
