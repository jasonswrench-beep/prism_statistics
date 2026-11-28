//! Data versions: the data as they were at each change, so a result can name the version it was made from and be
//! checked against it after the data have changed (checklist: "Implement source protection and data versions").
//!
//! The original file is never written to. Each change to the data (a cell edit, Recode, Sort Cases, a script, ...)
//! keeps, in its operation, a [`DataPatch`]: what turns the data after the change back into the data before it, as the
//! values and details of only the variables it changed. Each result keeps a [`DataVersion`]: the last such change before
//! it ran, and a fingerprint of the data it read. The data a result was made from are rebuilt from the data as they
//! are now by undoing, newest first, every change after that one; the fingerprint must match, so a version that can't
//! be rebuilt exactly is never passed off as the one the result read.
//!
//! Both live inside `operations` and `results`, whose inner shape PSTAT-1 leaves to PrismStatistics (section 6), so the
//! format is unchanged and other programs ignore them. Saving keeps only the patches some result still needs
//! ([`prune`]).

use std::collections::HashMap;
use std::hash::Hasher;

use serde::{Deserialize, Serialize};

use crate::model::{Column, Columns, Dataset, Variable};
use crate::project::{Operation, Project, StoredResult};

/// What turns the data after an operation back into the data before it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DataPatch {
    pub name: String,
    pub next_id: u32,
    pub rows: usize,
    /// The variables before the change, by ID, in order.
    pub order: Vec<u32>,
    /// Every variable the change altered or removed, as it was before.
    pub changed: Vec<Before>,
}

/// One variable as it was before a change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Before {
    pub variable: Variable,
    pub values: Values,
}

/// A variable's values before a change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Values {
    /// The values didn't change (only the variable's details did).
    Same,
    /// The whole column.
    Column { column: Column },
    /// Only the cells that changed, by row: for a column of the same length and type.
    Numbers { cells: Vec<(usize, Option<f64>)> },
    Texts { cells: Vec<(usize, Option<String>)> },
}

/// The data a result was made from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataVersion {
    /// The operation the data were as after: the last change to the data before the result ran (0: none recorded, the
    /// data as they were opened).
    pub after: u32,
    /// [`fingerprint`] of those data, in hexadecimal (a project file's numbers must fit a 64-bit float).
    pub fingerprint: String,
}

/// A fingerprint of everything an analysis reads: each variable's details and values, in order. The dataset's name is
/// left out.
pub fn fingerprint(ds: &Dataset) -> String {
    let mut h = Fnv(0xcbf2_9ce4_8422_2325);
    h.write(&serde_json::to_vec(&ds.variables).unwrap_or_default());
    for c in ds.columns.iter() {
        match c {
            Column::Numeric(v) => {
                h.write(b"n");
                for x in v {
                    match x {
                        Some(x) => h.write_u64(x.to_bits()),
                        None => h.write(b"."),
                    }
                }
            }
            Column::Text(v) => {
                h.write(b"t");
                for x in v {
                    match x {
                        Some(s) => {
                            h.write_u64(s.len() as u64);
                            h.write(s.as_bytes());
                        }
                        None => h.write(b"."),
                    }
                }
            }
        }
    }
    format!("{:016x}", h.finish())
}

/// The version of the data now, for a result about to be stored with this project's record.
pub fn current(p: &Project) -> DataVersion {
    let after = p.operations.iter().filter(|o| o.before.is_some()).map(|o| o.seq).max().unwrap_or(0);
    DataVersion { after, fingerprint: fingerprint(&p.dataset) }
}

/// What turns `after` back into `before`; None when the data didn't change.
pub fn diff(before: &Dataset, after: &Dataset) -> Option<DataPatch> {
    let now: HashMap<u32, usize> = after.variables.iter().enumerate().map(|(i, v)| (v.id, i)).collect();
    let mut changed = Vec::new();
    for (i, v) in before.variables.iter().enumerate() {
        let old = before.columns.get(i)?;
        let values = match now.get(&v.id) {
            None => Values::Column { column: old.clone() },
            Some(&j) if before.columns.shares(i, &after.columns, j) => Values::Same,
            Some(&j) => cells(old, after.columns.get(j)?),
        };
        let same_details = now.get(&v.id).is_some_and(|&j| after.variables[j] == *v);
        if !(same_details && values == Values::Same) {
            changed.push(Before { variable: v.clone(), values });
        }
    }
    let order: Vec<u32> = before.variables.iter().map(|v| v.id).collect();
    let same_order = order == after.variables.iter().map(|v| v.id).collect::<Vec<_>>();
    if changed.is_empty() && same_order && before.name == after.name && before.next_id() == after.next_id() && before.n_rows() == after.n_rows() {
        return None;
    }
    Some(DataPatch { name: before.name.clone(), next_id: before.next_id(), rows: before.n_rows(), order, changed })
}

