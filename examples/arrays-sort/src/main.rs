//extern crate rand;
//use rand::RngExt;

mod binary_sort;
mod merge_sort;

fn main() {
    let mut arr = vec![
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    ];
    let target = 7;

    // Case 1. Binary sort -----------------------------------------------------------------------
    println!("Case 1. Binary sort");
    match binary_sort::binary_search(&arr, target) {
        Some(index) => println!("Target element = {} found, index = {}", target, index),
        None => println!("Target element {} not found in array", target),
    }

    // Case 1.1. Binary sort recursive ------------------------------------------------------------
    println!("Case 1.1. Binary sort recursive");
    match binary_sort::binary_search_recursive(&arr, target, 0, arr.len()) {
        Some(index) => println!("Target element = {} found, index = {}", target, index),
        None => println!("Target element {} not found in array", target),
    }

    // Case 1.2. Binary sort first ----------------------------------------------------------------
    println!("Case 1.2. Binary sort first");
    match binary_sort::binary_search_first(&arr, target) {
        Some(index) => println!("Target element = {} found, index = {}", target, index),
        None => println!("Target element {} not found in array", target),
    }

    // Case 2. Merge sort
    println!("Case 2. Merge sort");
    merge_sort::merge_sort_iterative(&mut arr);
    println!("New buff: {:?}", arr);
}

/*
*     let mut rng = rand::rng();
let m: u32 = rng.random_range(0..100);

println!("Random u32: {}", m);
*/
