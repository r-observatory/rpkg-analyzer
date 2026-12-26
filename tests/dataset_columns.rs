// Fields of a dataset record whose value has to be about the thing it names: the place of the missing
// values, the code of the coordinate system, the indices of a data.table.
mod common;
use common::*;
use serde_json::{Value, json};

/// The record of one object of tests/fixtures/fields.
fn dataset(name: &str) -> Value {
    let dir = format!("{}/tests/fixtures/fields", env!("CARGO_MANIFEST_DIR"));
    let out = run(&[&dir, "--input-kind", "release"]);
    assert!(out.status.success(), "analyzer exited {:?}", out.status.code());
    String::from_utf8(out.stdout)
        .expect("utf-8 output")
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).expect("one JSON record per line"))
        .find(|r| r["rec"] == "dataset" && r["name"] == name)
        .unwrap_or_else(|| panic!("no record of {name}"))
}

/// Missing at the start, missing at the end, the longest run. No figure stands for none.
fn gaps(o: &Value) -> [Value; 3] {
    ["n_missing_leading", "n_missing_trailing", "max_missing_run"].map(|k| o[k].clone())
}

#[test]
fn missing_values_have_a_place_in_text_and_in_a_factor_as_among_numbers() {
    // x, NA, y, NA, NA, z
    let inside = [json!(null), json!(null), json!(2)];
    assert_eq!(gaps(&dataset("gaps_in_text")), inside, "text");
    assert_eq!(gaps(&dataset("gaps_in_factor")), inside, "a factor");
    let table = dataset("gaps_in_columns");
    let column = |name: &str| {
        let columns = table["columns"].as_array().expect("columns");
        gaps(columns.iter().find(|c| c["name"] == name).expect("the column"))
    };
    for name in ["text", "group", "number"] {
        assert_eq!(column(name), inside, "{name}");
    }
    assert_eq!(column("ends"), [json!(1), json!(1), json!(1)], "one at each end and one inside");
    assert_eq!(column("all"), [json!(6), json!(6), json!(6)], "nothing but missing values");
}

#[test]
fn the_code_is_the_one_of_the_coordinate_system_itself() {
    let with = dataset("crs_with_a_code");
    assert_eq!(with["crs_epsg"], 32632);
    // Its unit, its base system and its method have a code, and it has none.
    let without = dataset("crs_without_a_code");
    assert_eq!(without["crs_epsg"], json!(null));
    assert_eq!(without["crs_wkt"], with["crs_wkt"], "the text is kept either way");
}

#[test]
fn an_index_of_a_tsibble_is_not_an_index_of_a_data_table() {
    let r = dataset("index_of_a_tsibble");
    assert!(r["class"].as_str().expect("a class").starts_with("tbl_ts"));
    assert_eq!(r["dt_indices"], json!(null));
}

#[test]
fn a_vector_says_how_many_values_are_nan_and_infinite() {
    let r = dataset("nan_in_a_vector");
    assert_eq!(r["n_missing_total"], 2);
    assert_eq!(r["n_infinite"], 3);
    assert_eq!([&r["n_nan"], &r["n_infinite_pos"], &r["n_infinite_neg"]], [1, 2, 1]);
}