/// A column's values before, against the same column after: Same, only the changed cells (when at most a quarter of them
/// changed), or the whole column.
fn cells(old: &Column, new: &Column) -> Values {
    match (old, new) {
        (Column::Numeric(a), Column::Numeric(b)) if a.len() == b.len() => {
            let d: Vec<(usize, Option<f64>)> = a.iter().zip(b).enumerate().filter(|(_, (x, y))| x.map(f64::to_bits) != y.map(f64::to_bits)).map(|(i, (x, _))| (i, *x)).collect();
            if d.is_empty() {
                Values::Same
            } else if d.len() * 4 <= a.len() {
                Values::Numbers { cells: d }
            } else {
                Values::Column { column: old.clone() }
            }
        }
        (Column::Text(a), Column::Text(b)) if a.len() == b.len() => {
            let d: Vec<(usize, Option<String>)> = a.iter().zip(b).enumerate().filter(|(_, (x, y))| x != y).map(|(i, (x, _))| (i, x.clone())).collect();
            if d.is_empty() {
                Values::Same
            } else if d.len() * 4 <= a.len() {
                Values::Texts { cells: d }
            } else {
                Values::Column { column: old.clone() }
            }
        }
        _ => Values::Column { column: old.clone() },
    }
}

/// The data before the change `patch` records, from the data after it; None if the patch doesn't fit those data.
pub fn undo(after: &Dataset, patch: &DataPatch) -> Option<Dataset> {
    let now: HashMap<u32, usize> = after.variables.iter().enumerate().map(|(i, v)| (v.id, i)).collect();
    let was: HashMap<u32, &Before> = patch.changed.iter().map(|b| (b.variable.id, b)).collect();
    let (mut variables, mut columns) = (Vec::with_capacity(patch.order.len()), Columns::default());
    for id in &patch.order {
        match (was.get(id), now.get(id)) {
            (Some(b), j) => {
                variables.push(b.variable.clone());
                match (&b.values, j) {
                    (Values::Same, Some(&j)) => columns.push_from(&after.columns, j),
                    (Values::Column { column }, _) => columns.push(column.clone()),
                    (Values::Numbers { cells }, Some(&j)) => match after.columns.get(j)? {
                        Column::Numeric(v) => {
                            let mut v = v.clone();
                            for (i, x) in cells {
                                *v.get_mut(*i)? = *x;
                            }
                            columns.push(Column::Numeric(v));
                        }
                        Column::Text(_) => return None,
                    },
                    (Values::Texts { cells }, Some(&j)) => match after.columns.get(j)? {
                        Column::Text(v) => {
                            let mut v = v.clone();
                            for (i, x) in cells {
                                *v.get_mut(*i)? = x.clone();
                            }
                            columns.push(Column::Text(v));
                        }
                        Column::Numeric(_) => return None,
                    },
                    (_, None) => return None,
                }
            }
            (None, Some(&j)) => {
                variables.push(after.variables[j].clone());
                columns.push_from(&after.columns, j);
            }
            (None, None) => return None,
        }
    }
    let ds = Dataset::from_parts(patch.name.clone(), variables, columns, patch.next_id);
    (ds.check().is_ok() && (ds.variables.is_empty() || ds.n_rows() == patch.rows)).then_some(ds)
}

/// Why the data a result was made from can't be rebuilt.
#[derive(Debug, Clone, PartialEq)]
pub enum Unavailable {
    /// The result was stored before PrismStatistics kept data versions.
    NotKept,
    /// The change the result was made after was undone.
    Undone,
    /// The record no longer holds what's needed (a change from before versions were kept, or a project saved without
    /// the patches no result needed then), or the rebuilt data don't match the fingerprint.
    Incomplete,
}

/// The data `r` was made from, rebuilt from the project's data as they are now.
pub fn data_for(p: &Project, r: &StoredResult) -> Result<Dataset, Unavailable> {
    let v = r.data.as_ref().ok_or(Unavailable::NotKept)?;
    if v.after != 0 && !p.operations.iter().any(|o| o.seq == v.after) {
        return Err(Unavailable::Undone);
    }
    let mut ds = p.dataset.clone();
    if fingerprint(&ds) != v.fingerprint {
        let mut later: Vec<&Operation> = p.operations.iter().filter(|o| o.seq > v.after).collect();
        later.sort_by_key(|o| std::cmp::Reverse(o.seq));
        for o in later {
            if let Some(patch) = &o.before {
                ds = undo(&ds, patch).ok_or(Unavailable::Incomplete)?;
            }
        }
        if fingerprint(&ds) != v.fingerprint {
            return Err(Unavailable::Incomplete);
        }
    }
    Ok(ds)
}

