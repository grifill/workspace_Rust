use rand::RngExt;

mod binary_sort;
mod merge_sort;

fn main() {
    // Искомое число
    let target = 8;
    // Размер массива
    let arr_size = 25;

    // Создаем массив типа Vec<i32> указанного нами размера и заполняем его случайными числами от 1 до 100
    let mut arr: Vec<i32> = (0..arr_size)
        .map(|_| rand::rng().random_range(1..=100))
        .collect();

    // Сортируем массив от меньшего числа к большему числу (по порядку)
    arr.sort();
    println!("Исследуемый массив: {:?}", arr);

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
