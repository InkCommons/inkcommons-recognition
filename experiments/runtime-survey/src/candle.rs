use super::{Forward, CLASSES, HIDDEN, POINTS, WIDTH};
use candle_core::{Device, Tensor};

pub fn model(kernel: Vec<f32>, head: Vec<f32>) -> Forward {
    let w = Tensor::from_vec(kernel, (WIDTH, HIDDEN), &Device::Cpu).unwrap();
    let v = Tensor::from_vec(head, (HIDDEN, CLASSES), &Device::Cpu).unwrap();
    Box::new(move |patches| {
        let x = Tensor::from_vec(patches, (POINTS, WIDTH), &Device::Cpu).unwrap();
        let h = x.matmul(&w).unwrap().relu().unwrap();
        h.matmul(&v)
            .unwrap()
            .flatten_all()
            .unwrap()
            .to_vec1()
            .unwrap()
    })
}
