//! Turns and scales a face so that eyes, nose and mouth are where SFace expects them.

use potoa_core::ports::RgbImage;

pub const SIDE: usize = 112;

/// Where the five points belong in the crop.
const TARGET: [[f32; 2]; 5] = [
    [38.2946, 51.6963],
    [73.5318, 51.5014],
    [56.0252, 71.7366],
    [41.5493, 92.3655],
    [70.7299, 92.2041],
];

/// Red, green and blue planes from 0 to 255. What lies outside of the photo is black.
pub fn crop(photo: &RgbImage, points: &[[f32; 2]; 5]) -> Vec<f32> {
    let back = Similarity::between(&TARGET, points);
    let mut crop = vec![0.0; 3 * SIDE * SIDE];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let pixel = sample(photo, back.apply([x as f32, y as f32]));
            for (channel, value) in pixel.into_iter().enumerate() {
                crop[(channel * SIDE + y) * SIDE + x] = value;
            }
        }
    }
    crop
}

/// Turn, scale and shift: `z -> turn * z + shift` with points as complex numbers.
#[derive(Debug, Clone, Copy)]
struct Similarity {
    turn: [f32; 2],
    shift: [f32; 2],
}

impl Similarity {
    /// The one that brings `from` closest to `to`, measured in the crop as SFace was
    /// trained: found from the photo to the crop, then turned around.
    fn between(crop: &[[f32; 2]; 5], photo: &[[f32; 2]; 5]) -> Self {
        let mean =
            |points: &[[f32; 2]; 5]| [0, 1].map(|axis| points.iter().map(|p| p[axis]).sum::<f32>() / 5.0);
        let (crop_mean, photo_mean) = (mean(crop), mean(photo));
        // forward = sum(conj(z) * w) / sum(|z|^2) with z in the photo and w in the crop.
        let (mut real, mut imaginary, mut spread) = (0.0, 0.0, 0.0);
        for (w, z) in crop.iter().zip(photo) {
            let (zx, zy) = (z[0] - photo_mean[0], z[1] - photo_mean[1]);
            let (wx, wy) = (w[0] - crop_mean[0], w[1] - crop_mean[1]);
            real += zx * wx + zy * wy;
            imaginary += zx * wy - zy * wx;
            spread += zx * zx + zy * zy;
        }
        // back = 1 / forward
        let length = (real * real + imaginary * imaginary).max(f32::MIN_POSITIVE);
        let turn = [real * spread / length, -imaginary * spread / length];
        let mut back = Self {
            turn,
            shift: [0.0; 2],
        };
        let moved = back.apply(crop_mean);
        back.shift = [photo_mean[0] - moved[0], photo_mean[1] - moved[1]];
        back
    }

    fn apply(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        let [a, b] = self.turn;
        [a * x - b * y + self.shift[0], b * x + a * y + self.shift[1]]
    }
}

/// Between the four pixels around the point.
fn sample(photo: &RgbImage, [x, y]: [f32; 2]) -> [f32; 3] {
    let (left, top) = (x.floor(), y.floor());
    let (right_part, bottom_part) = (x - left, y - top);
    let mut result = [0.0; 3];
    for (dx, dy, part) in [
        (0, 0, (1.0 - right_part) * (1.0 - bottom_part)),
        (1, 0, right_part * (1.0 - bottom_part)),
        (0, 1, (1.0 - right_part) * bottom_part),
        (1, 1, right_part * bottom_part),
    ] {
        let (column, row) = (left as i64 + dx, top as i64 + dy);
        if (0..i64::from(photo.width)).contains(&column) && (0..i64::from(photo.height)).contains(&row) {
            let at = (row as usize * photo.width as usize + column as usize) * 3;
            for (sum, value) in result.iter_mut().zip(&photo.pixels[at..at + 3]) {
                *sum += part * f32::from(*value);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_go_where_they_belong() {
        // Twice as big, turned by 90 degrees and moved.
        let points = TARGET.map(|[x, y]| [300.0 - 2.0 * y, 50.0 + 2.0 * x]);
        let back = Similarity::between(&TARGET, &points);
        for (target, point) in TARGET.into_iter().zip(points) {
            let found = back.apply(target);
            assert!((found[0] - point[0]).abs() < 0.01 && (found[1] - point[1]).abs() < 0.01);
        }
    }

    #[test]
    fn pixels_are_mixed_and_black_outside() {
        let photo = RgbImage {
            width: 2,
            height: 1,
            pixels: vec![100, 0, 10, 200, 0, 20],
        };
        assert_eq!(sample(&photo, [0.5, 0.0]), [150.0, 0.0, 15.0]);
        assert_eq!(sample(&photo, [-0.5, 0.0]), [50.0, 0.0, 5.0]);
        assert_eq!(sample(&photo, [5.0, 5.0]), [0.0; 3]);
    }
}