/// Leaves out the patches no stored result needs: those of changes at or before the oldest version a result was made
/// from. A project with no such results keeps none.
pub fn prune(p: &mut Project) {
    let oldest = p.results.iter().filter_map(|r| r.data.as_ref()).map(|v| v.after).min();
    for o in &mut p.operations {
        if oldest.is_none_or(|a| o.seq <= a) {
            o.before = None;
        }
    }
}

/// FNV-1a, so a fingerprint saved in a project stays the same from one run and build of the program to the next; a
/// 64-bit word (a number's bits) is taken whole, so a large dataset is fingerprinted in milliseconds.
struct Fnv(u64);

impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn write_u64(&mut self, v: u64) {
        self.0 ^= v;
        self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Measure;

    fn data() -> Dataset {
        let mut ds = Dataset::new("study");
        ds.add_variable("g", Column::Numeric(vec![Some(1.0), Some(1.0), Some(2.0), Some(2.0)])).unwrap();
        ds.add_variable("y", Column::Numeric(vec![Some(3.0), Some(4.0), None, Some(9.0)])).unwrap();
        ds.add_variable("note", Column::Text(vec![Some("a".into()), None, Some("c".into()), Some("d".into())])).unwrap();
        ds
    }

    #[test]
    fn a_change_is_undone_exactly() {
        let before = data();
        let mut after = before.clone();
        assert_eq!(diff(&before, &after), None);
        // A cell edit keeps only that cell; a new variable, a removed one, a renamed one and a measure change too.
        if let Some(Column::Numeric(v)) = after.columns.get_mut(1) {
            v[2] = Some(7.0);
        }
        after.variables[0].measure = Measure::Nominal;
        after.variables[1].name = "score".into();
        after.add_variable("z", Column::Numeric(vec![Some(0.0); 4])).unwrap();
        after.variables.remove(2);
        after.columns.remove(2);
        let p = diff(&before, &after).unwrap();
        assert!(matches!(p.changed.iter().find(|b| b.variable.name == "score" || b.variable.name == "y").unwrap().values, Values::Numbers { ref cells } if cells == &vec![(2, None)]));
        let back = undo(&after, &p).unwrap();
        assert_eq!(back, before);
        assert_eq!(fingerprint(&back), fingerprint(&before));
        // The patch survives a project file.
        let p2: DataPatch = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(undo(&after, &p2).unwrap(), before);
        // A patch for other data is refused, not half applied.
        assert!(undo(&Dataset::new("x"), &p).is_none());
    }

    #[test]
    fn sorting_and_dropping_cases_keep_whole_columns() {
        let before = data();
        let mut after = before.clone();
        for c in after.columns.iter_mut() {
            match c {
                Column::Numeric(v) => {
                    v.reverse();
                    v.pop();
                }
                Column::Text(v) => {
                    v.reverse();
                    v.pop();
                }
            }
        }
        let p = diff(&before, &after).unwrap();
        assert_eq!(p.rows, 4);
        assert_eq!(undo(&after, &p).unwrap(), before);
    }

    #[test]
    fn fingerprints_tell_values_and_details_apart() {
        let a = data();
        let mut b = a.clone();
        b.name = "renamed".into();
        assert_eq!(fingerprint(&a), fingerprint(&b));
        b.variables[1].missing_values = vec![9.0];
        assert_ne!(fingerprint(&a), fingerprint(&b));
        let mut c = a.clone();
        if let Some(Column::Text(v)) = c.columns.get_mut(2) {
            v[1] = Some(String::new());
        }
        assert_ne!(fingerprint(&a), fingerprint(&c));
        // Fast enough to take before every analysis: a million cells well under a second even unoptimized.
        let mut big = Dataset::new("big");
        for k in 0..10 {
            big.add_variable(&format!("v{k}"), Column::Numeric((0..100_000).map(|i| Some(f64::from(i) * 0.5)).collect())).unwrap();
        }
        let started = std::time::Instant::now();
        fingerprint(&big);
        assert!(started.elapsed().as_secs_f64() < 1.0, "{:?}", started.elapsed());
    }
}
