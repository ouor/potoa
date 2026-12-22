//! Which faces belong together, and which groups to ask about (PRD 4.4).

use std::{cmp::Reverse, collections::HashMap};

use crate::ids::{ClusterId, FaceId, PersonId};

pub const DIMENSIONS: usize = 128;

/// SFace vector. Of unit length for one face, shorter for the average of a group.
#[derive(Debug, Clone, PartialEq)]
pub struct Embedding(pub Box<[f32; DIMENSIONS]>);

impl Embedding {
    /// The average of unit vectors. `None` without any.
    pub fn average<'a>(faces: impl IntoIterator<Item = &'a Self>) -> Option<Self> {
        let mut faces = faces.into_iter();
        let mut average = faces.next()?.clone();
        for (index, face) in faces.enumerate() {
            mix(&mut average.0, index + 1, &face.0, 1);
        }
        Some(average)
    }

    /// Between two averages this is the average similarity of all pairs, which is what
    /// average linkage needs.
    pub fn similarity(&self, other: &Self) -> f32 {
        product(&self.0, &other.0)
    }
}

/// Cosine similarities. First values from SPIKE.md; children are not measured yet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroupingScores {
    pub join: f32,
    pub ask_from: f32,
}

impl Default for GroupingScores {
    fn default() -> Self {
        Self {
            join: 0.40,
            ask_from: 0.25,
        }
    }
}

/// Average linkage: joins the two most similar groups until none are as similar as `join`.
/// `apart` are faces that people said are different. The result does not depend on the
/// order of the faces.
///
/// Give it only faces that nobody has decided about: what people did never changes here.
///
/// This follows chains of nearest neighbours, which gives the same groups as always
/// joining the best pair because a joined group is never closer to a third one than both
/// of its parts were. It needs no table of all pairs.
pub fn group(mut faces: Vec<(FaceId, Embedding)>, apart: &[(FaceId, FaceId)], join: f32) -> Vec<Vec<FaceId>> {
    faces.sort_unstable_by_key(|(face, _)| *face);
    let mut open = OpenGroups::new(faces, apart);
    let mut finished = Vec::new();
    while !open.faces.is_empty() {
        let tip = open.chain.last().copied().unwrap_or(0);
        if open.chain.is_empty() {
            open.chain.push(tip);
        }
        let before = open.chain.len().checked_sub(2).map(|at| open.chain[at]);
        match open.nearest(tip, before) {
            Some((other, similarity)) if similarity >= join => {
                if Some(other) == before {
                    open.chain.truncate(open.chain.len() - 2);
                    open.join(tip.min(other), tip.max(other));
                } else {
                    open.chain.push(other);
                }
            }
            // Nothing can come closer to it any more.
            _ => {
                open.chain.pop();
                finished.push(open.remove(tip).1);
            }
        }
    }
    for faces in &mut finished {
        faces.sort_unstable();
    }
    finished.sort_unstable();
    finished
}

/// Groups that may still grow, by index.
struct OpenGroups {
    /// Next to each other in memory, because every step looks at all of them.
    averages: Vec<[f32; DIMENSIONS]>,
    faces: Vec<Vec<FaceId>>,
    apart: Vec<(usize, usize)>,
    /// Each is the nearest neighbour of the one before.
    chain: Vec<usize>,
}

impl OpenGroups {
    fn new(faces: Vec<(FaceId, Embedding)>, apart: &[(FaceId, FaceId)]) -> Self {
        let index: HashMap<FaceId, usize> = faces
            .iter()
            .enumerate()
            .map(|(i, (face, _))| (*face, i))
            .collect();
        let apart = apart
            .iter()
            .filter_map(|(a, b)| Some((*index.get(a)?, *index.get(b)?)));
        Self {
            apart: apart.collect(),
            averages: faces.iter().map(|(_, vector)| *vector.0).collect(),
            faces: faces.into_iter().map(|(face, _)| vec![face]).collect(),
            chain: Vec::new(),
        }
    }

