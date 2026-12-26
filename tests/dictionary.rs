// dictionary.csv says what each column means that the streams make of the records. Here it is held
// against the records: a field without a row fails, and so does a row without a field.
mod common;
use common::*;
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// A table and a column of it, as the streams name them, but for `cran_` and `bioc_`.
type Column = (String, String);

const HEADER: [&str; 6] = ["table_name", "column_name", "description", "unit", "null_means", "source"];

/// The fields without a row in dictionary.csv, and why.
const NOT_DESCRIBED: [(&str, &str, &str); 6] = [
    ("summary", "package", "each stream fills this column itself"),
    ("summary", "version", "each stream fills this column itself"),
    ("dependency", "package", "no table has it: dep_list of code_summary holds the names"),
    ("export", "symbol", "no table has it"),
    ("external_call", "reasons", "no table has it"),
    ("external_call", "could_be", "no table has it"),
];

/// What the tables `datasets` and `dataset_versions` take of a dataset record, both with its name.
const DATASETS: [&str; 6] = ["file", "internal", "origin_dir", "title", "dataset_doc_source", "dataset_doc_format"];
const DATASET_VERSIONS: [&str; 8] = [
    "format", "format_version", "compression", "compressed_bytes", "confidence", "notes", "delimiter_looks_like",
    "delimiter_would_give_ncol",
];

/// The columns r-observatory/cran-code-metrics and the streams beside it make of a field.
fn columns_of(record: &str, field: &str) -> Vec<Column> {
    let (tables, columns): (&[&str], &[&str]) = match (record, field) {
        ("summary", _) => (&["code_summary"], &[field]),
        ("function", _) => (&["functions"], &[field]),
        ("call_edge", _) => (&["call_edges"], &[field]),
        // A row for each function of the record.
        ("external_call", "package") => (&["external_calls"], &["called_package"]),
        ("external_call", "functions") => (&["external_calls"], &["function"]),
        ("external_call", _) => (&["external_calls"], &[field]),
        ("release_notes", _) => (&["release_notes", "release_notes_history"], &[field]),
        // A row for each field of DESCRIPTION.
        ("dcf", _) => (&["description_fields", "description_history"], &["field", "value"]),
        ("dataset", "name") => (&["datasets", "dataset_versions"], &[field]),
        ("dataset", "row_sketch") => (&["dataset_sketches"], &[field]),
        ("dataset", _) if DATASETS.contains(&field) => (&["datasets"], &[field]),
        ("dataset", _) if DATASET_VERSIONS.contains(&field) => (&["dataset_versions"], &[field]),
        ("dataset", _) => (&["dataset_contents"], &[field]),
        _ => panic!("which table takes {field} of a {record} record?"),
    };
    let of = |table: &&str| columns.iter().map(|c| (table.to_string(), c.to_string())).collect::<Vec<_>>();
    tables.iter().flat_map(of).collect()
}

/// A package with each kind of record but the data sets, which the fixtures have.
fn small_package() -> Tree {
    tree(&[
        ("DESCRIPTION", "Package: fixpkg\nVersion: 1.0.0\nImports: other\n"),
        ("NAMESPACE", "export(f)\nimport(other)\n"),
        ("NEWS.md", "# fixpkg 1.0.0\n\n* First version.\n"),
        ("R/a.R", "f <- function(x) g(.Call(C_one, x))\ng <- function(x) head(mystery(x))\n"),
        ("src/a.c", "int one(int x) { return x; }\n"),
    ])
}

/// The names of the fields of each kind of record.
fn fields_written() -> BTreeMap<String, BTreeSet<String>> {
    let small = small_package();
    let mut fields: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let fixtures = |name: &str| format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    for dir in [small.path(), &fixtures("pkg"), &fixtures("fields")] {
        let out = run(&[dir, "--input-kind", "release"]);
        assert!(out.status.success(), "analyzer exited {:?}", out.status.code());
        for line in String::from_utf8(out.stdout).expect("utf-8 output").lines() {
            let record: Value = serde_json::from_str(line).expect("one JSON record per line");
            let names = record.as_object().expect("an object").keys().filter(|k| *k != "rec").cloned();
            fields.entry(record["rec"].as_str().expect("a kind").to_string()).or_default().extend(names);
        }
    }
    fields
}

