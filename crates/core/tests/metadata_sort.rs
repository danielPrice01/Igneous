use igneous_core::index::Document;
use igneous_core::metadata;
use igneous_core::metadata_sort::{Direction, MetadataSort};

#[test]
fn orders_mixed_values_losslessly_and_keeps_missing_last() {
    let documents: Vec<_> = [
        ("a-missing.md", "rank: 0"),
        ("b-malformed.md", "Rank: 0\nRank: 1"),
        ("c-null.md", "Rank: null"),
        ("d-mapping.md", "Rank: {b: 1, a: 2}"),
        ("e-mapping.md", "Rank: {a: 2, b: 1}"),
        ("f-sequence.md", "Rank: [1, 2]"),
        ("g-sequence.md", "Rank: [1, null]"),
        ("h-sequence.md", "Rank: [1]"),
        ("i-string.md", "Rank: z"),
        ("j-string.md", "Rank: '9'"),
        ("k-integer.md", "Rank: 9007199254740993"),
        ("l-float.md", "Rank: 9007199254740992.0"),
        ("m-integer.md", "Rank: 9007199254740992"),
        ("n-integer.md", "Rank: -2"),
        ("o-float.md", "Rank: -1.5"),
        ("p-true.md", "Rank: true"),
        ("q-false.md", "Rank: false"),
        ("r-integer.md", "Rank: 9223372036854775807"),
        ("s-float.md", "Rank: 9223372036854775808.0"),
        ("t-zero.md", "Rank: -0.0"),
        ("u-zero.md", "Rank: 0"),
        ("v-float.md", "Rank: -9223372036854777856.0"),
        ("w-integer.md", "Rank: -9223372036854775808"),
    ]
    .into_iter()
    .map(|(path, yaml)| Document {
        path: path.into(),
        title: path.into(),
        tags: vec![],
        metadata: metadata::parse(format!("---\r\n{yaml}\r\n---\r\n").as_bytes()).ok(),
    })
    .collect();
    let mut sorted: Vec<_> = documents.iter().rev().collect();
    for (direction, expected) in [
        (Direction::Ascending,
         "q-false.md p-true.md v-float.md w-integer.md n-integer.md o-float.md t-zero.md u-zero.md \
          l-float.md m-integer.md k-integer.md r-integer.md s-float.md j-string.md i-string.md \
          h-sequence.md f-sequence.md g-sequence.md d-mapping.md e-mapping.md \
          a-missing.md b-malformed.md c-null.md"),
        (Direction::Descending,
         "d-mapping.md e-mapping.md g-sequence.md f-sequence.md h-sequence.md i-string.md j-string.md \
          s-float.md r-integer.md k-integer.md l-float.md m-integer.md t-zero.md u-zero.md o-float.md \
          n-integer.md w-integer.md v-float.md p-true.md q-false.md a-missing.md b-malformed.md c-null.md"),
    ] {
        MetadataSort {
            key: "Rank",
            direction,
        }
        .sort(&mut sorted);
        let order: Vec<_> = sorted.iter().map(|note| note.path.as_str()).collect();
        assert_eq!(order, expected.split_whitespace().collect::<Vec<_>>());
    }
}
