use super::{Forward, CLASSES, HIDDEN, POINTS, WIDTH};
use burn_backend::{
    ops::{ActivationOps, FloatTensorOps},
    TensorData,
};
use burn_flex::{Flex, FlexTensor};

pub fn model(kernel: Vec<f32>, head: Vec<f32>) -> Forward {
    let tensor =
        |data: Vec<f32>, shape: [usize; 2]| FlexTensor::from_data(TensorData::new(data, shape));
    let w = tensor(kernel, [WIDTH, HIDDEN]);
    let v = tensor(head, [HIDDEN, CLASSES]);
    Box::new(move |patches| {
        let x = tensor(patches, [POINTS, WIDTH]);
        let h = Flex::relu(Flex::float_matmul(x, w.clone()));
        Flex::float_matmul(h, v.clone())
            .into_data()
            .try_into_vec::<f32>()
            .unwrap()
    })
}