    /// `before` wins a tie, so that a chain always ends.
    fn nearest(&self, of: usize, before: Option<usize>) -> Option<(usize, f32)> {
        let forbidden: Vec<usize> = self
            .apart
            .iter()
            .filter(|(a, b)| *a == of || *b == of)
            .map(|(a, b)| if *a == of { *b } else { *a })
            .collect();
        let average = &self.averages[of];
        let mut best = before.map(|other| (other, product(average, &self.averages[other])));
        for (other, other_average) in self.averages.iter().enumerate() {
            let similarity = product(average, other_average);
            if best.is_none_or(|(_, highest)| similarity > highest)
                && other != of
                && !forbidden.contains(&other)
            {
                best = Some((other, similarity));
            }
        }
        best
    }

    fn join(&mut self, kept: usize, gone: usize) {
        for (a, b) in &mut self.apart {
            for side in [a, b] {
                if *side == gone {
                    *side = kept;
                }
            }
        }
        let (average, faces) = self.remove(gone);
        mix(
            &mut self.averages[kept],
            self.faces[kept].len(),
            &average,
            faces.len(),
        );
        self.faces[kept].extend(faces);
    }

    /// The last group takes the free index.
    fn remove(&mut self, index: usize) -> ([f32; DIMENSIONS], Vec<FaceId>) {
        let last = self.faces.len() - 1;
        self.apart.retain(|(a, b)| *a != index && *b != index);
        let pairs = self.apart.iter_mut().flat_map(|(a, b)| [a, b]);
        for place in pairs.chain(&mut self.chain) {
            if *place == last {
                *place = index;
            }
        }
        (self.averages.swap_remove(index), self.faces.swap_remove(index))
    }
}

fn product(a: &[f32; DIMENSIONS], b: &[f32; DIMENSIONS]) -> f32 {
    // Eight sums side by side, so that the compiler can use vector instructions.
    let mut sums = [0.0_f32; 8];
    for (a, b) in a.as_chunks::<8>().0.iter().zip(b.as_chunks::<8>().0) {
        for lane in 0..8 {
            sums[lane] += a[lane] * b[lane];
        }
    }
    sums.iter().sum()
}

/// Makes `average` the average of both groups.
fn mix(average: &mut [f32; DIMENSIONS], count: usize, other: &[f32; DIMENSIONS], other_count: usize) {
    let part = other_count as f32 / (count + other_count) as f32;
    for (a, b) in average.iter_mut().zip(other) {
        *a += (b - *a) * part;
    }
}

/// A stored group as far as the questions need it.
#[derive(Debug, Clone)]
pub struct Cluster {
    pub id: ClusterId,
    pub person: Option<PersonId>,
    pub photos: u32,
    pub faces: u32,
    pub average: Embedding,
}

/// "같은 사람인가요?"
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Question {
    /// The named one first, if there is one.
    pub clusters: [ClusterId; 2],
    pub similarity: f32,
}

/// A person can have several clusters. To the user they are one side of a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Side {
    Person(PersonId),
    Cluster(ClusterId),
}

/// Single faces look like many people.
const FACES_TO_SPEAK_FOR_A_PERSON: u32 = 3;
const PHOTOS_TO_ASK_WITHOUT_A_NAME: u32 = 2;

