//! YuNet: boxes and five points of every face.

use ort::{
    session::{Session, SessionOutputs},
    value::TensorRef,
};
use potoa_core::{AppResult, ports::RgbImage};

use crate::failed;

const LOWEST_SCORE: f32 = 0.7;
/// Boxes that share more than this part are the same face.
const SAME_FACE: f32 = 0.3;
/// The model works on whole blocks of its coarsest grid.
const BLOCK: usize = 32;
const STRIDES: [usize; 3] = [8, 16, 32];

/// In pixels of the photo.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    /// Eyes, tip of the nose and corners of the mouth, those on the left of the picture
    /// first.
    pub points: [[f32; 2]; 5],
    pub score: f32,
}

pub fn faces(detector: &mut Session, photo: &RgbImage) -> AppResult<Vec<Face>> {
    let (width, height) = (photo.width as usize, photo.height as usize);
    let columns = width.next_multiple_of(BLOCK);
    let rows = height.next_multiple_of(BLOCK);
    // Blue, green, red planes from 0 to 255, black at the right and bottom.
    let plane = columns * rows;
    let mut input = vec![0.0_f32; 3 * plane];
    for (y, line) in photo.pixels.chunks_exact(width * 3).enumerate() {
        for (x, pixel) in line.chunks_exact(3).enumerate() {
            for (channel, value) in pixel.iter().rev().enumerate() {
                input[channel * plane + y * columns + x] = f32::from(*value);
            }
        }
    }
    let shape = [1, 3, rows as i64, columns as i64];
    let input = TensorRef::from_array_view((shape, &input[..])).map_err(|_| failed("photo input"))?;
    let outputs = detector
        .run(ort::inputs!["input" => input])
        .map_err(|_| failed("detector"))?;
    let mut faces = Vec::new();
    for stride in STRIDES {
        read_grid(&outputs, stride, columns / stride, &mut faces)?;
    }
    Ok(without_doubles(faces))
}

fn read_grid(
    outputs: &SessionOutputs<'_>,
    stride: usize,
    columns: usize,
    faces: &mut Vec<Face>,
) -> AppResult<()> {
    let output = |name: &str| {
        let value = outputs
            .get(format!("{name}_{stride}"))
            .ok_or_else(|| failed("detector output"))?;
        let (_, values) = value
            .try_extract_tensor::<f32>()
            .map_err(|_| failed("detector output"))?;
        Ok(values)
    };
    let (class, object, boxes, points) = (output("cls")?, output("obj")?, output("bbox")?, output("kps")?);
    let scale = stride as f32;
    let cells = class
        .iter()
        .zip(object)
        .zip(boxes.as_chunks::<4>().0)
        .zip(points.as_chunks::<10>().0);
    for (index, (((class, object), area), points)) in cells.enumerate() {
        let score = (class.clamp(0.0, 1.0) * object.clamp(0.0, 1.0)).sqrt();
        if score < LOWEST_SCORE {
            continue;
        }
        let (column, row) = ((index % columns) as f32, (index / columns) as f32);
        let (width, height) = (area[2].exp() * scale, area[3].exp() * scale);
        faces.push(Face {
            left: (column + area[0]) * scale - width / 2.0,
            top: (row + area[1]) * scale - height / 2.0,
            width,
            height,
            points: std::array::from_fn(|n| {
                [
                    (points[2 * n] + column) * scale,
                    (points[2 * n + 1] + row) * scale,
                ]
            }),
            score,
        });
    }
    Ok(())
}

/// Keeps the best of boxes that overlap.
fn without_doubles(mut faces: Vec<Face>) -> Vec<Face> {
    faces.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Face> = Vec::new();
    for face in faces {
        if kept.iter().all(|better| shared(better, &face) <= SAME_FACE) {
            kept.push(face);
        }
    }
    kept
}

/// Intersection over union.
fn shared(a: &Face, b: &Face) -> f32 {
    let overlap =
        |a: f32, a_size: f32, b: f32, b_size: f32| ((a + a_size).min(b + b_size) - a.max(b)).max(0.0);
    let both = overlap(a.left, a.width, b.left, b.width) * overlap(a.top, a.height, b.top, b.height);
    both / (a.width * a.height + b.width * b.height - both)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(left: f32, score: f32) -> Face {
        Face {
            left,
            top: 0.0,
            width: 10.0,
            height: 10.0,
            points: [[0.0; 2]; 5],
            score,
        }
    }

    #[test]
    fn the_best_of_overlapping_boxes_stays() {
        let faces = without_doubles(vec![
            face(0.0, 0.8),
            face(2.0, 0.9),
            face(9.0, 0.7),
            face(30.0, 0.7),
        ]);
        let kept: Vec<f32> = faces.iter().map(|face| face.left).collect();
        assert_eq!(kept, [2.0, 9.0, 30.0]);
    }
}
