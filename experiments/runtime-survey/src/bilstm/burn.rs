use super::{scan, GATES, H, POINTS};
use burn_backend::{
    ops::{ActivationOps, FloatTensorOps},
    TensorData,
};
use burn_flex::{Flex, FlexTensor};

fn tensor(data: Vec<f32>, cols: usize) -> FlexTensor {
    let rows = data.len() / cols;
    FlexTensor::from_data(TensorData::new(data, [rows, cols]))
}

pub fn affine<const N: usize>(weights: Vec<f32>, bias: Vec<f32>) -> impl Fn(&[f32]) -> Vec<f32> {
    let w = tensor(weights, N);
    let b = tensor(bias, N);
    move |xs| {
        let x = tensor(xs.to_vec(), xs.len() / POINTS);
        Flex::float_add(Flex::float_matmul(x, w.clone()), b.clone())
            .into_data()
            .try_into_vec()
            .unwrap()
    }
}

pub fn recurrent(weights: Vec<f32>) -> impl Fn(&[f32], bool, &mut [f32]) {
    let w = tensor(weights, GATES);
    move |xs, backward, output| {
        let mut h = tensor(vec![0.; H], H);
        let mut c = h.clone();
        scan(xs, backward, output, |x, dst| {
            let g = Flex::float_add(
                tensor(x.to_vec(), GATES),
                Flex::float_matmul(h.clone(), w.clone()),
            );
            let gate = |k: usize| {
                Flex::float_slice(g.clone(), &[(..).into(), (k * H..(k + 1) * H).into()])
            };
            c = Flex::float_add(
                Flex::float_mul(Flex::sigmoid(gate(1)), c.clone()),
                Flex::float_mul(Flex::sigmoid(gate(0)), Flex::float_tanh(gate(2))),
            );
            h = Flex::float_mul(Flex::sigmoid(gate(3)), Flex::float_tanh(c.clone()));
            dst.copy_from_slice(h.as_slice().unwrap());
        });
    }
}
