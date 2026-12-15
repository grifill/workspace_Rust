pub fn merge_sort_iterative(arr: &mut Vec<i32>) {
    let mut step = 1;
    let len = arr.len();

    while step < len {
        let mut temp = arr.clone();

        let mut left = 0;
        while left < len {
            let mid = usize::min(left + step, len);
            let right = usize::min(left + 2 * step, len);

            let (mut i, mut j, mut k) = (left, mid, left);

            while i < mid && j < right {
                if arr[i] <= arr[j] {
                    temp[k] = arr[i];
                    i += 1;
                } else {
                    temp[k] = arr[j];
                    j += 1;
                }
                k += 1;
            }

            while i < mid {
                temp[k] = arr[i];
                i += 1;
                k += 1;
            }

            while j < right {
                temp[k] = arr[j];
                j += 1;
                k += 1;
            }

            left += 2 * step;
        }

        arr.copy_from_slice(&temp);
        step *= 2;
    }
}

fn merge_sort_in_place(arr: &mut [i32], buffer: &mut Vec<i32>) {
    if arr.len() <= 1 {
        return;
    }

    let mid = arr.len() / 2;
    let (left, right) = arr.split_at_mut(mid);

    merge_sort_in_place(left, buffer);
    merge_sort_in_place(right, buffer);

    // Заимствования `left` и `right` здесь больше не используются,
    // поэтому мы снова можем свободно работать с `arr`.
    buffer.clear();
    buffer.extend_from_slice(&arr[..mid]);

    let (mut i, mut j, mut k) = (0, mid, 0);

    while i < mid && j < arr.len() {
        if buffer[i] <= arr[j] {
            arr[k] = buffer[i];
            i += 1;
        } else {
            arr[k] = arr[j];
            j += 1;
        }
        k += 1;
    }

    while i < mid {
        arr[k] = buffer[i];
        i += 1;
        k += 1;
    }
}