/// Most similar first, one for each two sides. `answered` are pairs of clusters.
///
/// Also asks above [`GroupingScores::join`]: groups that people decided about do not grow
/// by themselves (PPL-8).
pub fn questions(
    clusters: &[Cluster],
    answered: &[(ClusterId, ClusterId)],
    scores: GroupingScores,
) -> Vec<Question> {
    let side = |cluster: &Cluster| cluster.person.map_or(Side::Cluster(cluster.id), Side::Person);
    let sides: HashMap<ClusterId, Side> = clusters.iter().map(|c| (c.id, side(c))).collect();
    let answered: Vec<(Side, Side)> = answered
        .iter()
        .filter_map(|(a, b)| Some((*sides.get(a)?, *sides.get(b)?)))
        .collect();

    let mut named: HashMap<PersonId, Vec<&Cluster>> = HashMap::new();
    let mut unnamed: Vec<&Cluster> = Vec::new();
    for cluster in clusters {
        match cluster.person {
            Some(person) => named.entry(person).or_default().push(cluster),
            None => unnamed.push(cluster),
        }
    }
    for clusters in named.values_mut() {
        clusters.sort_unstable_by_key(|cluster| (Reverse(cluster.faces), cluster.id));
        let clear = |cluster: &&Cluster| cluster.faces >= FACES_TO_SPEAK_FOR_A_PERSON;
        let count = clusters.iter().take_while(|cluster| clear(cluster)).count();
        clusters.truncate(count.max(1));
    }

    let ask = |a: &Cluster, b: &Cluster| {
        let similarity = a.average.similarity(&b.average);
        let pair = (side(a), side(b));
        (similarity >= scores.ask_from && !answered.contains(&pair) && !answered.contains(&(pair.1, pair.0)))
            .then_some(Question {
                clusters: [a.id, b.id],
                similarity,
            })
    };
    let mut questions = Vec::new();
    for person in named.values() {
        for cluster in &unnamed {
            let closest = person.iter().filter_map(|own| ask(own, cluster));
            questions.extend(closest.max_by(|a, b| a.similarity.total_cmp(&b.similarity)));
        }
    }
    unnamed.retain(|cluster| cluster.photos >= PHOTOS_TO_ASK_WITHOUT_A_NAME);
    for (index, a) in unnamed.iter().enumerate() {
        questions.extend(unnamed[index + 1..].iter().filter_map(|b| ask(a, b)));
    }
    questions.sort_unstable_by(|a, b| {
        let similarity = b.similarity.total_cmp(&a.similarity);
        similarity.then(a.clusters.cmp(&b.clusters))
    });
    questions
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unit vector in a plane: the similarity of two is the cosine of their angle.
    fn at(degrees: f32) -> Embedding {
        let mut vector = Box::new([0.0; DIMENSIONS]);
        (vector[0], vector[1]) = (degrees.to_radians().cos(), degrees.to_radians().sin());
        Embedding(vector)
    }

    fn faces(degrees: &[f32]) -> Vec<(FaceId, Embedding)> {
        let ids = (1..).map(FaceId);
        ids.zip(degrees.iter().map(|&angle| at(angle))).collect()
    }

    fn ids(groups: &[Vec<FaceId>]) -> Vec<Vec<u32>> {
        let plain = |group: &Vec<FaceId>| group.iter().map(|face| face.0).collect();
        groups.iter().map(plain).collect()
    }

    /// Spread like people are: the same pseudo random numbers every time.
    pub fn crowd(people: usize, photos: usize) -> Vec<(FaceId, Embedding)> {
        let mut state = 7_u64;
        let mut random = move || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 40) as f32 / (1_u64 << 24) as f32 - 0.5
        };
        let mut faces = Vec::new();
        for _ in 0..people {
            let person: [f32; DIMENSIONS] = std::array::from_fn(|_| random());
            for _ in 0..photos {
                let mut face = Box::new(person.map(|value| value + 0.8 * random()));
                let length = face.iter().map(|v| v * v).sum::<f32>().sqrt();
                face.iter_mut().for_each(|value| *value /= length);
                faces.push((FaceId(faces.len() as u32 + 1), Embedding(face)));
            }
        }
        faces
    }

    #[test]
    fn similar_faces_are_joined_in_any_order() {
        let forward = faces(&[0.0, 10.0, 90.0, 100.0, 200.0]);
        let mut backward = forward.clone();
        backward.reverse();
        let groups = group(forward, &[], 0.8);
        assert_eq!(ids(&groups), [vec![1, 2], vec![3, 4], vec![5]]);
        assert_eq!(group(backward, &[], 0.8), groups);
        assert!(group(Vec::new(), &[], 0.8).is_empty());
    }

    #[test]
    fn the_average_counts_and_not_the_closest_face() {
        // 0 and 40 join; 80 is close to 40 only.
        let groups = group(faces(&[0.0, 40.0, 81.0]), &[], 0.7);
        assert_eq!(ids(&groups), [vec![1, 2], vec![3]]);
    }

    #[test]
    fn equal_faces_end_in_one_group() {
        assert_eq!(group(faces(&[5.0; 30]), &[], 0.4).len(), 1);
    }

    #[test]
    fn different_people_stay_apart_even_through_others() {
        let faces = faces(&[0.0, 1.0, 2.0, 3.0]);
        let groups = group(faces, &[(FaceId(1), FaceId(4))], 0.4);
        assert_eq!(groups.len(), 2);
        let holds = |face| groups.iter().position(|group| group.contains(&FaceId(face)));
        assert_ne!(holds(1), holds(4));
    }

    #[test]
    fn it_is_the_same_as_always_joining_the_best_pair() {
        let faces = crowd(12, 6);
        let mut slow: Vec<Vec<usize>> = (0..faces.len()).map(|index| vec![index]).collect();
        let linkage = |a: &[usize], b: &[usize]| {
            let pairs = a.iter().flat_map(|&x| b.iter().map(move |&y| (x, y)));
            let sum: f32 = pairs.map(|(x, y)| faces[x].1.similarity(&faces[y].1)).sum();
            sum / (a.len() * b.len()) as f32
        };
        loop {
            let mut best = (0.4, None);
            for a in 0..slow.len() {
                for b in a + 1..slow.len() {
                    let similarity = linkage(&slow[a], &slow[b]);
                    if similarity >= best.0 {
                        best = (similarity, Some((a, b)));
                    }
                }
            }
            let Some((a, b)) = best.1 else { break };
            let joined = slow.remove(b);
            slow[a].extend(joined);
        }
        let mut slow: Vec<Vec<FaceId>> = slow
            .into_iter()
            .map(|group| {
                let mut group: Vec<_> = group.into_iter().map(|index| faces[index].0).collect();
                group.sort_unstable();
                group
            })
            .collect();
        slow.sort_unstable();
        assert_eq!(group(faces, &[], 0.4), slow);
    }

    #[test]
    #[ignore = "takes long without optimization"]
    fn time_for_a_big_library() {
        for (people, photos) in [(1000, 20), (10_000, 2), (20_000, 1)] {
            let faces = crowd(people, photos);
            let start = std::time::Instant::now();
            let groups = group(faces, &[], 0.4).len();
            eprintln!(
                "{people} people in {photos}: {groups} groups, {:?}",
                start.elapsed()
            );
        }
    }

    fn cluster(id: u32, person: Option<u32>, photos: u32, degrees: f32) -> Cluster {
        Cluster {
            id: ClusterId(id),
            person: person.map(PersonId),
            photos,
            faces: photos,
            average: at(degrees),
        }
    }

    fn asked(clusters: &[Cluster], answered: &[(ClusterId, ClusterId)]) -> Vec<[u32; 2]> {
        let questions = questions(clusters, answered, GroupingScores::default());
        questions.iter().map(|q| q.clusters.map(|id| id.0)).collect()
    }

    #[test]
    fn single_faces_are_asked_about_people_only() {
        let person = cluster(1, Some(1), 5, 0.0);
        let clusters = [person, cluster(2, None, 1, 70.0), cluster(3, None, 1, 71.0)];
        assert_eq!(asked(&clusters, &[]), [[1, 2], [1, 3]]);
        let clusters = [cluster(2, None, 2, 0.0), cluster(3, None, 2, 71.0)];
        assert_eq!(asked(&clusters, &[]), [[2, 3]]);
        let clusters = [cluster(2, None, 2, 0.0), cluster(3, None, 2, 80.0)];
        assert!(asked(&clusters, &[]).is_empty());
    }

    #[test]
    fn a_person_is_one_side_whatever_the_number_of_clusters() {
        let clusters = [
            cluster(1, Some(1), 5, 0.0),
            cluster(2, Some(1), 4, 60.0),
            // Too few faces to compare with.
            cluster(3, Some(1), 1, 80.0),
            cluster(4, Some(2), 5, 65.0),
            cluster(5, None, 2, 50.0),
        ];
        // Nobody is asked whether two names are the same person.
        assert_eq!(asked(&clusters, &[]), [[2, 5], [4, 5]]);
        // "Different" was said about another cluster of the same person.
        assert_eq!(asked(&clusters, &[(ClusterId(5), ClusterId(1))]), [[4, 5]]);
    }
}
