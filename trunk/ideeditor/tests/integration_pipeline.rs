use ideeditor::model::{
    analyzer::{SearchQuery, find_all_matches, replace_all},
    document::{Document, Workspace},
    formatter::format_rust_code,
    history::TextEditCommand,
};
use std::fs;
use tempfile::tempdir;

#[test]
fn full_document_pipeline_works_without_gui_or_real_user_files() {
    let temp = tempdir().expect("Временный каталог должен создаваться");
    let source_path = temp.path().join("sample.rs");
    let saved_path = temp.path().join("sample_formatted.rs");
    fs::write(
        &source_path,
        "fn main() {   \nlet value = 10;   \nprintln!(\"{}\", value);\n}\n",
    )
    .unwrap();

    let mut workspace = Workspace::new();
    let (doc_id, created) = workspace.open_doc(&source_path).unwrap();
    assert!(created);

    let doc = workspace.get_mut(doc_id).unwrap();
    let original = doc.current_content.clone();
    let insert_pos = original.find("10").unwrap();
    let edit = TextEditCommand::new(
        insert_pos,
        "10",
        "42",
        insert_pos as i32,
        (insert_pos + 2) as i32,
    );
    let mut edited = original.clone();
    edit.apply(&mut edited).unwrap();
    doc.history.record(edit);
    doc.update_text(edited.clone());
    assert!(doc.is_dirty);
    assert!(doc.current_content.contains("42"));

    let mut undo_text = doc.current_content.clone();
    doc.history.undo(&mut undo_text).unwrap();
    assert_eq!(undo_text, original);
    let mut redo_text = undo_text;
    doc.history.redo(&mut redo_text).unwrap();
    assert_eq!(redo_text, edited);

    let formatted = format_rust_code(&redo_text);
    assert!(formatted.contains("    let value = 42;"));
    assert!(!formatted.contains("   \n"));

    let query = SearchQuery {
        pattern: r"value\s*=\s*(\d+)".to_string(),
        use_regex: true,
        case_sensitive: true,
    };
    let found = find_all_matches(&formatted, &query).unwrap();
    assert_eq!(found.len(), 1);
    let (replaced, count) = replace_all(&formatted, &query, "answer = $1").unwrap();
    assert_eq!(count, 1);
    assert!(replaced.contains("let answer = 42;"));

    doc.update_text(replaced.clone());
    assert!(doc.toggle_breakpoint(2));
    assert!(doc.toggle_breakpoint(3));
    assert_eq!(doc.sorted_breakpoints(), vec![2, 3]);
    doc.save_as(&saved_path).unwrap();
    assert!(!doc.is_dirty);

    let loaded = Document::open_from_path(99, &saved_path).unwrap();
    assert_eq!(loaded.current_content, replaced);
    assert!(loaded.current_content.contains("answer = 42"));
}

#[test]
fn workspace_reuses_open_tab_and_keeps_each_document_state_isolated() {
    let temp = tempdir().unwrap();
    let first_path = temp.path().join("first.rs");
    let second_path = temp.path().join("second.rs");
    fs::write(&first_path, "fn first() {}\n").unwrap();
    fs::write(&second_path, "fn second() {}\n").unwrap();

    let mut workspace = Workspace::new();
    let (first_id, first_created) = workspace.open_doc(&first_path).unwrap();
    let (second_id, second_created) = workspace.open_doc(&second_path).unwrap();
    assert!(first_created && second_created);
    assert_ne!(first_id, second_id);

    workspace.get_mut(first_id).unwrap().toggle_breakpoint(1);
    workspace
        .get_mut(second_id)
        .unwrap()
        .update_text("fn changed() {}\n".to_string());

    let (same_first_id, created_again) = workspace.open_doc(&first_path).unwrap();
    assert_eq!(same_first_id, first_id);
    assert!(!created_again);
    assert_eq!(workspace.active_doc().map(|doc| doc.id), Some(first_id));
    assert_eq!(
        workspace.get(first_id).unwrap().sorted_breakpoints(),
        vec![1]
    );
    assert!(workspace.get(second_id).unwrap().is_dirty);
}
