use proptest::prelude::*;

use super::MinHeap;

fn drain<T, F: Fn(&T, &T) -> bool>(mut heap: MinHeap<T, F>) -> Vec<T> {
    std::iter::from_fn(|| heap.pop()).collect()
}

fn less(a: &i32, b: &i32) -> bool {
    a < b
}

#[test]
fn gives_nothing_when_empty() {
    assert_eq!(MinHeap::new(less).pop(), None);
}

proptest! {
    #[test]
    fn gives_every_item_back_in_order(mut values in prop::collection::vec(0..=50, 0..60)) {
        let mut heap = MinHeap::new(less);
        for &value in &values {
            heap.push(value);
        }
        values.sort();
        prop_assert_eq!(drain(heap), values);
    }
}

#[test]
fn keeps_its_order_when_items_are_added_between_pops() {
    let mut heap = MinHeap::new(less);
    [5, 3, 8].into_iter().for_each(|value| heap.push(value));
    assert_eq!(heap.pop(), Some(3));
    [1, 6].into_iter().for_each(|value| heap.push(value));
    assert_eq!(drain(heap), [1, 5, 6, 8]);
}

#[test]
fn orders_by_the_comparison_it_is_given() {
    let mut heap = MinHeap::new(|a: &(&str, i32), b: &(&str, i32)| a.1 > b.1);
    [("low", 1), ("high", 9), ("middle", 5)]
        .into_iter()
        .for_each(|item| heap.push(item));
    let names: Vec<&str> = drain(heap).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["high", "middle", "low"]);
}

#[test]
fn gives_equal_items_back_in_the_order_of_the_web_app() {
    let mut heap = MinHeap::new(|a: &(i32, char), b: &(i32, char)| a.0 < b.0);
    for item in [(1, 'a'), (1, 'b'), (0, 'c'), (1, 'd'), (0, 'e'), (1, 'f')] {
        heap.push(item);
    }
    let order: String = drain(heap).into_iter().map(|(_, name)| name).collect();
    assert_eq!(order, "cebdaf");
}
