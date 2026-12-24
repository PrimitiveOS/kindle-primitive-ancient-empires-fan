//! `Array.prototype.sort` as V8 implements it (third_party/v8/builtins/array-sort.tq).
//!
//! The original game sorts with comparators that return `NaN`, that are not
//! consistent, and that return random values (`util.assortArray`). The result of
//! such sorts depends on the exact algorithm, so this is a line-by-line port of
//! V8's TimSort rather than a call to `slice::sort_by`. A comparator result of
//! `NaN` counts as zero, as in V8.

const MIN_GALLOP: usize = 7;

/// Below this length V8 (checked against 14.6 in Node 26) sorts by binary
/// insertion from the first element, without looking for an initial run.
const SHORT_ARRAY_LENGTH: usize = 8;

struct SortState<'a, T, F> {
    work: Vec<T>,
    cmp: &'a mut F,
    min_gallop: usize,
    runs: Vec<(usize, usize)>,
}

impl<T: Clone, F: FnMut(&T, &T) -> f64> SortState<'_, T, F> {
    fn compare(&mut self, x: &T, y: &T) -> f64 {
        let v = (self.cmp)(x, y);
        if v.is_nan() {
            0.0
        } else {
            v
        }
    }

    fn compare_idx(&mut self, x: usize, y: usize) -> f64 {
        let (a, b) = (self.work[x].clone(), self.work[y].clone());
        self.compare(&a, &b)
    }

    fn count_and_make_run(&mut self, low_arg: usize, high: usize) -> usize {
        let low = low_arg + 1;
        if low == high {
            return 1;
        }
        let mut run_length = 2;
        let mut order = self.compare_idx(low, low - 1);
        let is_descending = order < 0.0;
        let mut previous = low;
        let mut idx = low + 1;
        while idx < high {
            order = self.compare_idx(idx, previous);
            if is_descending {
                if order >= 0.0 {
                    break;
                }
            } else if order < 0.0 {
                break;
            }
            previous = idx;
            run_length += 1;
            idx += 1;
        }
        if is_descending {
            self.work[low_arg..low_arg + run_length].reverse();
        }
        run_length
    }

    fn binary_insertion_sort(&mut self, low: usize, start_arg: usize, high: usize) {
        let mut start = if low == start_arg { start_arg + 1 } else { start_arg };
        while start < high {
            let mut left = low;
            let mut right = start;
            let pivot = self.work[start].clone();
            while left < right {
                let mid = left + ((right - left) >> 1);
                let mid_el = self.work[mid].clone();
                let order = self.compare(&pivot, &mid_el);
                if order < 0.0 {
                    right = mid;
                } else {
                    left = mid + 1;
                }
            }
            let mut p = start;
            while p > left {
                self.work[p] = self.work[p - 1].clone();
                p -= 1;
            }
            self.work[left] = pivot;
            start += 1;
        }
    }

    fn run_invariant_established(&self, n: usize) -> bool {
        if n < 2 {
            return true;
        }
        let r = &self.runs;
        r[n - 2].1 > r[n - 1].1 + r[n].1
    }

    fn merge_collapse(&mut self) {
        while self.runs.len() > 1 {
            let mut n = self.runs.len() - 2;
            if !self.run_invariant_established(n + 1) || !self.run_invariant_established(n) {
                if self.runs[n - 1].1 < self.runs[n + 1].1 {
                    n -= 1;
                }
                self.merge_at(n);
            } else if self.runs[n].1 <= self.runs[n + 1].1 {
                self.merge_at(n);
            } else {
                break;
            }
        }
    }

    fn merge_force_collapse(&mut self) {
        while self.runs.len() > 1 {
            let mut n = self.runs.len() - 2;
            if n > 0 && self.runs[n - 1].1 < self.runs[n + 1].1 {
                n -= 1;
            }
            self.merge_at(n);
        }
    }

    fn merge_at(&mut self, i: usize) {
        let (mut base_a, mut length_a) = self.runs[i];
        let (base_b, mut length_b) = self.runs[i + 1];
        self.runs[i].1 = length_a + length_b;
        self.runs.remove(i + 1);

        let key_right = self.work[base_b].clone();
        let k = self.gallop_right(Src::Work, &key_right, base_a, length_a, 0);
        base_a += k;
        length_a -= k;
        if length_a == 0 {
            return;
        }
        let key_left = self.work[base_a + length_a - 1].clone();
        length_b = self.gallop_left(Src::Work, &key_left, base_b, length_b, length_b - 1);
        if length_b == 0 {
            return;
        }
        if length_a <= length_b {
            self.merge_low(base_a, length_a, base_b, length_b);
        } else {
            self.merge_high(base_a, length_a, base_b, length_b);
        }
    }

    fn el(&self, src: &Src<T>, i: usize) -> T {
        match src {
            Src::Work => self.work[i].clone(),
            Src::Temp(t) => t[i].clone(),
        }
    }

    fn gallop_left(&mut self, src: Src<T>, key: &T, base: usize, length: usize, hint: usize) -> usize {
        let mut last_ofs: isize = 0;
        let mut offset: isize = 1;
        let base_hint = self.el(&src, base + hint);
        let mut order = self.compare(&base_hint, key);
        if order < 0.0 {
            let max_ofs = (length - hint) as isize;
            while offset < max_ofs {
                let e = self.el(&src, base + hint + offset as usize);
                order = self.compare(&e, key);
                if order >= 0.0 {
                    break;
                }
                last_ofs = offset;
                offset = (offset << 1) + 1;
                if offset <= 0 {
                    offset = max_ofs;
                }
            }
            if offset > max_ofs {
                offset = max_ofs;
            }
            last_ofs += hint as isize;
            offset += hint as isize;
        } else {
            let max_ofs = (hint + 1) as isize;
            while offset < max_ofs {
                let e = self.el(&src, base + hint - offset as usize);
                order = self.compare(&e, key);
                if order < 0.0 {
                    break;
                }
                last_ofs = offset;
                offset = (offset << 1) + 1;
                if offset <= 0 {
                    offset = max_ofs;
                }
            }
            if offset > max_ofs {
                offset = max_ofs;
            }
            let tmp = last_ofs;
            last_ofs = hint as isize - offset;
            offset = hint as isize - tmp;
        }
        last_ofs += 1;
        while last_ofs < offset {
            let m = last_ofs + ((offset - last_ofs) >> 1);
            let e = self.el(&src, base + m as usize);
            order = self.compare(&e, key);
            if order < 0.0 {
                last_ofs = m + 1;
            } else {
                offset = m;
            }
        }
        offset as usize
    }

    fn gallop_right(&mut self, src: Src<T>, key: &T, base: usize, length: usize, hint: usize) -> usize {
        let mut last_ofs: isize = 0;
        let mut offset: isize = 1;
        let base_hint = self.el(&src, base + hint);
        let mut order = self.compare(key, &base_hint);
        if order < 0.0 {
            let max_ofs = (hint + 1) as isize;
            while offset < max_ofs {
                let e = self.el(&src, base + hint - offset as usize);
                order = self.compare(key, &e);
                if order >= 0.0 {
                    break;
                }
                last_ofs = offset;
                offset = (offset << 1) + 1;
                if offset <= 0 {
                    offset = max_ofs;
                }
            }
            if offset > max_ofs {
                offset = max_ofs;
            }
            let tmp = last_ofs;
            last_ofs = hint as isize - offset;
            offset = hint as isize - tmp;
        } else {
            let max_ofs = (length - hint) as isize;
            while offset < max_ofs {
                let e = self.el(&src, base + hint + offset as usize);
                order = self.compare(key, &e);
                if order < 0.0 {
                    break;
                }
                last_ofs = offset;
                offset = (offset << 1) + 1;
                if offset <= 0 {
                    offset = max_ofs;
                }
            }
            if offset > max_ofs {
                offset = max_ofs;
            }
            last_ofs += hint as isize;
            offset += hint as isize;
        }
        last_ofs += 1;
        while last_ofs < offset {
            let m = last_ofs + ((offset - last_ofs) >> 1);
            let e = self.el(&src, base + m as usize);
            order = self.compare(key, &e);
            if order < 0.0 {
                offset = m;
            } else {
                last_ofs = m + 1;
            }
        }
        offset as usize
    }

    fn merge_low(&mut self, base_a: usize, length_a_arg: usize, base_b: usize, length_b_arg: usize) {
        let mut length_a = length_a_arg;
        let mut length_b = length_b_arg;
        let temp: Vec<T> = self.work[base_a..base_a + length_a].to_vec();
        let mut dest = base_a;
        let mut cursor_temp = 0usize;
        let mut cursor_b = base_b;

        self.work[dest] = self.work[cursor_b].clone();
        dest += 1;
        cursor_b += 1;

        enum Exit {
            Succeed,
            CopyB,
        }
        let exit = 'outer: {
            length_b -= 1;
            if length_b == 0 {
                break 'outer Exit::Succeed;
            }
            if length_a == 1 {
                break 'outer Exit::CopyB;
            }
            let mut min_gallop = self.min_gallop;
            loop {
                let mut wins_a = 0usize;
                let mut wins_b = 0usize;
                loop {
                    let b_el = self.work[cursor_b].clone();
                    let order = self.compare(&b_el, &temp[cursor_temp]);
                    if order < 0.0 {
                        self.work[dest] = b_el;
                        dest += 1;
                        cursor_b += 1;
                        wins_b += 1;
                        length_b -= 1;
                        wins_a = 0;
                        if length_b == 0 {
                            break 'outer Exit::Succeed;
                        }
                        if wins_b >= min_gallop {
                            break;
                        }
                    } else {
                        self.work[dest] = temp[cursor_temp].clone();
                        dest += 1;
                        cursor_temp += 1;
                        wins_a += 1;
                        length_a -= 1;
                        wins_b = 0;
                        if length_a == 1 {
                            break 'outer Exit::CopyB;
                        }
                        if wins_a >= min_gallop {
                            break;
                        }
                    }
                }
                min_gallop += 1;
                let mut first = true;
                while wins_a >= MIN_GALLOP || wins_b >= MIN_GALLOP || first {
                    first = false;
                    min_gallop = std::cmp::max(1, min_gallop - 1);
                    self.min_gallop = min_gallop;

                    let key = self.work[cursor_b].clone();
                    wins_a = self.gallop_right(Src::Temp(&temp), &key, cursor_temp, length_a, 0);
                    if wins_a > 0 {
                        self.work[dest..dest + wins_a].clone_from_slice(&temp[cursor_temp..cursor_temp + wins_a]);
                        dest += wins_a;
                        cursor_temp += wins_a;
                        length_a -= wins_a;
                        if length_a == 1 {
                            break 'outer Exit::CopyB;
                        }
                        if length_a == 0 {
                            break 'outer Exit::Succeed;
                        }
                    }
                    self.work[dest] = self.work[cursor_b].clone();
                    dest += 1;
                    cursor_b += 1;
                    length_b -= 1;
                    if length_b == 0 {
                        break 'outer Exit::Succeed;
                    }

                    let key = temp[cursor_temp].clone();
                    wins_b = self.gallop_left(Src::Work, &key, cursor_b, length_b, 0);
                    if wins_b > 0 {
                        for i in 0..wins_b {
                            self.work[dest + i] = self.work[cursor_b + i].clone();
                        }
                        dest += wins_b;
                        cursor_b += wins_b;
                        length_b -= wins_b;
                        if length_b == 0 {
                            break 'outer Exit::Succeed;
                        }
                    }
                    self.work[dest] = temp[cursor_temp].clone();
                    dest += 1;
                    cursor_temp += 1;
                    length_a -= 1;
                    if length_a == 1 {
                        break 'outer Exit::CopyB;
                    }
                }
                min_gallop += 1;
                self.min_gallop = min_gallop;
            }
        };
        match exit {
            Exit::Succeed => {
                self.work[dest..dest + length_a].clone_from_slice(&temp[cursor_temp..cursor_temp + length_a]);
            }
            Exit::CopyB => {
                for i in 0..length_b {
                    self.work[dest + i] = self.work[cursor_b + i].clone();
                }
                self.work[dest + length_b] = temp[cursor_temp].clone();
            }
        }
    }

    fn merge_high(&mut self, base_a: usize, length_a_arg: usize, base_b: usize, length_b_arg: usize) {
        let mut length_a = length_a_arg as isize;
        let mut length_b = length_b_arg as isize;
        let temp: Vec<T> = self.work[base_b..base_b + length_b_arg].to_vec();
        let mut dest = (base_b + length_b_arg - 1) as isize;
        let mut cursor_temp = length_b - 1;
        let mut cursor_a = (base_a + length_a_arg - 1) as isize;

        self.work[dest as usize] = self.work[cursor_a as usize].clone();
        dest -= 1;
        cursor_a -= 1;

        enum Exit {
            Succeed,
            CopyA,
        }
        let exit = 'outer: {
            length_a -= 1;
            if length_a == 0 {
                break 'outer Exit::Succeed;
            }
            if length_b == 1 {
                break 'outer Exit::CopyA;
            }
            let mut min_gallop = self.min_gallop;
            loop {
                let mut wins_a = 0isize;
                let mut wins_b = 0isize;
                loop {
                    let a_el = self.work[cursor_a as usize].clone();
                    let order = self.compare(&temp[cursor_temp as usize], &a_el);
                    if order < 0.0 {
                        self.work[dest as usize] = a_el;
                        dest -= 1;
                        cursor_a -= 1;
                        wins_a += 1;
                        length_a -= 1;
                        wins_b = 0;
                        if length_a == 0 {
                            break 'outer Exit::Succeed;
                        }
                        if wins_a >= min_gallop as isize {
                            break;
                        }
                    } else {
                        self.work[dest as usize] = temp[cursor_temp as usize].clone();
                        dest -= 1;
                        cursor_temp -= 1;
                        wins_b += 1;
                        length_b -= 1;
                        wins_a = 0;
                        if length_b == 1 {
                            break 'outer Exit::CopyA;
                        }
                        if wins_b >= min_gallop as isize {
                            break;
                        }
                    }
                }
                min_gallop += 1;
                let mut first = true;
                while wins_a >= MIN_GALLOP as isize || wins_b >= MIN_GALLOP as isize || first {
                    first = false;
                    min_gallop = std::cmp::max(1, min_gallop - 1);
                    self.min_gallop = min_gallop;

                    let key = temp[cursor_temp as usize].clone();
                    let k = self.gallop_right(Src::Work, &key, base_a, length_a as usize, length_a as usize - 1);
                    wins_a = length_a - k as isize;
                    if wins_a > 0 {
                        dest -= wins_a;
                        cursor_a -= wins_a;
                        for i in (0..wins_a).rev() {
                            self.work[(dest + 1 + i) as usize] = self.work[(cursor_a + 1 + i) as usize].clone();
                        }
                        length_a -= wins_a;
                        if length_a == 0 {
                            break 'outer Exit::Succeed;
                        }
                    }
                    self.work[dest as usize] = temp[cursor_temp as usize].clone();
                    dest -= 1;
                    cursor_temp -= 1;
                    length_b -= 1;
                    if length_b == 1 {
                        break 'outer Exit::CopyA;
                    }

                    let key = self.work[cursor_a as usize].clone();
                    let k = self.gallop_left(Src::Temp(&temp), &key, 0, length_b as usize, length_b as usize - 1);
                    wins_b = length_b - k as isize;
                    if wins_b > 0 {
                        dest -= wins_b;
                        cursor_temp -= wins_b;
                        let (d, c, n) = ((dest + 1) as usize, (cursor_temp + 1) as usize, wins_b as usize);
                        self.work[d..d + n].clone_from_slice(&temp[c..c + n]);
                        length_b -= wins_b;
                        if length_b == 1 {
                            break 'outer Exit::CopyA;
                        }
                        if length_b == 0 {
                            break 'outer Exit::Succeed;
                        }
                    }
                    self.work[dest as usize] = self.work[cursor_a as usize].clone();
                    dest -= 1;
                    cursor_a -= 1;
                    length_a -= 1;
                    if length_a == 0 {
                        break 'outer Exit::Succeed;
                    }
                }
                min_gallop += 1;
                self.min_gallop = min_gallop;
            }
        };
        match exit {
            Exit::Succeed => {
                if length_b > 0 {
                    let start = (dest - (length_b - 1)) as usize;
                    self.work[start..start + length_b as usize].clone_from_slice(&temp[..length_b as usize]);
                }
            }
            Exit::CopyA => {
                dest -= length_a;
                cursor_a -= length_a;
                for i in (0..length_a).rev() {
                    self.work[(dest + 1 + i) as usize] = self.work[(cursor_a + 1 + i) as usize].clone();
                }
                self.work[dest as usize] = temp[cursor_temp as usize].clone();
            }
        }
    }
}

