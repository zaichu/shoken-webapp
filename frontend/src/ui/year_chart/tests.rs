use super::*;

#[test]
fn zero_line_and_signed_heights_use_one_scale() {
    let scaled = |values: [i32; 5]| scale(values.map(|v| Some(v.into())));
    assert_eq!(
        scaled([-10, -20, -5, -10, -1]),
        (0., [-50., -100., -25., -50., -5.])
    );
    assert_eq!(scaled([25, -75, 1, 0, -1]), (25., [25., -75., 1., 0., -1.]));
    assert_eq!(scaled([0; 5]), (100., [0.; 5]));
    assert_eq!(
        scale([None, None, None, None, Some(10.into())]),
        (100., [0., 0., 0., 0., 100.])
    );
}
