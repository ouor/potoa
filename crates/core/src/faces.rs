//! Which faces belong together, and which groups to ask about (PRD 4.4).

use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap, HashSet},
};

use crate::ids::{ClusterId, FaceId, PersonId, PhotoId};

pub const DIMENSIONS: usize = 128;

/// What all children have in common for SFace: the average vector of 352 children in COCO
/// photos (`tools/model-bench/child_faces.py`). The model learned from adults, so to it
/// one child looks much like any other.
#[rustfmt::skip]
pub const CHILDHOOD: [f32; DIMENSIONS] = [
    -0.0537, -0.0099, 0.0635, 0.0129, 0.0436, 0.0459, -0.0292, -0.0679,
    -0.0501, 0.0187, 0.0689, 0.0992, 0.0367, 0.0074, 0.0180, 0.0129,
    -0.0308, -0.0149, -0.0222, 0.0021, 0.0485, -0.0277, 0.0162, -0.0485,
    0.0271, 0.0220, -0.0328, 0.0030, 0.0129, -0.0149, 0.0295, 0.0066,
    0.0246, 0.0071, -0.0146, -0.0185, 0.0024, 0.0173, 0.0159, -0.0186,
    -0.0071, 0.0118, 0.0023, -0.0104, 0.0490, -0.0584, -0.0303, -0.0511,
    0.0041, 0.0389, -0.0032, 0.0000, -0.0183, 0.0192, 0.0339, 0.0086,
    0.0386, -0.1051, -0.0228, -0.0096, -0.0128, -0.0054, -0.0881, -0.0282,
    0.0407, -0.0008, 0.0740, 0.0237, -0.0368, 0.0447, -0.0399, -0.0034,
    0.0240, -0.0647, 0.0366, -0.0131, 0.0231, -0.0287, -0.0942, -0.0465,
    -0.0233, 0.0074, -0.0501, -0.0048, -0.0381, 0.0242, 0.0249, -0.0641,
    0.0331, -0.0160, -0.0299, 0.0630, 0.0564, 0.0732, -0.0171, -0.0490,
    -0.0463, 0.0474, -0.0207, 0.0425, -0.0272, 0.0493, -0.0343, -0.0183,
    -0.0304, -0.0643, -0.0061, -0.0495, 0.0385, 0.0312, 0.0814, 0.0180,
    -0.0582, -0.0835, 0.0521, 0.0318, -0.0269, 0.0259, -0.0144, 0.0588,
    0.0388, -0.0005, 0.0321, 0.0016, 0.0176, -0.0567, -0.0233, -0.0365,
];

/// SFace vector. Of unit length for one face, shorter for the average of a group.
#[derive(Debug, Clone, PartialEq)]
pub struct Embedding(pub Box<[f32; DIMENSIONS]>);

impl Embedding {
    /// From what the model says about a face, which is also what the database keeps, to
    /// what tells people apart. All similarities here are between these.
    pub fn telling(mut said: Box<[f32; DIMENSIONS]>) -> Self {
        for (value, common) in said.iter_mut().zip(CHILDHOOD) {
            *value -= common;
        }
        let length = product(&said, &said).sqrt();
        said.iter_mut().for_each(|value| *value /= length);
        Self(said)
    }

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

/// Cosine similarities, chosen with children of COCO and adults of LFW (tools/model-bench/face_bench.py).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroupingScores {
    pub join: f32,
    pub ask_from: f32,
}

impl Default for GroupingScores {
    fn default() -> Self {
        Self {
            join: 0.50,
            ask_from: 0.40,
        }
    }
}

/// Average linkage: joins the two most similar groups until none are as similar as `join`.
/// `apart` are faces of different people. The result does not depend on the
/// order of the faces.
///
/// Give it only faces that nobody has decided about: what people did never changes here.
///
/// This follows chains of nearest neighbours, which gives the same groups as always
/// joining the best pair because a joined group is never closer to a third one than both
/// of its parts were. It needs no table of all pairs.
///
/// Can take many seconds, so it asks again and again whether to `go_on`. `None`: stopped.
pub fn group(
    mut faces: Vec<(FaceId, Embedding)>,
    apart: &[(FaceId, FaceId)],
    join: f32,
    go_on: &dyn Fn() -> bool,
) -> Option<Vec<Vec<FaceId>>> {
    faces.sort_unstable_by_key(|(face, _)| *face);
    let mut finished = Vec::new();
    for faces in neighbourhoods(faces, join, go_on)? {
        finished.extend(group_neighbours(faces, apart, join, go_on)?);
    }
    finished.sort_unstable();
    Some(finished)
}