enum Src<'t, T> {
    Work,
    Temp(&'t [T]),
}

fn compute_min_run_length(n_arg: usize) -> usize {
    let mut n = n_arg;
    let mut r = 0;
    while n >= 64 {
        r |= n & 1;
        n >>= 1;
    }
    n + r
}

/// Sort `v` in place exactly as V8's `Array.prototype.sort(cmp)` would.
pub fn js_sort<T: Clone, F: FnMut(&T, &T) -> f64>(v: &mut Vec<T>, mut cmp: F) {
    let length = v.len();
    if length < 2 {
        return;
    }
    let work = std::mem::take(v);
    let mut st = SortState { work, cmp: &mut cmp, min_gallop: MIN_GALLOP, runs: Vec::new() };
    if length < SHORT_ARRAY_LENGTH {
        st.binary_insertion_sort(0, 0, length);
        *v = st.work;
        return;
    }
    let mut remaining = length;
    let mut low = 0;
    let min_run = compute_min_run_length(remaining);
    while remaining != 0 {
        let mut current = st.count_and_make_run(low, low + remaining);
        if current < min_run {
            let forced = std::cmp::min(min_run, remaining);
            st.binary_insertion_sort(low, low + current, low + forced);
            current = forced;
        }
        st.runs.push((low, current));
        st.merge_collapse();
        low += current;
        remaining -= current;
    }
    st.merge_force_collapse();
    *v = st.work;
}

/// `util.assortArray`: the original shuffles with `sort(() => 0.5 - Math.random())`.
pub fn assort<T: Clone>(v: &mut Vec<T>, rng: &mut dyn crate::rng::Random) {
    js_sort(v, |_, _| 0.5 - rng.random());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_numbers_stably() {
        let mut v: Vec<(i32, usize)> = (0..500).map(|i| ((i * 7919 % 13) as i32, i)).collect();
        js_sort(&mut v, |a, b| (a.0 - b.0) as f64);
        for w in v.windows(2) {
            assert!(w[0].0 < w[1].0 || (w[0].0 == w[1].0 && w[0].1 < w[1].1));
        }
    }

    #[test]
    fn nan_counts_as_equal() {
        let mut v = vec![3.0, f64::NAN, 1.0, 2.0];
        js_sort(&mut v, |a, b| a - b);
        assert_eq!(v.len(), 4);
    }
}