/// The fields of a dataset record that src/rds.rs names: those it begins with, those set one by one, and
/// those copied from the profile of a column.
fn dataset_fields_in_the_code() -> BTreeSet<String> {
    let all = |pattern: &str, text: &str| -> Vec<String> {
        Regex::new(pattern).unwrap().captures_iter(text).map(|c| c[1].to_string()).collect()
    };
    let (code, _) = include_str!("../src/rds.rs").split_once("#[cfg(test)]\nmod tests").expect("the unit tests");
    let mut fields = all(r#"\b(?:rec|out|r)\["(\w+)"\]\s*="#, code);
    for first in all(r#"(?s)"rec": "dataset",(.*?)\n\s*\}\)"#, code) {
        fields.extend(all(r#""(\w+)":"#, &first));
    }
    for copied in all(r"for k in \[([^\]]+)\] \{[^\[\]]+\brec\[k\] =", code) {
        fields.extend(all(r#""(\w+)""#, &copied));
    }
    fields.into_iter().collect()
}

/// dataset_fields_in_the_code() reads the names of the fields as they stand in the code. Where the name is
/// put together, or handed over in a variable, only a fixture shows it.
#[test]
fn a_dataset_field_whose_name_is_not_in_the_code_has_a_fixture() {
    let (code, _) = include_str!("../src/rds.rs").split_once("#[cfg(test)]\nmod tests").expect("the unit tests");
    let all = |pattern: &str| -> Vec<&str> {
        Regex::new(pattern).unwrap().captures_iter(code).map(|c| c.get(1).unwrap().as_str()).collect()
    };
    let lists = all(r"for (k) in \[[^\]]+\] \{[^\[\]]+\brec\[k\] =").len();
    let mut keys = all(r#"\b(?:rec|out|r)\[([^"\]][^\]]*)\]\s*=[^=]"#);
    keys.sort();
    let known = [
        r#"format!("{side}_mean_{suffix}")"#, // row_mean_min and the others, of each matrix among the fixtures
        "k",
        "k",
        "k",
        "key", // layer_min and layer_max, of raster_layer
    ];
    assert_eq!(keys, known, "a new one needs a fixture with its fields, and then a line here");
    assert_eq!(keys.iter().filter(|k| **k == "k").count(), lists, "each k runs over a list of names that is read");
}

/// The rows of a CSV file in which every value is in quotes.
fn quoted_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![Vec::new()];
    let mut rest = text;
    while !rest.is_empty() {
        let at = rows.len();
        rest = rest.strip_prefix('"').unwrap_or_else(|| panic!("row {at}: a value without quotes"));
        let mut value = String::new();
        loop {
            let (part, after) = rest.split_once('"').unwrap_or_else(|| panic!("row {at}: a quote is missing"));
            value.push_str(part);
            rest = after;
            match rest.strip_prefix('"') {
                Some(after) => {
                    value.push('"');
                    rest = after;
                }
                None => break,
            }
        }
        rows.last_mut().unwrap().push(value);
        if let Some(after) = rest.strip_prefix(',') {
            rest = after;
        } else {
            rest = rest.strip_prefix('\n').unwrap_or_else(|| panic!("row {at}: text after a quote"));
            rows.push(Vec::new());
        }
    }
    assert_eq!(rows.pop(), Some(Vec::new()), "the last line ends");
    rows
}

fn dictionary() -> Vec<Vec<String>> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/dictionary.csv");
    let mut rows = quoted_rows(&std::fs::read_to_string(path).expect("dictionary.csv"));
    assert_eq!(rows.remove(0), HEADER);
    rows
}

#[test]
fn every_field_the_analyzer_writes_is_described() {
    let written = fields_written();
    let unseen: Vec<_> = dataset_fields_in_the_code().difference(&written["dataset"]).cloned().collect();
    assert_eq!(unseen, [""; 0], "fields of a dataset record that no file in tests/fixtures has");

    let mut columns = BTreeSet::new();
    for (record, fields) in &written {
        for field in fields {
            if !NOT_DESCRIBED.iter().any(|(r, f, _)| r == record && f == field) {
                columns.extend(columns_of(record, field));
            }
        }
    }
    let described: BTreeSet<Column> = dictionary().into_iter().map(|row| (row[0].clone(), row[1].clone())).collect();
    let missing: Vec<_> = columns.difference(&described).collect();
    let extra: Vec<_> = described.difference(&columns).collect();
    assert!(missing.is_empty(), "without a row in dictionary.csv: {missing:?}");
    assert!(extra.is_empty(), "in dictionary.csv, and in no record: {extra:?}");
    for (record, field, why) in NOT_DESCRIBED {
        assert!(written[record].contains(field), "{field} of {record}, left out since {why}, is no longer written");
    }
}

#[test]
fn each_row_of_the_dictionary_describes_one_column() {
    let mut seen = BTreeSet::new();
    for row in dictionary() {
        assert_eq!(row.len(), HEADER.len(), "{row:?}");
        for (name, value) in HEADER.iter().zip(&row).take(3) {
            assert!(!value.is_empty(), "no {name}: {row:?}");
        }
        assert!(row.iter().all(|value| value.trim() == value && !value.contains('\n')), "{row:?}");
        assert!(seen.insert((row[0].clone(), row[1].clone())), "twice: {} {}", row[0], row[1]);
    }
}

#[test]
fn a_value_may_hold_quotes_and_commas() {
    assert_eq!(quoted_rows("\"a\",\"say \"\"b\"\", c\"\n\"\",\"d\"\n"), [["a", "say \"b\", c"], ["", "d"]]);
}