/// Splits the faces so that no group can reach over two parts. An average of similarities
/// is never above the highest one, so two groups join only if two of their faces are that
/// similar. Most faces have few such neighbours, and looking at every pair once here is
/// much less work than looking at all groups again for each one that grows.
fn neighbourhoods(
    faces: Vec<(FaceId, Embedding)>,
    join: f32,
    go_on: &dyn Fn() -> bool,
) -> Option<Vec<Vec<(FaceId, Embedding)>>> {
    /// For what rounding does to averages.
    const SLACK: f32 = 0.001;
    let vectors: Vec<[f32; DIMENSIONS]> = faces.iter().map(|(_, vector)| *vector.0).collect();
    // Each points to an earlier face of its part, the first one to itself.
    let mut parts: Vec<usize> = (0..faces.len()).collect();
    let first = |parts: &mut [usize], mut face: usize| {
        while parts[face] != face {
            parts[face] = parts[parts[face]];
            face = parts[face];
        }
        face
    };
    for (a, vector) in vectors.iter().enumerate() {
        if !go_on() {
            return None;
        }
        for (b, other) in vectors[..a].iter().enumerate() {
            if product(vector, other) >= join - SLACK {
                let (a, b) = (first(&mut parts, a), first(&mut parts, b));
                parts[a.max(b)] = a.min(b);
            }
        }
    }
    let mut split: BTreeMap<usize, Vec<_>> = BTreeMap::new();
    for (index, face) in faces.into_iter().enumerate() {
        split.entry(first(&mut parts, index)).or_default().push(face);
    }
    Some(split.into_values().collect())
}

