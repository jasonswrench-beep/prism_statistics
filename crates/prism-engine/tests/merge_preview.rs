//! The merge preview (INT-01 to INT-03) says what Add Variables would do before it does it, and agrees with the merge.

use prism_engine::model::{Column, Dataset};
use prism_engine::reshape::{merge, merge_preview, Join};

fn ds(name: &str, id: &[Option<f64>], extra: &str) -> Dataset {
    let mut d = Dataset::new(name);
    d.add_variable("id", Column::Numeric(id.to_vec())).unwrap();
    d.add_variable(extra, Column::Numeric(id.iter().map(|v| v.map(|x| x * 10.0)).collect())).unwrap();
    d
}

#[test]
fn matched_unmatched_and_repeated_ids_before_the_join() {
    let here = ds("survey", &[Some(1.0), Some(2.0), Some(3.0), Some(4.0), None], "score");
    let there = ds("cases", &[Some(2.0), Some(3.0), Some(3.0), Some(7.0), Some(8.0)], "codes");
    let p = merge_preview(&here, &there, &["id".into()]).unwrap();
    assert_eq!(p.matched, 2);
    assert_eq!((p.unmatched_here.count, p.unmatched_here.ids.clone()), (3, vec!["1".to_string(), "4".to_string()]), "1 and 4, and the case with no ID");
    assert_eq!((p.unmatched_other.count, p.unmatched_other.ids.clone()), (2, vec!["7".to_string(), "8".to_string()]));
    assert_eq!((p.duplicates_other.clone(), p.duplicates_other_total, p.duplicates_here_total), (vec![("3".to_string(), 2)], 1, 0));
    assert_eq!((p.missing_key_here, p.missing_key_other), (1, 0));
    assert!(!p.many_to_many);
    assert_eq!(p.added, ["codes"]);
    // The rows each join would give are the rows the merge gives.
    for (join, want) in [(Join::Left, p.rows_left), (Join::Inner, p.rows_inner), (Join::All, p.rows_all)] {
        let mut d = here.clone();
        let r = merge(&mut d, &there, &["id".into()], join).unwrap();
        assert_eq!(r.rows, want, "{join:?}");
        assert_eq!((r.matched, r.unmatched_here, r.unmatched_other), (p.matched, p.unmatched_here.count, p.unmatched_other.count));
    }
}

#[test]
fn repeats_in_both_files_are_named_before_the_merge_refuses() {
    let here = ds("a", &[Some(1.0), Some(1.0), Some(2.0)], "score");
    let mut there = ds("b", &[Some(1.0), Some(1.0)], "score");
    let p = merge_preview(&here, &there, &["id".into()]).unwrap();
    assert!(p.many_to_many);
    assert_eq!(p.renamed, [("score".to_string(), "score_2".to_string())]);
    assert!(merge(&mut here.clone(), &there, &["id".into()], Join::Left).is_err());
    there.variables[0].name = "case".into();
    assert!(merge_preview(&here, &there, &["id".into()]).unwrap_err().to_string().contains("both files"));
}
