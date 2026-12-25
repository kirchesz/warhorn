//! Module text files, written here by hand in the shape the Module System uses.

use warhorn_formats::text;

#[test]
fn script_operations_carry_their_modifiers() {
    // The second opcode is 31 with the "not" and "this or next" bits set.
    let source = "scriptsfile version 1\n1\nstart -1\n 2 5 1 7 3221225503 0\n";
    let scripts = text::scripts(source).unwrap();
    let [plain, modified] = &scripts[0].operations[..] else {
        panic!("expected two operations");
    };
    assert_eq!((plain.opcode, plain.arguments.as_slice()), (5, &[7][..]));
    assert!(modified.negated && modified.this_or_next);
    assert_eq!(modified.opcode, 31);
}

#[test]
fn large_numbers_wrap_instead_of_failing() {
    let numbers = text::numbers("18446744073709551615 -1").unwrap();
    assert_eq!(numbers, [-1, -1]);
}

#[test]
fn errors_name_the_line() {
    let error = text::scripts("scriptsfile version 1\n1\nstart -1\n x").unwrap_err();
    assert!(error.message.contains("line 4"), "{}", error.message);
}

#[test]
fn data_after_the_last_record_is_an_error() {
    assert!(text::strings("stringsfile version 1\n1\nstr_a A extra").is_err());
}

#[test]
fn trees_have_two_meshes_per_variant() {
    let source = "2\nbush 0 1\n bush_a 0\ntree 4194304 1\n tree_a bo_tree_a tree_b bo_tree_b\n";
    let kinds = text::flora_kinds(source).unwrap();
    assert!(kinds[0].variants[0].alternative.is_none());
    assert!(kinds[1].variants[0].alternative.is_some());
}

#[test]
fn map_faces_must_point_at_vertices() {
    assert!(text::map_mesh("1\n0 0 0\n1\n2 0 3 0 0 0").is_ok());
    assert!(text::map_mesh("1\n0 0 0\n1\n2 0 3 0 0 1").is_err());
}

#[test]
fn game_variables_allow_comments_and_hex() {
    let values = text::game_variables("# note\na = 0x10\n\nb=0.5 # more\n").unwrap();
    assert_eq!(values, [("a".to_owned(), 16.0), ("b".to_owned(), 0.5)]);
}

#[test]
fn translations_are_key_and_text() {
    let lines = text::csv("\u{feff}trp_player|Игрок\nno separator\n");
    assert_eq!(lines, [("trp_player".to_owned(), "Игрок".to_owned())]);
}