fn group_neighbours(
    faces: Vec<(FaceId, Embedding)>,
    apart: &[(FaceId, FaceId)],
    join: f32,
    go_on: &dyn Fn() -> bool,
) -> Option<Vec<Vec<FaceId>>> {
    let mut open = OpenGroups::new(faces, apart);
    let mut finished = Vec::new();
    while !open.faces.is_empty() {
        if !go_on() {
            return None;
        }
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
    Some(finished)
}

/// Groups that may still grow, by index.
struct OpenGroups {
    /// Next to each other in memory, because every step looks at all of them.
    averages: Vec<[f32; DIMENSIONS]>,
    faces: Vec<Vec<FaceId>>,
    /// For each group those that it must not join.
    apart: Vec<Vec<usize>>,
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
        let mut others = vec![Vec::new(); faces.len()];
        for (a, b) in apart {
            if let (Some(&a), Some(&b)) = (index.get(a), index.get(b)) {
                others[a].push(b);
                others[b].push(a);
            }
        }
        Self {
            apart: others,
            averages: faces.iter().map(|(_, vector)| *vector.0).collect(),
            faces: faces.into_iter().map(|(face, _)| vec![face]).collect(),
            chain: Vec::new(),
        }
    }

    /// `before` wins a tie, so that a chain always ends.
    fn nearest(&self, of: usize, before: Option<usize>) -> Option<(usize, f32)> {
        let average = &self.averages[of];
        let mut best = before.map(|other| (other, product(average, &self.averages[other])));
        for (other, other_average) in self.averages.iter().enumerate() {
            let similarity = product(average, other_average);
            if best.is_none_or(|(_, highest)| similarity > highest)
                && other != of
                && !self.apart[of].contains(&other)
            {
                best = Some((other, similarity));
            }
        }
        best
    }

    fn join(&mut self, kept: usize, gone: usize) {
        for other in self.apart[gone].clone() {
            if !self.apart[kept].contains(&other) {
                self.apart[kept].push(other);
                self.apart[other].push(kept);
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
        for other in self.apart.swap_remove(index) {
            // Those that moved are found at their old place, which is `last`.
            let other = if other == last { index } else { other };
            self.apart[other].retain(|place| *place != index);
        }
        if index != last {
            for other in self.apart[index].clone() {
                rename(&mut self.apart[other], last, index);
            }
        }
        rename(&mut self.chain, last, index);
        (self.averages.swap_remove(index), self.faces.swap_remove(index))
    }
}

fn rename(places: &mut [usize], from: usize, to: usize) {
    for place in places.iter_mut().filter(|place| **place == from) {
        *place = to;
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
    pub photos: HashSet<PhotoId>,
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
const PHOTOS_TO_ASK_WITHOUT_A_NAME: usize = 2;

/// Most similar first, one for each two sides. `answered` are pairs of clusters.
///
/// Never asks about two that are in one photo: nobody is there twice.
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
    let mut seen: HashMap<PersonId, HashSet<PhotoId>> = HashMap::new();
    for cluster in clusters {
        match cluster.person {
            Some(person) => {
                named.entry(person).or_default().push(cluster);
                seen.entry(person).or_default().extend(&cluster.photos);
            }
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
        let is_open = || !answered.contains(&pair) && !answered.contains(&(pair.1, pair.0));
        (similarity >= scores.ask_from && is_open() && a.photos.is_disjoint(&b.photos)).then_some(Question {
            clusters: [a.id, b.id],
            similarity,
        })
    };
    let mut questions = Vec::new();
    for (person, own) in &named {
        for cluster in &unnamed {
            if !cluster.photos.is_disjoint(&seen[person]) {
                continue;
            }
            let closest = own.iter().filter_map(|own| ask(own, cluster));
            questions.extend(closest.max_by(|a, b| a.similarity.total_cmp(&b.similarity)));
        }
    }
    unnamed.retain(|cluster| cluster.photos.len() >= PHOTOS_TO_ASK_WITHOUT_A_NAME);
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

    fn group(faces: Vec<(FaceId, Embedding)>, apart: &[(FaceId, FaceId)], join: f32) -> Vec<Vec<FaceId>> {
        super::group(faces, apart, join, &|| true).unwrap()
    }

    #[test]
    fn grouping_can_be_stopped_at_any_time() {
        // While the faces are compared, and while the one big part is joined.
        for steps in [0, 5, 35] {
            let left = std::cell::Cell::new(steps);
            let go_on = || left.replace(left.get() - 1) > 0;
            assert!(super::group(faces(&[5.0; 30]), &[], 0.4, &go_on).is_none());
        }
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
        // As if every four faces in a row were in one photo.
        let photo = |index: usize| index / 4;
        let mut apart = Vec::new();
        for a in 0..faces.len() {
            let same = (a + 1..faces.len()).filter(|&b| photo(a) == photo(b));
            apart.extend(same.map(|b| (faces[a].0, faces[b].0)));
        }
        let mut slow: Vec<Vec<usize>> = (0..faces.len()).map(|index| vec![index]).collect();
        let linkage = |a: &[usize], b: &[usize]| {
            let pairs = a.iter().flat_map(|&x| b.iter().map(move |&y| (x, y)));
            if pairs.clone().any(|(x, y)| photo(x) == photo(y)) {
                return -1.0;
            }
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
        assert_eq!(group(faces, &apart, 0.4), slow);
    }

    #[test]
    fn splitting_the_faces_first_changes_nothing() {
        let faces = crowd(60, 8);
        let apart: Vec<_> = faces
            .chunks_exact(5)
            .map(|photo| (photo[0].0, photo[4].0))
            .collect();
        for join in [0.3, 0.5, 0.6, 0.7] {
            assert!(neighbourhoods(faces.clone(), join, &|| true).unwrap().len() > 1);
            let mut whole = group_neighbours(faces.clone(), &apart, join, &|| true).unwrap();
            whole.sort_unstable();
            assert_eq!(group(faces.clone(), &apart, join), whole, "{join}");
        }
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
            // No photo of another cluster.
            photos: (0..photos).map(|photo| PhotoId(id * 100 + photo)).collect(),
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
        let clusters = [person, cluster(2, None, 1, 64.0), cluster(3, None, 1, 65.0)];
        assert_eq!(asked(&clusters, &[]), [[1, 2], [1, 3]]);
        let clusters = [cluster(2, None, 2, 0.0), cluster(3, None, 2, 65.0)];
        assert_eq!(asked(&clusters, &[]), [[2, 3]]);
        let clusters = [cluster(2, None, 2, 0.0), cluster(3, None, 2, 80.0)];
        assert!(asked(&clusters, &[]).is_empty());
    }

    #[test]
    fn nobody_is_twice_in_a_photo() {
        let mut child = cluster(1, Some(1), 5, 0.0);
        let mut sibling = cluster(2, None, 3, 50.0);
        assert_eq!(asked(&[child.clone(), sibling.clone()], &[]), [[1, 2]]);
        let together = PhotoId(7);
        sibling.photos.insert(together);
        // Even if it is another cluster of the child that is in the photo.
        let mut single = cluster(3, Some(1), 1, 80.0);
        single.photos.insert(together);
        assert!(asked(&[child.clone(), single, sibling.clone()], &[]).is_empty());
        child.person = None;
        child.photos.insert(together);
        assert!(asked(&[child, sibling], &[]).is_empty());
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
