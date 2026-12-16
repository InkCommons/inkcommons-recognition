use super::{scan, GATES, H, POINTS};
use candle_core::{Device, Tensor};

fn tensor(data: Vec<f32>, cols: usize) -> Tensor {
    let rows = data.len() / cols;
    Tensor::from_vec(data, (rows, cols), &Device::Cpu).unwrap()
}

pub fn affine<const N: usize>(weights: Vec<f32>, bias: Vec<f32>) -> impl Fn(&[f32]) -> Vec<f32> {
    let w = tensor(weights, N);
    let b = tensor(bias, N);
    move |xs| {
        let x = tensor(xs.to_vec(), xs.len() / POINTS);
        x.matmul(&w)
            .unwrap()
            .broadcast_add(&b)
            .unwrap()
            .flatten_all()
            .unwrap()
            .to_vec1()
            .unwrap()
    }
}

fn sigmoid(x: &Tensor) -> candle_core::Result<Tensor> {
    (x.neg()?.exp()? + 1.)?.recip()
}

pub fn recurrent(weights: Vec<f32>) -> impl Fn(&[f32], bool, &mut [f32]) {
    let w = tensor(weights, GATES);
    move |xs, backward, output| {
        let mut h = tensor(vec![0.; H], H);
        let mut c = h.clone();
        scan(xs, backward, output, |x, dst| {
            let g = (tensor(x.to_vec(), GATES) + h.matmul(&w).unwrap()).unwrap();
            let gates = g.chunk(4, 1).unwrap();
            let i = sigmoid(&gates[0]).unwrap();
            let f = sigmoid(&gates[1]).unwrap();
            let o = sigmoid(&gates[3]).unwrap();
            c = ((f * &c).unwrap() + (i * gates[2].tanh().unwrap()).unwrap()).unwrap();
            h = (o * c.tanh().unwrap()).unwrap();
            dst.copy_from_slice(&h.flatten_all().unwrap().to_vec1::<f32>().unwrap());
        });
    }
}
