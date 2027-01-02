//! Where to draw everyone of a graph, so that those who belong together stand together. The same
//! graph is always drawn the same way.

use std::collections::HashMap;

use crate::{Entity, Relation};

/// How far apart two that belong together stand.
pub const APART: f64 = 96.0;
const STEPS: usize = 320;

/// A place for each, in points around 0.
pub fn places(entities: &[&Entity], relations: &[&Relation]) -> Vec<(f64, f64)> {
    let at: HashMap<&str, usize> = entities.iter().enumerate().map(|(index, entity)| (entity.id.as_str(), index)).collect();
    let mut ties: Vec<(usize, usize)> = relations.iter()
        .filter_map(|relation| Some((*at.get(relation.from.as_str())?, *at.get(relation.to.as_str())?))).map(|(from, to)| (from.min(to), from.max(to))).collect();
    ties.sort_unstable();
    ties.dedup();
    let count = entities.len();
    let mut degree = vec![0u32; count];
    for (from, to) in &ties {
        degree[*from] += 1;
        degree[*to] += 1;
    }
    // The first, which is the weightiest or the one asked about, begins in the middle, the others around it.
    let turn = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    let mut places: Vec<(f64, f64)> = (0..count).map(|index| {
        let (away, angle) = ((index as f64).sqrt() * APART * 0.7, index as f64 * turn);
        (away * angle.cos(), away * angle.sin())
    }).collect();
    let mut moves = vec![(0.0, 0.0); count];
    for step in 0..STEPS {
        moves.fill((0.0, 0.0));
        for one in 0..count {
            for other in one + 1..count {
                let (x, y) = (places[one].0 - places[other].0, places[one].1 - places[other].1);
                let square = (x * x + y * y).max(1.0);
                // Far ones do not push: the parts of a graph would drift apart for nothing.
                if square > (APART * 6.0) * (APART * 6.0) {
                    continue;
                }
                let push = APART * APART / square;
                moves[one].0 += x * push;
                moves[one].1 += y * push;
                moves[other].0 -= x * push;
                moves[other].1 -= y * push;
            }
        }
        for (from, to) in &ties {
            let (x, y) = (places[*from].0 - places[*to].0, places[*from].1 - places[*to].1);
            // One with very many ties would pull them all into one spot.
            let pull = (x * x + y * y).sqrt() / APART / f64::from(degree[*from].min(degree[*to]).max(1)).sqrt();
            moves[*from].0 -= x * pull;
            moves[*from].1 -= y * pull;
            moves[*to].0 += x * pull;
            moves[*to].1 += y * pull;
        }
        let most = APART * 0.6 * (1.0 - step as f64 / STEPS as f64) + 0.5;
        for (place, by) in places.iter_mut().zip(&moves) {
            let (x, y) = (by.0 - place.0 * 0.12, by.1 - place.1 * 0.16);
            let length = (x * x + y * y).sqrt().max(1e-9);
            let by = length.min(most) / length;
            place.0 += x * by;
            place.1 += y * by;
        }
    }
    let middle = places.iter().fold((0.0, 0.0), |sum, place| (sum.0 + place.0 / count as f64, sum.1 + place.1 / count as f64));
    places.iter().map(|place| ((place.0 - middle.0).round(), (place.1 - middle.1).round())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, Tie};

    fn graph(count: usize, ties: &[(usize, usize)]) -> (Vec<Entity>, Vec<Relation>) {
        let entity = |index: usize| Entity { id: index.to_string(), kind: Kind::Person, ..Entity::default() };
        let relation = |(from, to): &(usize, usize)| Relation { from: from.to_string(), to: to.to_string(), tie: Tie::Social, ..Relation::default() };
        ((0..count).map(entity).collect(), ties.iter().map(relation).collect())
    }

    fn placed(count: usize, ties: &[(usize, usize)]) -> Vec<(f64, f64)> {
        let (entities, relations) = graph(count, ties);
        places(&entities.iter().collect::<Vec<_>>(), &relations.iter().collect::<Vec<_>>())
    }

    #[test]
    fn nobody_stands_on_another_and_nobody_is_far_away() {
        // A star, a ring and some that belong to nobody.
        let mut ties: Vec<(usize, usize)> = (1..30).map(|index| (0, index)).collect();
        ties.extend((30..50).map(|index| (index, if index == 49 { 30 } else { index + 1 })));
        let places = placed(60, &ties);
        let away = |one: usize, other: usize| ((places[one].0 - places[other].0).powi(2) + (places[one].1 - places[other].1).powi(2)).sqrt();
        for one in 0..60 {
            for other in 0..one {
                assert!(away(one, other) > APART * 0.25, "{one} and {other} are {} apart", away(one, other));
            }
            assert!(places[one].0.abs() < APART * 14.0 && places[one].1.abs() < APART * 14.0, "{one} is at {:?}", places[one]);
        }
        assert_eq!(placed(60, &ties), places);
    }

    #[test]
    fn those_who_belong_together_stand_together() {
        let clique = |from: usize| (from..from + 6).flat_map(move |one| (from..one).map(move |other| (other, one)));
        let ties: Vec<(usize, usize)> = clique(0).chain(clique(6)).chain([(0, 6)]).collect();
        let places = placed(12, &ties);
        let middle = |from: usize| places[from..from + 6].iter().fold((0.0, 0.0), |sum, place| (sum.0 + place.0 / 6.0, sum.1 + place.1 / 6.0));
        let (one, other) = (middle(0), middle(6));
        let between = ((one.0 - other.0).powi(2) + (one.1 - other.1).powi(2)).sqrt();
        let widest = places[..6].iter().map(|place| ((place.0 - one.0).powi(2) + (place.1 - one.1).powi(2)).sqrt()).fold(0.0, f64::max);
        assert!(between > widest, "{between} between, {widest} wide");
    }

    #[test]
    fn a_few_are_no_trouble() {
        assert!(placed(0, &[]).is_empty());
        assert_eq!(placed(1, &[]), [(0.0, 0.0)]);
    }
}
